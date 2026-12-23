//! The buddy window, its reminders and the settings window.

use crate::autostart;
use crate::buddy::{self, Look, Pose, Style};
use crate::fish::Fish;
use crate::hydration::{self, Drink, Mood, Profile, Schedule, Sex, Status};
use crate::i18n::{self, Lang, Units, tr, trf};
use crate::pack::{self, Pack};
use crate::sound;
use crate::theme;
use crate::water::Water;
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, TimeDelta};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Id, Painter, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, ViewportCommand, ViewportId, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

/// Window and buddy at 100 %.
const WINDOW: Vec2 = vec2(200.0, 226.0);
const BUDDY: f32 = 136.0;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    style: Style,
    profile: Profile,
    schedule: Schedule,
    glass_ml: u32,
    notify: bool,
    drinks: Vec<Drink>,
    /// Top-left corner of the buddy window, in points.
    pos: Option<[f32; 2]>,
    /// Buddy size; 1.0 is 100 %.
    size: f32,
    /// Hidden between drinks until this time.
    hidden_until: Option<NaiveDateTime>,
    /// Stays in sight after drinking instead of hiding until the next glass.
    stay: bool,
    /// The interface's language; `None` follows the system's.
    language: Option<Lang>,
    /// The chosen buddy pack (its folder's name); `style` stands in when it is missing.
    pack: Option<String>,
    /// Light (`false`) or dark (`true`) by choice; `None` follows the system.
    dark: Option<bool>,
    /// A different buddy every day, picked at random.
    daily: bool,
    /// The day the buddy on screen was picked for.
    daily_on: Option<NaiveDate>,
    /// Launch at login (fallback where the OS cannot be queried, such as Flatpak).
    autostart: bool,
    /// Display units; `None` follows the system locale region.
    units: Option<Units>,
    /// Snooze reminders and keep the buddy hidden until this time.
    paused_until: Option<NaiveDateTime>,
    /// Buddy opacity (0.4 to 1.0).
    opacity: f32,
    /// Play a subtle droplet sound on reminders.
    sound: bool,
    /// Prevent dragging the buddy window by accident.
    locked: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            style: Style::Drop,
            profile: Profile::default(),
            schedule: Schedule::default(),
            glass_ml: 250,
            notify: true,
            drinks: Vec::new(),
            pos: None,
            size: 1.0,
            hidden_until: None,
            stay: false,
            pack: None,
            language: None,
            dark: None,
            daily: false,
            daily_on: None,
            autostart: false,
            units: None,
            paused_until: None,
            opacity: 1.0,
            sound: false,
            locked: false,
        }
    }
}

pub fn icon() -> Option<Arc<egui::IconData>> {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok().map(Arc::new)
}

/// A file to lock so only one buddy runs: a second one would sit on top of the first and nag on its own.
pub fn lock_file() -> Option<std::fs::File> {
    let path = state_path()?.with_file_name("lock");
    std::fs::create_dir_all(path.parent()?).ok()?;
    std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path).ok()
}

#[derive(Clone, Copy)]
enum TrayAction {
    Show,
    Drink,
    Pause1h,
    PauseTomorrow,
    Settings,
    Quit,
}

struct Tray {
    icon: TrayIcon,
    actions: std::sync::mpsc::Receiver<TrayAction>,
    tooltip: String,
    /// The menu entries and their Spanish text, to translate them again.
    labels: Vec<(MenuItem, &'static str)>,
}

impl Tray {
    fn relabel(&self) {
        for (item, es) in &self.labels {
            item.set_text(tr(es));
        }
    }
}

/// The tray icon: the way back to the buddy while it hides. `None` where the desktop has no tray.
fn tray(ctx: &egui::Context, icon: Option<&egui::IconData>) -> Option<Tray> {
    let show = MenuItem::new(tr("Mostrar compañero"), true, None);
    let drink = MenuItem::new(tr("He bebido un vaso"), true, None);
    let pause_1h = MenuItem::new(tr("Pausar 1 h"), true, None);
    let pause_day = MenuItem::new(tr("Pausar hasta mañana"), true, None);
    let settings = MenuItem::new(tr("Ajustes…"), true, None);
    let quit = MenuItem::new(tr("Salir"), true, None);
    let menu = Menu::new();
    menu.append_items(&[&show, &drink, &PredefinedMenuItem::separator(), &pause_1h, &pause_day, &PredefinedMenuItem::separator(), &settings, &quit]).ok()?;
    let items = [
        (show.id().clone(), TrayAction::Show),
        (drink.id().clone(), TrayAction::Drink),
        (pause_1h.id().clone(), TrayAction::Pause1h),
        (pause_day.id().clone(), TrayAction::PauseTomorrow),
        (settings.id().clone(), TrayAction::Settings),
        (quit.id().clone(), TrayAction::Quit),
    ];
    // Tray events arrive on other threads: queue them and wake the UI up.
    let (tx, actions) = std::sync::mpsc::channel();
    let (menu_tx, menu_ctx) = (tx.clone(), ctx.clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if let Some((_, action)) = items.iter().find(|(id, _)| *id == event.id) {
            let _ = menu_tx.send(*action);
            menu_ctx.request_repaint();
        }
    })));
    let click_ctx = ctx.clone();
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        // Windows and macOS report the press and the release: act once.
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            let _ = tx.send(TrayAction::Show);
            click_ctx.request_repaint();
        }
    }));
    // A fixed id lets Plasma remember where the user put the icon.
    let mut builder = TrayIconBuilder::new().with_id("sorbi").with_menu(Box::new(menu)).with_menu_on_left_click(false);
    // Names the entry in Plasma's tray settings; on macOS it would be text next to the icon.
    if cfg!(target_os = "linux") {
        builder = builder.with_title("Sorbi");
    }
    if let Some(icon) = icon.and_then(|i| tray_icon::Icon::from_rgba(i.rgba.clone(), i.width, i.height).ok()) {
        builder = builder.with_icon(icon);
    }
    let labels = vec![
        (show, "Mostrar compañero"),
        (drink, "He bebido un vaso"),
        (pause_1h, "Pausar 1 h"),
        (pause_day, "Pausar hasta mañana"),
        (settings, "Ajustes…"),
        (quit, "Salir"),
    ];
    Some(Tray { icon: builder.build().ok()?, actions, tooltip: String::new(), labels })
}

/// Where buddy packs are installed: a `buddies` folder next to the saved state.
fn pack_root() -> Option<PathBuf> {
    Some(state_path()?.with_file_name("buddies"))
}

/// Opens a folder in the system's file manager.
fn open_folder(path: &std::path::Path) {
    let _ = std::fs::create_dir_all(path);
    let opener = if cfg!(target_os = "macos") {
        "open"
    } else if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    if let Ok(mut child) = std::process::Command::new(opener).arg(path).spawn() {
        std::thread::spawn(move || child.wait()); // reap it, no zombie left behind
    }
}

/// A second launch leaves this file behind to ask the running buddy to show up.
fn show_request() -> Option<PathBuf> {
    Some(state_path()?.with_file_name("show"))
}

pub fn request_show() {
    if let Some(path) = show_request() {
        let _ = std::fs::write(path, b"");
    }
}

/// Where apps keep their data on this system.
fn data_home() -> Option<PathBuf> {
    let home = || std::env::var_os("HOME").map(PathBuf::from);
    if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(|| home().map(|h| h.join(".local/share")))
    }
}

fn state_path() -> Option<PathBuf> {
    Some(data_home()?.join("sorbi").join("state.json"))
}

/// Sorbi used to be called Water Companion: its saved state and buddy packs move to Sorbi's
/// folder the first time it runs.
pub fn move_old_data() {
    let Some(home) = data_home() else { return };
    let (old, new) = (home.join("water-companion"), home.join("sorbi"));
    if old.is_dir() && !new.exists() {
        let _ = std::fs::rename(old, new);
    }
}

impl Saved {
    /// `None` on the first run.
    pub fn load() -> Option<Self> {
        Self::load_from(&state_path()?)
    }

    /// The state saved in `path`. A file there that cannot be read is set aside as `.json.bad`
    /// rather than taken for a first run and overwritten.
    fn load_from(path: &std::path::Path) -> Option<Self> {
        // bytes, not text: a file that is not UTF-8 must be set aside too
        let bytes = std::fs::read(path).ok()?;
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(mut saved) => {
                saved.glass_ml = saved.glass_ml.clamp(50, 2000);
                saved.schedule.awake_hours = saved.schedule.awake_hours.clamp(1.0, 24.0);
                saved.opacity = saved.opacity.clamp(0.4, 1.0);
                saved.profile.goal_ml = saved.profile.goal_ml.map(|g| g.clamp(500, 6000));
                Some(saved)
            }
            Err(err) => {
                // Set the unreadable file aside rather than overwrite it.
                eprintln!("sorbi: cannot read {}: {err}", path.display());
                let _ = std::fs::rename(path, path.with_extension("json.bad"));
                None
            }
        }
    }

    /// Writes the state if it changed since it was last written: comparing is cheap enough to do
    /// on every frame, writing JSON is not. Goes through a temporary file and a rename, so a crash
    /// or a kill at logout can never leave a half-written file behind.
    fn store(&self, last: &mut Option<Saved>) {
        if last.as_ref() == Some(self) {
            return;
        }
        let Ok(json) = serde_json::to_string_pretty(self) else { return };
        let Some(path) = state_path() else { return };
        let tmp = path.with_extension("json.tmp");
        let written =
            std::fs::create_dir_all(path.parent().unwrap_or(&path)).and_then(|()| std::fs::write(&tmp, &json)).and_then(|()| std::fs::rename(&tmp, &path));
        match written {
            Ok(()) => *last = Some(self.clone()),
            Err(err) => eprintln!("sorbi: cannot save {}: {err}", path.display()),
        }
    }
}

fn window_size(zoom: f32) -> Vec2 {
    WINDOW * zoom
}

impl Saved {
    /// Buddy size, kept within sane bounds even if the file was edited by hand.
    fn zoom(&self) -> f32 {
        self.size.clamp(0.5, 2.0)
    }

    fn opacity(&self) -> f32 {
        self.opacity.clamp(0.4, 1.0)
    }
}

/// The buddy window: small, transparent, borderless and above other windows.
pub fn viewport(saved: Option<&Saved>, icon: Option<Arc<egui::IconData>>) -> egui::ViewportBuilder {
    let mut builder = egui::ViewportBuilder::default()
        .with_title("Sorbi")
        .with_app_id("sorbi")
        .with_inner_size(window_size(saved.map_or(1.0, Saved::zoom)))
        .with_resizable(false)
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_has_shadow(false);
    if let Some(icon) = icon {
        builder = builder.with_icon(icon);
    }
    match saved.and_then(|s| s.pos) {
        Some(pos) => builder.with_position(pos),
        None => builder,
    }
}

pub struct App {
    saved: Saved,
    anim: Anim,
    water: Water,
    fish: Fish,
    /// Installed buddy packs, and what is wrong with the ones that could not be read.
    packs: Vec<Pack>,
    pack_problems: Vec<String>,
    /// The last install, for the settings to tell.
    pack_note: Option<String>,
    settings_open: bool,
    /// Move to the bottom-right corner on the next frame.
    place: bool,
    welcome_until: f64,
    last_mood: Option<Mood>,
    /// Latest status, worked out in `logic` (which also runs while the window is hidden).
    st: Status,
    started: Instant,
    window_ready: bool,
    #[cfg(target_os = "windows")]
    window_styled: bool,
    /// The state as last written to disk.
    stored: Option<Saved>,
    icon: Option<Arc<egui::IconData>>,
    /// Out of sight between drinks: nothing is drawn and clicks go through to what is behind.
    hidden: bool,
    vanish_at: f64,
    appear_at: f64,
    passthrough: bool,
    /// Size the window has right now, to notice changes made in the settings.
    zoom: f32,
    /// Window position on the last frame, and how fast it was moving, to slosh the water.
    last_pos: Option<(Pos2, f64)>,
    last_vel: Vec2,
    last_t: f64,
    #[cfg(target_os = "windows")]
    drag_grab: Option<(i32, i32)>,
    was_dragged: bool,
    last_notified: Option<Instant>,
    tray: Option<Tray>,
    /// Current OS autostart state shown in settings.
    autostart: bool,
}

const VANISH: f64 = 0.55;
const APPEAR: f64 = 0.5;

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, saved: Option<Saved>) -> Self {
        let lang = saved.as_ref().and_then(|s| s.language).unwrap_or_else(Lang::system);
        i18n::set(lang);
        theme::install(&cc.egui_ctx, lang);
        #[cfg(target_os = "linux")]
        theme::follow_desktop(&cc.egui_ctx);
        cc.egui_ctx.set_theme(theme_preference(saved.as_ref().and_then(|s| s.dark)));
        let first_run = saved.is_none();
        let mut saved = saved.unwrap_or_default();
        let now = Local::now().naive_local();
        let st = hydration::status(now, &saved.drinks, &saved.schedule, hydration::daily_goal_ml(&saved.profile), saved.glass_ml);
        if saved.paused_until.is_some_and(|until| now >= until) {
            saved.paused_until = None;
        }
        // Between reminders, or outside the schedule, start out of sight (never on the first run).
        let paused = saved.paused_until.is_some_and(|until| now < until);
        let asleep = st.mood == Mood::Asleep;
        let hidden = !first_run && (paused || asleep || (!saved.stay && saved.hidden_until.is_some_and(|until| now < until)));
        if hidden && asleep && saved.hidden_until.is_none_or(|until| until <= now) {
            saved.hidden_until = saved.schedule.next_start(now);
        }
        if !hidden {
            saved.hidden_until = None;
        }
        let icon = icon();
        let tray = tray(&cc.egui_ctx, icon.as_deref());
        let (mut packs, pack_problems) = pack_root().map(|root| pack::scan(&cc.egui_ctx, &root)).unwrap_or_default();
        for p in packs.iter_mut().filter(|p| saved.pack.as_deref() == Some(p.id.as_str())) {
            p.load(&cc.egui_ctx);
        }
        let autostart = autostart::is_enabled().unwrap_or(saved.autostart);
        Self {
            place: saved.pos.is_none(),
            zoom: saved.zoom(),
            saved,
            anim: Anim::new(),
            water: Water::default(),
            fish: Fish::default(),
            packs,
            pack_problems,
            pack_note: None,
            settings_open: first_run,
            welcome_until: if first_run { 90.0 } else { 0.0 },
            last_mood: None,
            st,
            started: Instant::now(),
            window_ready: false,
            #[cfg(target_os = "windows")]
            window_styled: false,
            stored: None,
            icon,
            tray,
            autostart,
            hidden,
            vanish_at: LONG_AGO,
            appear_at: if hidden { LONG_AGO } else { 0.0 },
            passthrough: false,
            last_pos: None,
            last_vel: Vec2::ZERO,
            last_t: 0.0,
            #[cfg(target_os = "windows")]
            drag_grab: None,
            was_dragged: false,
            last_notified: None,
        }
    }

    /// The buddy on screen: the chosen pack if it is installed, otherwise the built-in style.
    fn current(&self) -> Choice {
        self.saved.pack.as_ref().and_then(|id| self.packs.iter().position(|p| &p.id == id)).map_or(Choice::Builtin(self.saved.style), Choice::Pack)
    }

    fn look(&self) -> Look<'_> {
        match self.current() {
            Choice::Builtin(style) => Look::Builtin(style),
            Choice::Pack(i) => Look::Pack(&self.packs[i]),
        }
    }

    /// Every buddy there is to pick from: the built-in ones, then the installed packs.
    fn choices(&self) -> Vec<Choice> {
        Style::ALL.into_iter().map(Choice::Builtin).chain((0..self.packs.len()).map(Choice::Pack)).collect()
    }

    /// Puts a buddy on screen, with a hop.
    fn choose(&mut self, ctx: &egui::Context, choice: Choice, t: f64) {
        match choice {
            Choice::Builtin(style) => {
                self.saved.style = style;
                self.select_pack(ctx, None);
            }
            Choice::Pack(i) => {
                let id = self.packs[i].id.clone();
                self.select_pack(ctx, Some(id));
            }
        }
        self.anim.hop = t;
    }

    fn fishbowl(&self) -> bool {
        matches!(self.look(), Look::Builtin(Style::Fish))
    }

    /// Speaks the chosen language (or the system's) everywhere: texts, fonts and the tray menu.
    fn apply_language(&mut self, ctx: &egui::Context) {
        let lang = self.saved.language.unwrap_or_else(Lang::system);
        i18n::set(lang);
        theme::fonts(ctx, lang);
        if let Some(tray) = &self.tray {
            tray.relabel();
        }
    }

    /// Chooses a pack (or none: the built-in style) and keeps only its pictures loaded.
    fn select_pack(&mut self, ctx: &egui::Context, id: Option<String>) {
        for p in &mut self.packs {
            if id.as_deref() == Some(p.id.as_str()) {
                p.load(ctx);
            } else {
                p.unload();
            }
        }
        self.saved.pack = id;
    }

    /// Swaps the buddy for another one, built-in or from a pack, picked at random.
    fn random_buddy(&mut self, ctx: &egui::Context, t: f64) {
        let current = self.current();
        let others: Vec<Choice> = self.choices().into_iter().filter(|&c| c != current).collect();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let mut h = now.as_secs() ^ u64::from(now.subsec_nanos()).rotate_left(32);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let seed = (h ^ (h >> 31)) as usize;
        if let Some(&choice) = others.get(seed % others.len().max(1)) {
            self.choose(ctx, choice, t);
        }
    }

    /// Looks again for installed packs, after some were added or removed.
    fn rescan(&mut self, ctx: &egui::Context) {
        (self.packs, self.pack_problems) = pack_root().map(|root| pack::scan(ctx, &root)).unwrap_or_default();
        self.select_pack(ctx, self.saved.pack.clone());
    }

    /// Installs the packs dropped on the settings window, and says how it went.
    fn take_drops(&mut self, ctx: &egui::Context, t: f64) {
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        let Some(root) = pack_root().filter(|_| !dropped.is_empty()) else { return };
        let _ = std::fs::create_dir_all(&root);
        for path in dropped {
            match pack::install(&path, &root) {
                Ok(id) => {
                    self.rescan(ctx);
                    self.select_pack(ctx, Some(id));
                    self.pack_note = Some(trf("Listo: «{name}» ya es tu compañero.", &[("name", &self.look().name())]));
                    self.anim.hop = t;
                }
                Err(why) => self.pack_note = Some(trf("No se pudo añadir: {why}.", &[("why", &why)])),
            }
        }
    }

    fn units(&self) -> Units {
        self.saved.units.unwrap_or_else(Units::system)
    }

    fn is_paused(&self, now: NaiveDateTime) -> bool {
        self.saved.paused_until.is_some_and(|until| now < until)
    }

    fn pause_until_tomorrow(&self, now: NaiveDateTime) -> NaiveDateTime {
        self.saved.schedule.next_start(now).unwrap_or_else(|| (now.date() + TimeDelta::days(1)).and_hms_opt(9, 0, 0).unwrap())
    }

    fn pause_until(&mut self, until: NaiveDateTime, t: f64) {
        self.saved.paused_until = Some(until);
        self.hide(t, Some(until));
    }

    fn resume(&mut self, now: NaiveDateTime, t: f64) {
        self.saved.paused_until = None;
        if self.status(now).mood != Mood::Asleep {
            self.show(t);
        }
    }

    fn status(&self, now: NaiveDateTime) -> Status {
        let daily = hydration::daily_goal_ml(&self.saved.profile);
        hydration::status(now, &self.saved.drinks, &self.saved.schedule, daily, self.saved.glass_ml)
    }

    fn drink(&mut self, ml: u32, t: f64) {
        let now = Local::now().naive_local();
        self.saved.drinks.retain(|d| now - d.at < TimeDelta::days(90));
        self.saved.drinks.push(Drink { at: now, ml });
        self.anim.sip = t;
        self.anim.hop = t + 0.25;
        let pop = format!("+{}", self.units().small(ml));
        self.anim.pop = Some((pop, t));
        // Out of sight until the next glass is due, unless it was asked to stay.
        if !self.saved.stay {
            let daily = hydration::daily_goal_ml(&self.saved.profile);
            let back = hydration::comeback(now, &self.saved.drinks, &self.saved.schedule, daily, self.saved.glass_ml);
            self.hide(t + SIP + 0.15, back);
        }
    }

    /// The latest drink, as long as it counts towards the current window (older ones are history).
    fn last_drink(&self) -> Option<Drink> {
        let since = self.saved.schedule.last_start(Local::now().naive_local())?;
        self.saved.drinks.last().copied().filter(|d| d.at >= since)
    }

    fn undo(&mut self, t: f64) {
        if self.last_drink().is_some() {
            self.saved.drinks.pop();
            // That drink did not happen after all: stay around to remind.
            self.stay(t);
        }
    }

    /// After an undo or a reset: a shake, and back in sight unless it is outside the schedule.
    fn stay(&mut self, t: f64) {
        let st = self.status(Local::now().naive_local());
        self.anim.wiggle = t;
        // the animation clock already went past `t` this frame, so rock the water here
        if buddy::wet(self.look(), st.drunk as f32 / st.goal as f32) {
            self.water.shove(1.2);
        }
        if st.mood != Mood::Asleep {
            self.show(t);
        }
    }

    /// Forgets what was drunk in the current window (what the total counts).
    fn reset(&mut self, t: f64) {
        hydration::forget_window(&mut self.saved.drinks, &self.saved.schedule, Local::now().naive_local());
        self.stay(t);
    }

    /// Starts vanishing at `at` and stays away until `until` (`None`: until called back).
    fn hide(&mut self, at: f64, until: Option<NaiveDateTime>) {
        self.saved.hidden_until = until;
        if !self.hidden {
            self.hidden = true;
            self.vanish_at = at;
        }
    }

    fn show(&mut self, t: f64) {
        self.saved.hidden_until = None;
        self.saved.paused_until = None;
        if self.hidden {
            self.hidden = false;
            self.appear_at = t;
            // Showing a window again can drop its X11 hints: set them up once more.
            self.window_ready = false;
            self.started = Instant::now();
        }
    }

    /// Scale and opacity to draw the buddy with, or `None` when it is out of sight.
    fn presence(&self, t: f64) -> Option<(f32, f32)> {
        if self.hidden {
            let k = ((t - self.vanish_at) / VANISH) as f32;
            if k < 0.0 {
                return Some((1.0, 1.0)); // still finishing its sip
            }
            if k >= 1.0 {
                return None;
            }
            // a little stretch, then it shrinks away
            let scale = if k < 0.25 { 1.0 + 0.08 * k / 0.25 } else { 1.08 * (1.0 - ease_in((k - 0.25) / 0.75)) };
            return Some((scale, 1.0 - k * k));
        }
        let k = ((t - self.appear_at) / APPEAR) as f32;
        if (0.0..1.0).contains(&k) { Some((ease_out_back(k), k.sqrt())) } else { Some((1.0, 1.0)) }
    }

    /// Reacts when the mood changes: the bubble pops, the buddy moves, comes or goes, and maybe a
    /// notification goes out.
    fn react(&mut self, st: &Status, now: NaiveDateTime, t: f64) {
        let Some(prev) = self.last_mood.replace(st.mood) else { return };
        if self.is_paused(now) {
            return;
        }
        let name = self.look().name().to_owned();
        let units = self.units();
        if prev == st.mood {
            if matches!(st.mood, Mood::Thirsty | Mood::Parched) && !self.hidden && t - self.anim.wiggle > 300.0 {
                self.anim.wiggle = t;
            }
            return;
        }
        self.anim.mood_since = t;
        match st.mood {
            Mood::Thirsty if prev != Mood::Parched => {
                self.anim.wiggle = t;
                self.notify(
                    tr("¡Hora de beber agua!"),
                    trf("{name} tiene sed: vas {amount} por detrás de tu ritmo.", &[("name", &name), ("amount", &units.small(st.behind))]),
                );
            }
            Mood::Parched => {
                self.anim.wiggle = t;
                self.notify(
                    &trf("{name} tiene muchísima sed", &[("name", &name)]),
                    trf("Te faltan {amount} para tu objetivo.", &[("amount", &units.total(st.goal.saturating_sub(st.drunk)))]),
                );
            }
            Mood::Done => {
                self.anim.cheer = t;
                self.anim.hop = t;
                if self.hidden && t < self.vanish_at + VANISH {
                    self.vanish_at = self.vanish_at.max(t + CHEER); // let the party finish first
                }
                self.notify(tr("¡Objetivo cumplido!"), trf("Has bebido {amount}. {name} está feliz.", &[("amount", &units.total(st.drunk)), ("name", &name)]));
            }
            // The schedule is over: away until the next one.
            Mood::Asleep => self.hide(t, self.saved.schedule.next_start(now)),
            _ if prev == Mood::Asleep => {
                self.show(t);
                self.anim.hop = t + APPEAR;
                self.anim.say = Some((tr("¡A hidratarse!").into(), t, 8.0));
            }
            _ => {}
        }
    }

    fn notify(&mut self, summary: &str, body: String) {
        // While the settings are open the goal moves with every edit: no point nagging then.
        // One notification every couple of minutes at most: coming back and getting thirsty often coincide.
        if (!self.saved.notify && !self.saved.sound) || self.settings_open || self.last_notified.is_some_and(|at| at.elapsed() < Duration::from_secs(120)) {
            return;
        }
        self.last_notified = Some(Instant::now());
        if self.saved.sound {
            sound::play();
        }
        if !self.saved.notify {
            return;
        }
        let summary = summary.to_owned();
        // Off the UI thread: some notification servers take a moment to answer.
        std::thread::spawn(move || {
            let mut notification = notify_rust::Notification::new();
            notification.appname("Sorbi").summary(&summary).body(&body);
            // the icon theme does not see inside Flatpaks and Snaps: the Flatpak exports it by id, a Snap's is a file
            #[cfg(target_os = "linux")]
            {
                let icon = std::env::var("FLATPAK_ID").ok().or_else(|| std::env::var("SNAP").ok().map(|snap| format!("{snap}/meta/gui/icon.svg")));
                notification.icon(icon.as_deref().unwrap_or("sorbi"));
            }
            let _ = notification.show();
        });
    }

    fn menu(&mut self, ui: &mut egui::Ui, t: f64) {
        let glass = self.saved.glass_ml;
        let units = self.units();
        let now = Local::now().naive_local();
        if ui.button(trf("Beber {amount}", &[("amount", &units.small(glass))])).clicked() {
            self.drink(glass, t);
        }
        ui.menu_button(tr("Beber otra cantidad…"), |ui| {
            for (ml, label) in quick_amounts(units, glass) {
                if ui.button(label).clicked() {
                    self.drink(ml, t);
                    ui.close();
                }
            }
        });
        if let Some(last) = self.last_drink()
            && ui.button(trf("Deshacer +{amount}", &[("amount", &units.small(last.ml))])).clicked()
        {
            self.undo(t);
        }
        ui.separator();
        ui.menu_button(tr("Pausar…"), |ui| {
            if ui.button(tr("15 min")).clicked() {
                self.pause_until(now + TimeDelta::minutes(15), t);
                ui.close();
            }
            if ui.button(tr("30 min")).clicked() {
                self.pause_until(now + TimeDelta::minutes(30), t);
                ui.close();
            }
            if ui.button(tr("1 h")).clicked() {
                self.pause_until(now + TimeDelta::hours(1), t);
                ui.close();
            }
            if ui.button(tr("Hasta mañana")).clicked() {
                self.pause_until(self.pause_until_tomorrow(now), t);
                ui.close();
            }
        });
        if ui.button(tr("Ajustes…")).clicked() {
            self.open_settings(ui.ctx());
        }
        if ui.button(tr("Salir")).clicked() {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    fn bubble_text(&self, st: &Status, t: f64) -> Option<(&str, f64)> {
        if t < self.welcome_until {
            return Some((tr("¡Hola! Haz clic en mí cada vez que bebas agua"), 0.0));
        }
        if let Some((text, since, secs)) = &self.anim.say
            && t < since + secs
        {
            return Some((text, *since));
        }
        match st.mood {
            Mood::Thirsty => Some((tr("¡Tengo sed!"), self.anim.mood_since)),
            Mood::Parched => Some((tr("Agua, porfa…"), self.anim.mood_since)),
            _ => None,
        }
    }

    /// Splashes and sloshing: drinks landing, hops landing, shakes, and the window being dragged.
    fn stir(&mut self, ctx: &egui::Context, t: f64, fill: f32, mood: Mood, live_pos: Option<Pos2>) {
        let crossed = |at: f64| self.last_t < at && t >= at;
        let fishbowl = self.fishbowl();
        let tank = buddy::fish_tank(fill);
        // only water you can see moves (and costs frames)
        let wet = buddy::wet(self.look(), fill);
        let spot = buddy::splash_spot(self.look());
        if crossed(self.anim.sip + SIP * buddy::FALL as f64) {
            if wet {
                self.water.splash(spot, 9.0);
            }
            if fishbowl {
                self.fish.feed(0.0, &tank); // food!
            }
        }
        if wet && crossed(self.anim.hop + HOP * 0.8) {
            self.water.splash(0.5, 3.0);
        }
        if wet && crossed(self.anim.wiggle) {
            self.water.shove(1.2);
        }
        if let Some(pos) = live_pos.or_else(|| ctx.input(|i| i.viewport().outer_rect.map(|r| r.min))) {
            if let Some((p0, t0)) = self.last_pos
                && t - t0 < 0.25
            {
                let v = (pos - p0) / ((t - t0).max(1.0 / 120.0) as f32);
                let a = (v - self.last_vel) / ((t - t0).max(1.0 / 120.0) as f32);
                // the water lags behind the glass: it piles up against the way the window speeds up
                if wet {
                    self.water.shove((-a.x * 0.00010).clamp(-1.0, 1.0));
                }
                self.last_vel = v;
            } else {
                self.last_vel = Vec2::ZERO;
            }
            self.last_pos = Some((pos, t));
        }
        if wet {
            self.water.step((t - self.last_t) as f32);
        } else if self.water.moving() {
            self.water = Water::default();
        }
        // the settings show the buddy too, even while it hides
        if fishbowl && (self.settings_open || !(self.hidden && t >= self.vanish_at + VANISH)) {
            self.fish.step(t, &tank, mood);
        }
        // slow, endless motion drifts while the water is stirred, the goldfish swims or the stars of a
        // goal met twinkle, and calms down with them
        let pace = if mood == Mood::Done || (fishbowl && self.fish.moving()) { 1.0 } else { self.water.activity() };
        self.anim.advance((t - self.last_t) * pace as f64);
        self.last_t = t;
    }

    /// Keeps the buddy standing on the same spot when its size changes in the settings.
    fn apply_zoom(&mut self, ctx: &egui::Context) {
        let zoom = self.saved.zoom();
        if (zoom - self.zoom).abs() < 0.001 {
            return;
        }
        let (old, new) = (window_size(self.zoom), window_size(zoom));
        if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(r.min + vec2((old.x - new.x) / 2.0, old.y - new.y)));
        }
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(new));
        self.zoom = zoom;
        self.last_pos = None;
    }

    fn open_settings(&mut self, ctx: &egui::Context) {
        self.autostart = autostart::is_enabled().unwrap_or(self.saved.autostart);
        self.settings_open = true;
        ctx.send_viewport_cmd_to(settings_id(), ViewportCommand::Focus);
    }

    fn settings(&mut self, ctx: &egui::Context, st: &Status, pose: &Pose, now: NaiveDateTime, t: f64) {
        let builder = egui::ViewportBuilder::default()
            .with_title("Sorbi")
            .with_app_id("sorbi")
            .with_inner_size([500.0, 720.0])
            .with_min_inner_size([420.0, 420.0])
            .with_transparent(false);
        let builder = match &self.icon {
            Some(icon) => builder.with_icon(icon.clone()),
            None => builder,
        };
        ctx.show_viewport_immediate(settings_id(), builder, |ui, _| {
            if ui.ctx().input(|i| i.viewport().close_requested()) {
                self.settings_open = false;
            }
            // the margin is inside the scroll area, so its bar runs along the window's edge, clear of the rows
            egui::Frame::new().fill(ui.visuals().panel_fill).show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .content_margin(egui::Margin::symmetric(22, 18))
                    .show(ui, |ui| self.settings_ui(ui, st, pose, now, t));
            });
        });
    }
    fn settings_ui(&mut self, ui: &mut egui::Ui, st: &Status, pose: &Pose, now: NaiveDateTime, t: f64) {
        self.take_drops(ui.ctx(), t);
        let avail = ui.available_width();
        let content_w = avail.min(MAX_SETTINGS_W);
        let pad = ((avail - content_w) / 2.0).max(0.0);
        if pad > 0.5 {
            ui.horizontal(|ui| {
                ui.add_space(pad);
                ui.allocate_ui_with_layout(vec2(content_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(content_w);
                    self.settings_body(ui, st, pose, now, t);
                });
            });
        } else {
            self.settings_body(ui, st, pose, now, t);
        }
    }

    fn settings_body(&mut self, ui: &mut egui::Ui, st: &Status, pose: &Pose, now: NaiveDateTime, t: f64) {
        let width = ui.available_width();
        let gap = ui.spacing().item_spacing.x;
        let cols = settings_columns(width);
        if ui.ctx().input(|i| !i.raw.hovered_files.is_empty()) {
            callout(ui, tr("Suéltalo para añadir este compañero"), "");
        }
        self.settings_header(ui, st, pose, now, t, cols > 1);
        match cols {
            1 => {
                self.settings_buddy(ui, st, pose, now, t, true);
                self.settings_profile(ui, true);
                self.settings_history(ui, now, true);
                self.settings_schedule(ui, true);
                self.settings_reminders(ui, true);
                self.settings_language(ui, true);
            }
            2 => {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = COL_GAP;
                    ui.columns(2, |cols| {
                        cols[0].spacing_mut().item_spacing.x = gap;
                        cols[1].spacing_mut().item_spacing.x = gap;
                        self.settings_buddy(&mut cols[0], st, pose, now, t, false);
                        self.settings_reminders(&mut cols[0], true);
                        self.settings_language(&mut cols[0], true);
                        self.settings_profile(&mut cols[1], false);
                        self.settings_schedule(&mut cols[1], true);
                        self.settings_history(&mut cols[1], now, true);
                    });
                });
            }
            _ => {
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(6.0);
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing.x = COL_GAP;
                    ui.columns(3, |cols| {
                        cols[0].spacing_mut().item_spacing.x = gap;
                        cols[1].spacing_mut().item_spacing.x = gap;
                        cols[2].spacing_mut().item_spacing.x = gap;
                        self.settings_buddy(&mut cols[0], st, pose, now, t, false);
                        self.settings_history(&mut cols[0], now, true);
                        self.settings_profile(&mut cols[1], false);
                        self.settings_reminders(&mut cols[1], true);
                        self.settings_schedule(&mut cols[2], false);
                        self.settings_language(&mut cols[2], true);
                    });
                });
            }
        }
        self.settings_footer(ui, cols > 1);
    }

    fn theme_toggle(&mut self, ui: &mut egui::Ui) {
        if theme_switch(ui).clicked() {
            let ctx = ui.ctx();
            let system = ctx.system_theme().unwrap_or_else(|| ctx.options(|o| o.fallback_theme));
            self.saved.dark = switched_look(ctx.theme(), system);
            ctx.set_theme(theme_preference(self.saved.dark));
        }
    }

    fn settings_summary(&mut self, ui: &mut egui::Ui, st: &Status, pose: &Pose, now: NaiveDateTime, t: f64, show_theme: bool) {
        let accent = ui.visuals().selection.bg_fill;
        let weak = ui.visuals().weak_text_color();
        let glass = self.saved.glass_ml;
        let units = self.units();
        ui.horizontal(|ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(112.0), Sense::click());
            buddy::paint(ui.painter(), rect, self.look(), pose, &self.water, &self.fish);
            if resp.on_hover_text(trf("Haz clic para beber {amount}", &[("amount", &units.small(glass))])).clicked() {
                self.drink(glass, t);
            }
            ui.vertical(|ui| {
                let title = if self.saved.schedule.share() < 1.0 { tr("Tu jornada") } else { tr("Hoy") };
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).color(weak));
                    if show_theme {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.theme_toggle(ui));
                    }
                });
                ui.label(
                    RichText::new(trf("{drunk} de {goal}", &[("drunk", &units.total(st.drunk)), ("goal", &units.total(st.goal))]))
                        .font(FontId::new(28.0, theme::heavy())),
                );
                ui.add(
                    egui::ProgressBar::new(st.drunk as f32 / st.goal as f32)
                        .desired_width(ui.available_width())
                        .desired_height(10.0)
                        .corner_radius(5)
                        .fill(accent),
                );
                if let Some(until) = self.saved.paused_until.filter(|&u| now < u) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(trf("En pausa: vuelvo {when}.", &[("when", &when(until, now))])).color(weak));
                        if ui.link(tr("Reanudar")).clicked() {
                            self.resume(now, t);
                        }
                    });
                } else {
                    match self.saved.hidden_until {
                        Some(until) if self.hidden && st.mood != Mood::Asleep => {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(trf("Vuelvo {when} para el siguiente vaso.", &[("when", &when(until, now))])).color(weak));
                                if ui.link(tr("Mostrar ahora")).clicked() {
                                    self.show(t);
                                }
                            });
                        }
                        _ => {
                            ui.label(RichText::new(status_line(st, &self.saved.schedule, now, units)).color(weak));
                        }
                    }
                }
            });
        });
    }

    fn undo_and_reset(&mut self, ui: &mut egui::Ui, st: &Status, t: f64, size: Vec2) {
        if ui.add_enabled(self.last_drink().is_some(), egui::Button::new(tr("Deshacer")).min_size(size)).clicked() {
            self.undo(t);
        }
        let question =
            if self.saved.schedule.share() < 1.0 { tr("¿Poner a 0 lo que has bebido en esta jornada?") } else { tr("¿Poner a 0 lo que has bebido hoy?") };
        let reset = ui.add_enabled(st.drunk > 0, egui::Button::new(tr("Reiniciar")).min_size(size));
        egui::Popup::menu(&reset).style(theme::menu).show(|ui| {
            // lined up with the words of the button under it
            egui::Frame::new().inner_margin(ui.spacing().button_padding).show(ui, |ui| ui.label(question));
            if ui.button(tr("Sí, poner a 0")).clicked() {
                self.reset(t);
                ui.close();
            }
        });
    }

    fn settings_header(&mut self, ui: &mut egui::Ui, st: &Status, pose: &Pose, now: NaiveDateTime, t: f64, wide: bool) {
        let accent = ui.visuals().selection.bg_fill;
        let on_accent = ui.visuals().selection.stroke.color;
        let glass = self.saved.glass_ml;
        let units = self.units();
        let width = ui.available_width();
        let gap = ui.spacing().item_spacing.x;
        if wide {
            let actions_w = 270.0;
            let left_w = (width - actions_w - COL_GAP).max(300.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = COL_GAP;
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(vec2(left_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.set_width(left_w);
                        self.settings_summary(ui, st, pose, now, t, false);
                    });
                    ui.allocate_ui_with_layout(vec2(actions_w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.set_width(actions_w);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.theme_toggle(ui));
                        let main_w = actions_w - ROW_H - gap;
                        ui.horizontal(|ui| {
                            let drink = egui::Button::new(RichText::new(trf("Beber {amount}", &[("amount", &units.small(glass))])).color(on_accent))
                                .fill(accent)
                                .min_size(vec2(main_w, ROW_H));
                            if ui.add(drink).clicked() {
                                self.drink(glass, t);
                            }
                            let more = ui.add_sized([ROW_H, ROW_H], egui::Button::new("…")).on_hover_text(tr("Otra cantidad"));
                            egui::Popup::menu(&more).style(theme::menu).show(|ui| {
                                for (ml, label) in quick_amounts(units, glass) {
                                    if ui.button(label).clicked() {
                                        self.drink(ml, t);
                                        ui.close();
                                    }
                                }
                            });
                        });
                        let half = vec2((actions_w - gap) / 2.0, ROW_H);
                        ui.horizontal(|ui| self.undo_and_reset(ui, st, t, half));
                    });
                });
            });
        } else {
            self.settings_summary(ui, st, pose, now, t, true);
            ui.add_space(4.0);
            let third = (width - 2.0 * gap) / 3.0;
            let drink_w = (third - ROW_H - gap).max(90.0);
            ui.horizontal(|ui| {
                let drink = egui::Button::new(RichText::new(trf("Beber {amount}", &[("amount", &units.small(glass))])).color(on_accent))
                    .fill(accent)
                    .min_size(vec2(drink_w, ROW_H));
                if ui.add(drink).clicked() {
                    self.drink(glass, t);
                }
                let more = ui.add_sized([ROW_H, ROW_H], egui::Button::new("…")).on_hover_text(tr("Otra cantidad"));
                egui::Popup::menu(&more).style(theme::menu).show(|ui| {
                    for (ml, label) in quick_amounts(units, glass) {
                        if ui.button(label).clicked() {
                            self.drink(ml, t);
                            ui.close();
                        }
                    }
                });
                self.undo_and_reset(ui, st, t, vec2(third, ROW_H));
            });
        }
    }

    fn settings_buddy(&mut self, ui: &mut egui::Ui, st: &Status, pose: &Pose, now: NaiveDateTime, t: f64, divider: bool) {
        let weak = ui.visuals().weak_text_color();
        let width = ui.available_width();
        let gap = ui.spacing().item_spacing.x;
        let hint = if self.saved.stay {
            tr("Se queda siempre a la vista y te avisa cuando toca beber.")
        } else {
            tr("Después de beber se esconde y vuelve cuando toca el siguiente vaso.")
        };
        section(ui, tr("Tu compañero"), Some(hint), divider);
        // the built-in buddies first, then the ones from packs: six to a row, five in a narrow window
        let per_row = ((width + gap) / (64.0 + gap)).floor().clamp(3.0, 6.0) as usize;
        let tile = (width - (per_row - 1) as f32 * gap) / per_row as f32;
        let current = self.current();
        let mut picked = None;
        for row in self.choices().chunks(per_row) {
            ui.horizontal(|ui| {
                for &choice in row {
                    let (look, author) = match choice {
                        Choice::Builtin(style) => (Look::Builtin(style), None),
                        Choice::Pack(i) => (Look::Pack(&self.packs[i]), self.packs[i].author.as_deref()),
                    };
                    let resp = buddy_tile(ui, look, choice == current, pose, tile);
                    let resp = match author {
                        Some(author) => resp.on_hover_text(trf("Hecho por {author}", &[("author", &author)])),
                        None => resp,
                    };
                    if resp.clicked() {
                        picked = Some(choice);
                    }
                }
            });
        }
        if let Some(choice) = picked {
            self.choose(ui.ctx(), choice, t);
        }
        if ui.checkbox(&mut self.saved.daily, tr("Un compañero distinto cada día")).changed() {
            self.saved.daily_on = Some(buddy_day(&self.saved.schedule, now)); // today's stays; tomorrow brings another
        }
        if let Some(root) = pack_root() {
            ui.label(RichText::new(tr("¿Tienes un compañero hecho por otra persona? Arrastra su carpeta a esta ventana para añadirlo.")).small().color(weak));
            let half = vec2((width - gap) / 2.0, ROW_H);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(tr("Abrir carpeta de compañeros")).min_size(half)).clicked() {
                    open_folder(&root);
                }
                if ui.add(egui::Button::new(tr("Buscar compañeros nuevos")).min_size(half)).clicked() {
                    self.rescan(ui.ctx());
                }
            });
            ui.hyperlink_to(RichText::new(tr("Cómo crear tu propio compañero")).small(), PACK_GUIDE);
            if let Some(note) = &self.pack_note {
                ui.label(RichText::new(note).small());
            }
            for problem in &self.pack_problems {
                ui.label(RichText::new(trf("No puedo usar {problem}", &[("problem", problem)])).small().color(ui.visuals().warn_fg_color));
            }
        }
        let stay = &mut self.saved.stay;
        let stayed = *stay;
        row(ui, tr("Al beber"), |ui, w, _| segmented(ui, w, stay, &[(false, tr("Se esconde")), (true, tr("Se queda a la vista"))]));
        if self.saved.stay && !stayed && self.hidden && st.mood != Mood::Asleep {
            self.show(t); // asked to stay: no need to wait for the next glass
        }
        let size = &mut self.saved.size;
        row(ui, tr("Tamaño"), |ui, w, label| slider(ui, w, label, size, 0.5..=2.0, 0.05, |v| format!("{:.0} %", v * 100.0)));
        let opacity = &mut self.saved.opacity;
        row(ui, tr("Opacidad"), |ui, w, label| slider(ui, w, label, opacity, 0.4..=1.0, 0.05, |v| format!("{:.0} %", v * 100.0)));
        ui.checkbox(&mut self.saved.locked, tr("Bloquear posición del compañero"));
    }

    fn settings_profile(&mut self, ui: &mut egui::Ui, divider: bool) {
        let units = self.units();
        section(ui, tr("Sobre ti"), Some(tr("Opcional. Con tu sexo, edad y peso calculo mejor cuánta agua necesitas.")), divider);
        let profile = &mut self.saved.profile;
        row(ui, tr("Sexo"), |ui, w, _| {
            segmented(ui, w, &mut profile.sex, &[(None, tr("Sin indicar")), (Some(Sex::Female), tr("Mujer")), (Some(Sex::Male), tr("Hombre"))])
        });
        row(ui, tr("Edad"), |ui, w, label| optional(ui, w, label, &mut profile.age, 30, 14..=100, 0.2, |n| i18n::years(n as u32), tr("Indicar edad")));
        row(ui, tr("Peso"), |ui, w, label| match units {
            Units::Metric => optional(ui, w, label, &mut profile.weight_kg, 70.0, 30.0..=250.0, 0.2, |_| " kg".to_owned(), tr("Indicar peso")),
            Units::Imperial => {
                let prev_lb = profile.weight_kg.map(|kg| i18n::kg_to_lb(kg).round());
                let mut lb = prev_lb;
                optional(ui, w, label, &mut lb, 154.0, 66.0..=550.0, 0.2, |_| " lb".to_owned(), tr("Indicar peso"));
                if lb != prev_lb {
                    profile.weight_kg = lb.map(i18n::lb_to_kg);
                }
            }
        });
        let auto_goal = hydration::daily_goal_ml(&Profile { goal_ml: None, ..profile.clone() });
        row(ui, tr("Objetivo"), |ui, w, label| match units {
            Units::Metric => optional(ui, w, label, &mut profile.goal_ml, auto_goal, 500..=6000, 10.0, |_| " ml".to_owned(), tr("Fijar objetivo propio")),
            Units::Imperial => {
                let prev_oz = profile.goal_ml.map(|ml| units.fl_oz(ml));
                let mut oz = prev_oz;
                optional(ui, w, label, &mut oz, units.fl_oz(auto_goal), 16..=200, 0.5, |_| " fl oz".to_owned(), tr("Fijar objetivo propio"));
                if oz != prev_oz {
                    profile.goal_ml = oz.map(i18n::fl_oz_to_ml);
                }
            }
        });
        let daily = hydration::daily_goal_ml(profile);
        callout(ui, &trf("Necesitas unos {amount} al día", &[("amount", &units.total(daily))]), &hydration::explain(profile, units));
        sources(ui, profile);
    }

    fn settings_history(&self, ui: &mut egui::Ui, now: NaiveDateTime, divider: bool) {
        let units = self.units();
        let daily = hydration::daily_goal_ml(&self.saved.profile);
        let days = hydration::history(now, &self.saved.drinks, &self.saved.schedule, daily, 7);
        let streak = hydration::streak(now, &self.saved.drinks, &self.saved.schedule, daily);
        let hint = match streak {
            0 => tr("Cumple tu objetivo para empezar una racha.").to_owned(),
            1 => tr("Racha de 1 día").to_owned(),
            n => trf("Racha de {days} días", &[("days", &n)]),
        };
        section(ui, tr("Últimos 7 días"), Some(&hint), divider);
        let width = ui.available_width();
        let chart_h = 88.0;
        let (rect, _) = ui.allocate_exact_size(vec2(width, chart_h), Sense::hover());
        let max_ml = days.iter().map(|d| d.drunk.max(d.goal)).max().unwrap_or(1).max(1) as f32;
        let labels_h = 18.0;
        let top_pad = 6.0;
        let plot = Rect::from_min_max(rect.min + vec2(0.0, top_pad), pos2(rect.max.x, rect.max.y - labels_h));
        let accent = ui.visuals().selection.bg_fill;
        let weak = ui.visuals().weak_text_color();
        let muted = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let col_w = plot.width() / 7.0;
        let bar_w = (col_w * 0.56).min(28.0);
        let names = day_names();
        if let Some(goal) = days.last().map(|d| d.goal) {
            let gy = plot.bottom() - plot.height() * (goal as f32 / max_ml);
            ui.painter().line_segment([pos2(plot.left(), gy), pos2(plot.right(), gy)], Stroke::new(1.0, muted));
        }
        for (i, day) in days.iter().enumerate() {
            let cx = plot.left() + col_w * (i as f32 + 0.5);
            let frac = (day.drunk as f32 / max_ml).clamp(0.0, 1.0);
            let bar_h = if day.drunk > 0 { (plot.height() * frac).max(4.0) } else { 3.0 };
            let bar = Rect::from_min_max(pos2(cx - bar_w / 2.0, plot.bottom() - bar_h), pos2(cx + bar_w / 2.0, plot.bottom()));
            let color = if day.drunk >= day.goal {
                accent
            } else if day.drunk > 0 {
                accent.gamma_multiply(0.55)
            } else {
                muted
            };
            ui.painter().rect_filled(bar, CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 }, color);
            let wd = day.date.weekday().num_days_from_monday() as usize;
            ui.painter().text(pos2(cx, rect.bottom() - 8.0), Align2::CENTER_CENTER, names[wd].0, FontId::proportional(11.5), weak);
            let col_rect = Rect::from_min_max(pos2(plot.left() + col_w * i as f32, rect.top()), pos2(plot.left() + col_w * (i as f32 + 1.0), rect.bottom()));
            let tip = if day.active {
                format!("{}: {} / {}", names[wd].1, units.total(day.drunk), units.total(day.goal))
            } else {
                format!("{}: {} ({})", names[wd].1, units.total(day.drunk), tr("Día libre"))
            };
            ui.interact(col_rect, ui.make_persistent_id(("history", i)), Sense::hover()).on_hover_text(tip);
        }
    }

    fn settings_schedule(&mut self, ui: &mut egui::Ui, divider: bool) {
        let gap = ui.spacing().item_spacing.x;
        let glass = self.saved.glass_ml;
        let units = self.units();
        let daily = hydration::daily_goal_ml(&self.saved.profile);
        section(ui, tr("Tu horario"), Some(tr("Solo te acompaño y te aviso durante estas horas.")), divider);
        let schedule = &mut self.saved.schedule;
        row(ui, tr("Horario"), |ui, w, _| {
            let word = ui.painter().layout_no_wrap(tr("a").to_owned(), egui::TextStyle::Body.resolve(ui.style()), Color32::WHITE);
            let between = word.size().x.max(10.0) + 2.0;
            let half = (w - between - 2.0 * gap) / 2.0;
            time_edit(ui, half, &mut schedule.start, tr("Hora de inicio"));
            ui.add_sized([between, ROW_H], egui::Label::new(tr("a")));
            time_edit(ui, half, &mut schedule.end, tr("Hora de fin"));
        });
        row(ui, tr("Días"), |ui, w, _| days(ui, w, &mut schedule.days));
        row(ui, tr("Despierto"), |ui, w, label| {
            slider(ui, w, label, &mut schedule.awake_hours, 12.0..=20.0, 0.5, |v| trf("{hours} h", &[("hours", &i18n::number(v))]))
        });
        let goal = hydration::period_goal(daily, schedule);
        let every = schedule.minutes() as f32 * glass as f32 / goal as f32;
        let (title, detail) = if schedule.share() >= 1.0 {
            (trf("Tu horario cubre todo el día: {amount}", &[("amount", &units.total(goal))]), String::new())
        } else {
            (
                trf("En tu horario te tocan {amount}", &[("amount", &units.total(goal))]),
                trf(
                    "Son {window} de tus {awake} h despierto: el {share} % de tus {daily} diarios.",
                    &[
                        ("window", &hours(schedule.minutes())),
                        ("awake", &i18n::number(schedule.awake_hours)),
                        ("share", &format!("{:.0}", schedule.share() * 100.0)),
                        ("daily", &units.total(daily)),
                    ],
                ),
            )
        };
        let rhythm = trf("Toca un vaso de {amount} cada {every}, más o menos.", &[("amount", &units.small(glass)), ("every", &hours(every.round() as u32))]);
        callout(ui, &title, format!("{detail} {rhythm}").trim());
    }

    fn settings_reminders(&mut self, ui: &mut egui::Ui, divider: bool) {
        let units = self.units();
        section(ui, tr("Avisos"), None, divider);
        let glass_ml = &mut self.saved.glass_ml;
        row(ui, tr("Tu vaso"), |ui, w, _| match units {
            Units::Metric => segmented(ui, w, glass_ml, &[(150, "150 ml"), (200, "200 ml"), (250, "250 ml"), (330, "330 ml"), (500, "500 ml")]),
            Units::Imperial => {
                let prev_oz = units.fl_oz(*glass_ml);
                let mut oz = prev_oz;
                segmented(ui, w, &mut oz, &[(6, "6 fl oz"), (8, "8 fl oz"), (12, "12 fl oz"), (16, "16 fl oz"), (20, "20 fl oz")]);
                if oz != prev_oz {
                    *glass_ml = i18n::fl_oz_to_ml(oz);
                }
            }
        });
        row(ui, tr("Otro tamaño"), |ui, w, label| match units {
            Units::Metric => {
                ui.add_sized([w, ROW_H], egui::DragValue::new(glass_ml).range(50..=2000).speed(5.0).suffix(" ml")).labelled_by(label);
            }
            Units::Imperial => {
                let prev_oz = units.fl_oz(*glass_ml);
                let mut oz = prev_oz;
                ui.add_sized([w, ROW_H], egui::DragValue::new(&mut oz).range(2..=68).speed(0.3).suffix(" fl oz")).labelled_by(label);
                if oz != prev_oz {
                    *glass_ml = i18n::fl_oz_to_ml(oz);
                }
            }
        });
        ui.checkbox(&mut self.saved.notify, tr("Avisarme también con notificaciones del sistema"));
        if ui.checkbox(&mut self.saved.sound, tr("Sonido suave al avisar")).changed() && self.saved.sound {
            sound::play();
        }
        let mut launch = self.autostart;
        if ui.checkbox(&mut launch, tr("Abrir Sorbi al iniciar sesión")).changed() {
            match autostart::set_enabled(launch) {
                Ok(()) => {
                    self.autostart = launch;
                    self.saved.autostart = launch;
                }
                Err(err) => eprintln!("sorbi: cannot change autostart: {err}"),
            }
        }
    }

    fn settings_language(&mut self, ui: &mut egui::Ui, divider: bool) {
        let width = ui.available_width();
        section(ui, tr("Idioma"), None, divider);
        let auto = trf("Automático ({lang})", &[("lang", &Lang::system().name())]);
        let mut choice = self.saved.language;
        egui::ComboBox::from_id_salt("language")
            .width(width)
            .height(480.0)
            .popup_style(theme::menu.into())
            .selected_text(choice.map_or(auto.clone(), |l| l.name().to_owned()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut choice, None, auto);
                for lang in Lang::ALL {
                    ui.selectable_value(&mut choice, Some(lang), lang.name());
                }
            });
        if choice != self.saved.language {
            self.saved.language = choice;
            self.apply_language(ui.ctx());
        }
        section(ui, tr("Unidades"), None, true);
        let auto_units = trf("Automático ({lang})", &[("lang", &Units::system().short_name())]);
        let mut units_choice = self.saved.units;
        egui::ComboBox::from_id_salt("units")
            .width(width)
            .popup_style(theme::menu.into())
            .selected_text(units_choice.map_or(auto_units.clone(), |u| u.name().to_owned()))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut units_choice, None, auto_units);
                for u in Units::ALL {
                    ui.selectable_value(&mut units_choice, Some(u), u.name());
                }
            });
        if units_choice != self.saved.units {
            self.saved.units = units_choice;
        }
    }

    fn settings_footer(&self, ui: &mut egui::Ui, wide: bool) {
        let weak = ui.visuals().weak_text_color();
        let width = ui.available_width();
        if wide {
            ui.add_space(14.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(tr("Tus datos se guardan solo en este equipo.")).small().color(weak));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(tr("Salir de Sorbi")).min_size(vec2(180.0, ROW_H))).clicked() {
                        ui.ctx().send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
                    }
                });
            });
        } else {
            ui.add_space(18.0);
            if ui.add_sized([width, ROW_H], egui::Button::new(tr("Salir de Sorbi"))).clicked() {
                ui.ctx().send_viewport_cmd_to(ViewportId::ROOT, ViewportCommand::Close);
            }
            ui.vertical_centered(|ui| ui.label(RichText::new(tr("Tus datos se guardan solo en este equipo.")).small().color(weak)));
        }
    }
}

impl eframe::App for App {
    /// Reminders live here: unlike `ui`, eframe keeps calling this while the window is hidden.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let t = ctx.input(|i| i.time);
        #[cfg(target_os = "windows")]
        if !self.window_styled && make_desktop_pet(frame).is_some() {
            self.window_styled = true;
        }
        if !self.window_ready {
            // eframe shows the window only after its first frame and X11 window managers ignore
            // requests made before that, so set the window up again once it is on screen.
            if self.started.elapsed() > Duration::from_millis(500) {
                self.window_ready = true;
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(egui::WindowLevel::AlwaysOnTop));
                #[cfg(target_os = "linux")]
                make_desktop_pet(frame);
                // A saved spot can be off-screen after unplugging a monitor.
                self.place |= !on_some_monitor(frame);
            } else {
                ctx.request_repaint_after(Duration::from_millis(600));
            }
        }
        if self.place {
            self.place = false;
            if let Some(corner) = bottom_right_corner(frame, window_size(self.zoom)) {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(corner));
            }
        }
        let now = Local::now().naive_local();
        // A second launch asks for the buddy and its settings.
        if show_request().is_some_and(|path| std::fs::remove_file(path).is_ok()) {
            self.open_settings(ctx);
            self.show(t);
        }
        let actions: Vec<TrayAction> = self.tray.as_ref().map(|tray| tray.actions.try_iter().collect()).unwrap_or_default();
        for action in actions {
            match action {
                TrayAction::Show => {
                    if !self.hidden {
                        self.anim.wiggle = t; // already out: it waves so you can spot it
                    }
                    self.show(t);
                }
                TrayAction::Drink => self.drink(self.saved.glass_ml, t),
                TrayAction::Pause1h => self.pause_until(now + TimeDelta::hours(1), t),
                TrayAction::PauseTomorrow => self.pause_until(self.pause_until_tomorrow(now), t),
                TrayAction::Settings => self.open_settings(ctx),
                TrayAction::Quit => ctx.send_viewport_cmd(ViewportCommand::Close),
            }
        }
        if self.saved.paused_until.is_some_and(|until| now >= until) {
            self.saved.paused_until = None;
            // The pause hid the buddy until now, which is not when the next glass is due.
            match wake_after_pause(&self.saved, self.hidden, self.status(now).mood, now) {
                Wake::Show => self.show(t),
                // `now` brings it back with the reminder in the block below.
                Wake::Remind => self.saved.hidden_until = Some(now),
                Wake::WaitUntil(at) => self.saved.hidden_until = at,
                Wake::Leave => {}
            }
        }
        let day = buddy_day(&self.saved.schedule, now);
        if self.saved.daily && self.saved.daily_on != Some(day) {
            self.saved.daily_on = Some(day);
            self.random_buddy(ctx, t);
        }
        self.st = self.status(now);
        let st = self.st;
        let units = self.units();
        if let Some(tray) = &mut self.tray {
            let mut tooltip = trf("{drunk} de {goal}", &[("drunk", &units.total(st.drunk)), ("goal", &units.total(st.goal))]);
            if let Some(until) = self.saved.paused_until.filter(|&u| now < u) {
                tooltip += &format!("\n{}", trf("En pausa: vuelvo {when}.", &[("when", &when(until, now))]));
            } else if let Some(next) = self.saved.hidden_until.filter(|_| self.hidden) {
                tooltip += &format!("\n{}", trf("Vuelvo {when}", &[("when", &when(next, now))]));
            }
            if !cfg!(target_os = "linux") {
                tooltip.insert_str(0, "Sorbi\n"); // Linux shows the title above it already
            }
            if tooltip != tray.tooltip {
                let _ = tray.icon.set_tooltip(Some(&tooltip));
                tray.tooltip = tooltip;
            }
        }
        self.react(&st, now, t);
        // The schedule changed while away: wait for its next window, not for a time already gone.
        if self.hidden && st.mood == Mood::Asleep && self.saved.hidden_until.is_some_and(|until| now >= until) {
            self.saved.hidden_until = self.saved.schedule.next_start(now);
        }
        // Time for the next glass: back it comes.
        if !self.is_paused(now) && self.hidden && st.mood != Mood::Asleep && self.saved.hidden_until.is_some_and(|until| now >= until) {
            self.show(t);
            self.anim.say = Some((tr("¡Toca beber agua!").into(), t, 12.0));
            self.anim.wiggle = t + APPEAR;
            let body = trf("{name} ha vuelto: toca un vaso de {amount}.", &[("name", &self.look().name()), ("amount", &units.small(self.saved.glass_ml))]);
            self.notify(tr("¡Hora de beber agua!"), body);
        }
        let away = self.hidden && t >= self.vanish_at + VANISH;
        if away != self.passthrough {
            self.passthrough = away;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(away));
        }
        self.saved.store(&mut self.stored);
        if ctx.input(|i| i.viewport().visible() == Some(false)) {
            // Hidden: input time stays frozen at the last shown frame, so no animation would ever
            // end. Only keep an eye on the clock for reminders.
            ctx.request_repaint_after(Duration::from_secs(10));
        } else if away && !self.settings_open {
            // Out of sight: wake up for the next glass, or for a second launch asking for us.
            let secs = self.saved.hidden_until.map_or(4.0, |until| (until - now).num_milliseconds() as f64 / 1000.0);
            ctx.request_repaint_after(Duration::from_secs_f64(secs.clamp(0.05, 4.0)));
        } else {
            self.anim.tick(t, st.mood);
            self.anim.schedule(ctx, t, self.welcome_until);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let t = ctx.input(|i| i.time);
        let now = Local::now().naive_local();
        let st = self.st;
        self.apply_zoom(&ctx);
        #[cfg(target_os = "windows")]
        let live_pos = if let Some((gx, gy)) = self.drag_grab {
            if self.hidden || !ctx.input(|i| i.pointer.primary_down()) {
                self.drag_grab = None;
                None
            } else if let (Some((cx, cy)), Some(w)) = (cursor_screen_pos(), frame.winit_window()) {
                let target = winit::dpi::PhysicalPosition::new(cx - gx, cy - gy);
                w.set_outer_position(target);
                let scale = w.scale_factor() as f32;
                let pos = pos2(target.x as f32 / scale, target.y as f32 / scale);
                self.saved.pos = Some([pos.x.round(), pos.y.round()]);
                Some(pos)
            } else {
                None
            }
        } else {
            None
        };
        #[cfg(not(target_os = "windows"))]
        let live_pos = {
            let _ = frame;
            None
        };
        let fill = ctx.animate_value_with_time(Id::unique("fill"), st.drunk as f32 / st.goal as f32, 0.9);
        self.stir(&ctx, t, fill, st.mood, live_pos);

        let zoom = self.zoom;
        let area = ui.max_rect();
        let size = BUDDY * zoom;
        let feet = pos2(area.center().x, area.bottom() - 6.0 * zoom);
        let full = Rect::from_min_max(feet - vec2(size / 2.0, size), feet + vec2(size / 2.0, 0.0));
        let sense = if self.hidden {
            Sense::hover()
        } else if self.saved.locked {
            Sense::click()
        } else {
            Sense::click_and_drag()
        };
        let units = self.units();
        let resp = ui.interact(full.shrink(12.0 * zoom), Id::unique("buddy"), sense);
        resp.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Button,
                true,
                trf("{name}: beber {amount}", &[("name", &self.look().name()), ("amount", &units.small(self.saved.glass_ml))]),
            )
        });
        if !self.hidden {
            if !self.saved.locked && resp.drag_started_by(egui::PointerButton::Primary) {
                self.was_dragged = true;
                #[cfg(target_os = "windows")]
                {
                    let grab = (|| {
                        let (cx, cy) = cursor_screen_pos()?;
                        let pos = frame.winit_window()?.outer_position().ok()?;
                        Some((cx - pos.x, cy - pos.y))
                    })();
                    if let Some(grab) = grab {
                        self.drag_grab = Some(grab);
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                    }
                }
                #[cfg(not(target_os = "windows"))]
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            if resp.clicked() && !self.was_dragged {
                self.drink(self.saved.glass_ml, t);
            }
            if !ctx.input(|i| i.pointer.primary_down()) && !resp.clicked() {
                self.was_dragged = false;
            }
        }
        let hovered = resp.hovered() && !self.hidden;
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if !self.hidden {
            egui::Popup::context_menu(&resp).style(theme::menu).show(|ui| self.menu(ui, t));
        }

        let mut pose = self.anim.pose(t, st.mood, fill);
        if let Some(ptr) = ctx.input(|i| i.pointer.hover_pos()) {
            let v = (ptr - full.center()) / (70.0 * zoom);
            pose.look = if v.length() > 1.0 { v.normalized() } else { v };
            if hovered && self.fishbowl() {
                self.fish.notice(t, (ptr - feet) / (size / 100.0), &buddy::fish_tank(fill));
            }
        }
        if let Some((scale, alpha)) = self.presence(t) {
            let s = size * scale;
            let rect = Rect::from_min_max(feet - vec2(s / 2.0, s), feet + vec2(s / 2.0, 0.0));
            let mut buddy_painter = ui.painter().clone();
            buddy_painter.set_opacity(alpha * self.saved.opacity());
            let top = buddy::paint(&buddy_painter, rect, self.look(), &pose, &self.water, &self.fish);
            let mut painter = ui.painter().clone();
            painter.set_opacity(alpha);
            let dark = ui.visuals().dark_mode;
            if !self.hidden && scale == 1.0 {
                if hovered {
                    progress_pill(&painter, area, top, &st, zoom, dark, units);
                } else if let Some((text, since)) = self.bubble_text(&st, t) {
                    speech_bubble(&painter, area, top, text, ((t - since) / BUBBLE) as f32, zoom, dark);
                }
            }
            if let Some((text, since)) = &self.anim.pop {
                let k = ((t - since) / POP) as f32;
                if k < 1.0 {
                    let at = pos2(full.center().x + 30.0 * zoom, top.max(full.top()) + (26.0 - 24.0 * ease_out(k)) * zoom);
                    pop_label(&painter, at, text, 1.0 - k * k, zoom, dark);
                }
            }
        }
        if self.hidden {
            let k = ((t - self.vanish_at) / VANISH) as f32;
            if (0.45..1.0).contains(&k) {
                burst(ui.painter(), feet - vec2(0.0, size * 0.4), (k - 0.45) / 0.55, zoom);
            }
        }

        if self.settings_open {
            self.settings(&ctx, &st, &pose, now, t);
        }
        if let Some(r) = ctx.input(|i| i.viewport().outer_rect.filter(|_| i.viewport().minimized != Some(true))) {
            self.saved.pos = Some([r.min.x.round(), r.min.y.round()]);
        }
        self.saved.store(&mut self.stored);

        // Frames while anything moves; otherwise sleep until the next idle event.
        let frame = Duration::from_millis(16);
        if self.hidden && t < self.vanish_at {
            ctx.request_repaint_after(Duration::from_secs_f64(self.vanish_at - t));
        } else if (self.hidden && t < self.vanish_at + VANISH) || (!self.hidden && t < self.appear_at + APPEAR) {
            ctx.request_repaint_after(frame);
        }
        if self.settings_open || !(self.hidden && t >= self.vanish_at + VANISH) {
            self.anim.schedule(&ctx, t, self.welcome_until);
            #[cfg(target_os = "windows")]
            if self.drag_grab.is_some() {
                ctx.request_repaint_after(frame);
            }
            if self.water.moving() {
                ctx.request_repaint_after(frame);
            }
            // the stars of a goal met twinkle for as long as they show
            if st.mood == Mood::Done {
                ctx.request_repaint_after(Duration::from_millis(33));
            }
            // the goldfish swims at 30 frames a second and sleeps while it rests
            if self.fishbowl() {
                let wait = if self.fish.moving() { 1.0 / 30.0 } else { (self.fish.wake_at() - t).clamp(0.0, 3600.0) };
                ctx.request_repaint_after(Duration::from_secs_f64(wait));
            }
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
}

fn on_some_monitor(frame: &eframe::Frame) -> bool {
    let Some(w) = frame.winit_window() else { return true };
    let Ok(p) = w.outer_position() else { return true }; // Wayland keeps windows on screen itself
    let s = w.outer_size();
    w.available_monitors().any(|m| {
        let (mp, ms) = (m.position(), m.size());
        p.x < mp.x + ms.width as i32 && mp.x < p.x + s.width as i32 && p.y < mp.y + ms.height as i32 && mp.y < p.y + s.height as i32
    })
}

/// Bottom-right corner of the main monitor, clear of a taskbar or dock.
fn bottom_right_corner(frame: &eframe::Frame, window: Vec2) -> Option<Pos2> {
    let w = frame.winit_window()?;
    let m = w.primary_monitor().or_else(|| w.available_monitors().next())?;
    let (p, s, k) = (m.position(), m.size(), m.scale_factor() as f32);
    Some(pos2((p.x as f32 + s.width as f32) / k - window.x - 24.0, (p.y as f32 + s.height as f32) / k - window.y - 90.0))
}

/// Keeps the buddy out of the taskbar, the pager and Alt+Tab, on every virtual desktop.
/// Only X11 window managers (KWin under XWayland included) take these hints from a client.
#[cfg(target_os = "linux")]
fn make_desktop_pet(frame: &eframe::Frame) -> Option<()> {
    use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    use x11rb::connection::Connection as _;
    use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt as _, EventMask};
    let window = match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(h) => h.window as u32,
        RawWindowHandle::Xcb(h) => h.window.get(),
        _ => return None,
    };
    let (conn, screen) = x11rb::connect(None).ok()?;
    let root = conn.setup().roots[screen].root;
    let atom = |name: &str| Some(conn.intern_atom(false, name.as_bytes()).ok()?.reply().ok()?.atom);
    let send = |kind: u32, data: [u32; 5]| {
        let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        conn.send_event(false, root, mask, ClientMessageEvent::new(32, window, kind, data)).ok()
    };
    let state = atom("_NET_WM_STATE")?;
    // [action 1 = add, first property, second property, source 1 = application]
    send(state, [1, atom("_NET_WM_STATE_SKIP_TASKBAR")?, atom("_NET_WM_STATE_SKIP_PAGER")?, 1, 0])?;
    send(state, [1, atom("_KDE_NET_WM_STATE_SKIP_SWITCHER")?, atom("_NET_WM_STATE_STICKY")?, 1, 0])?;
    send(atom("_NET_WM_DESKTOP")?, [0xFFFF_FFFF, 1, 0, 0, 0])?;
    conn.flush().ok()
}

/// Turns off the drop shadow and 1 px frame border that egui-winit turns on for undecorated Windows windows.
#[cfg(target_os = "windows")]
fn make_desktop_pet(frame: &eframe::Frame) -> Option<()> {
    use winit::platform::windows::WindowExtWindows as _;
    let w = frame.winit_window()?;
    w.set_undecorated_shadow(false);
    w.set_border_color(None);
    Some(())
}

/// Current cursor position in physical screen coordinates, so dragging keeps the render loop live.
#[cfg(target_os = "windows")]
fn cursor_screen_pos() -> Option<(i32, i32)> {
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }
    unsafe extern "system" {
        fn GetCursorPos(pt: *mut Point) -> i32;
    }
    let mut pt = Point { x: 0, y: 0 };
    (unsafe { GetCursorPos(&mut pt) } != 0).then_some((pt.x, pt.y))
}

fn settings_id() -> ViewportId {
    ViewportId::from_hash_of("settings")
}

// ---------------------------------------------------------------- animation clock

const LONG_AGO: f64 = -1000.0;
/// A buddy to pick: a built-in one, or an installed pack (its place in `App::packs`).
#[derive(Clone, Copy, PartialEq)]
enum Choice {
    Builtin(Style),
    Pack(usize),
}

/// How to make a buddy pack.
const PACK_GUIDE: &str = "https://github.com/Zeyckler/sorbi/blob/main/docs/buddy-packs.md";
const BLINK: f64 = 0.16;
const HOP: f64 = 0.6;
const WIGGLE: f64 = 0.9;
const SIP: f64 = 1.1;
const CHEER: f64 = 2.2;
const LOOK: f64 = 1.6;
const BREATH: f64 = 2.0;
const POP: f64 = 1.2;
const BUBBLE: f64 = 0.35;

/// Start times of the animations. Nothing runs between them, so an idle buddy costs no CPU.
struct Anim {
    seed: u32,
    blink: f64,
    next_blink: f64,
    look: f64,
    next_look: f64,
    look_dir: Vec2,
    breath: f64,
    next_breath: f64,
    hop: f64,
    wiggle: f64,
    sip: f64,
    cheer: f64,
    mood_since: f64,
    pop: Option<(String, f64)>,
    say: Option<(String, f64, f64)>,
    /// The clock of slow, endless motion (the sea's roll, weeds swaying). It only runs on smooth
    /// frames: an idle buddy draws a frame now and then (a blink every few seconds), and a clock
    /// that kept up with real time would make that motion jump at each one.
    clock: f64,
}

impl Anim {
    fn new() -> Self {
        Self {
            seed: 0x9E37_79B9,
            blink: LONG_AGO,
            next_blink: 1.5,
            look: LONG_AGO,
            next_look: 8.0,
            look_dir: Vec2::ZERO,
            breath: LONG_AGO,
            next_breath: 1.0,
            clock: 0.0,
            hop: LONG_AGO,
            wiggle: LONG_AGO,
            sip: LONG_AGO,
            cheer: LONG_AGO,
            mood_since: LONG_AGO,
            pop: None,
            say: None,
        }
    }

    fn rand(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed % 10_000) as f32 / 10_000.0
    }

    fn tick(&mut self, t: f64, mood: Mood) {
        if mood != Mood::Asleep && t >= self.next_blink {
            self.blink = t;
            self.next_blink = t + 2.2 + 4.0 * self.rand() as f64;
        }
        if mood == Mood::Asleep && t >= self.next_breath {
            self.breath = t;
            self.next_breath = t + 8.0;
        }
        if matches!(mood, Mood::Happy | Mood::Fine | Mood::Done) && t >= self.next_look {
            self.look = t;
            self.next_look = t + 10.0 + 10.0 * self.rand() as f64;
            let a = self.rand() * TAU;
            self.look_dir = vec2(a.cos(), a.sin() * 0.5);
        }
    }

    fn advance(&mut self, dt: f64) {
        // up to a late frame of a 30 fps animation; the slow breathing frames (80 ms) don't count
        if (0.0..0.07).contains(&dt) {
            self.clock += dt;
        }
    }

    fn pose(&self, t: f64, mood: Mood, fill: f32) -> Pose {
        let k = |start: f64, secs: f64| {
            let x = (t - start) / secs;
            if (0.0..1.0).contains(&x) { x as f32 } else { 0.0 }
        };
        let blink = k(self.blink, BLINK);
        Pose {
            mood,
            fill,
            time: (t % 1000.0) as f32,
            drift: (self.clock % 1000.0) as f32,
            blink: if blink > 0.0 { 1.0 - (2.0 * blink - 1.0).abs() } else { 0.0 },
            hop: k(self.hop, HOP),
            wiggle: k(self.wiggle, WIGGLE),
            sip: k(self.sip, SIP),
            breath: k(self.breath, BREATH),
            cheer: k(self.cheer, CHEER),
            look: self.look_dir * (k(self.look, LOOK) * PI).sin(),
        }
    }

    /// Smooth frames while something moves; otherwise sleep until the next idle event.
    fn schedule(&self, ctx: &egui::Context, t: f64, welcome_until: f64) {
        let busy = |start: f64, secs: f64| t >= start && t < start + secs;
        let pop = self.pop.as_ref().is_some_and(|(_, s)| busy(*s, POP));
        let said = self.say.as_ref().is_some_and(|(_, s, _)| busy(*s, BUBBLE));
        if busy(self.blink, BLINK)
            || busy(self.hop, HOP)
            || busy(self.wiggle, WIGGLE)
            || busy(self.sip, SIP)
            || busy(self.cheer, CHEER)
            || busy(self.mood_since, BUBBLE)
            || pop
            || said
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if busy(self.look, LOOK) {
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if busy(self.breath, BREATH) {
            ctx.request_repaint_after(Duration::from_millis(80));
        } else {
            let say_end = self.say.as_ref().map_or(LONG_AGO, |(_, s, secs)| s + secs);
            let next = [self.next_blink, self.next_look, self.next_breath, self.hop, say_end, welcome_until, t + 10.0]
                .into_iter()
                .filter(|&x| x > t)
                .fold(f64::MAX, f64::min);
            ctx.request_repaint_after(Duration::from_secs_f64(next - t));
        }
    }
}

// ---------------------------------------------------------------- small drawings

fn ease_out(k: f32) -> f32 {
    1.0 - (1.0 - k).powi(3)
}

fn ease_in(k: f32) -> f32 {
    k * k * k
}

/// Droplets flying off as the buddy pops away.
fn burst(painter: &Painter, center: Pos2, k: f32, zoom: f32) {
    for i in 0..7 {
        let a = i as f32 / 7.0 * TAU - PI / 2.0;
        let at = center + vec2(a.cos(), a.sin()) * (10.0 + 36.0 * k) * zoom;
        painter.circle_filled(at, 3.2 * zoom * (1.0 - k), Color32::from_rgba_unmultiplied(0x7F, 0xD4, 0xF8, ((1.0 - k) * 230.0) as u8));
    }
}

fn ease_out_back(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0) - 1.0;
    1.0 + k * k * (2.7 * k + 1.7)
}

fn card(painter: &Painter, rect: Rect, dark: bool) {
    let (fill, border, _) = theme::bubble_colors(dark);
    let shadow = egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: Color32::from_black_alpha(if dark { 120 } else { 55 }) };
    painter.add(shadow.as_shape(rect, CornerRadius::same(12)));
    painter.rect_filled(rect, CornerRadius::same(12), fill);
    if let Some(stroke) = border {
        painter.rect_stroke(rect, CornerRadius::same(12), Stroke::new(1.0, stroke), StrokeKind::Inside);
    }
}

/// A speech bubble pointing at the buddy's head (`top`), as low as it fits above it.
fn speech_bubble(painter: &Painter, area: Rect, top: f32, text: &str, k: f32, zoom: f32, dark: bool) {
    let (fill, border, ink) = theme::bubble_colors(dark);
    let galley = painter.layout(text.to_owned(), FontId::new(14.0 * zoom, theme::heavy()), ink, area.width() - 40.0 * zoom);
    let size = galley.size() + vec2(20.0, 12.0) * zoom;
    let scale = ease_out_back(k);
    let y = (top - 12.0 * zoom - size.y / 2.0).max(area.top() + 6.0 * zoom + size.y / 2.0);
    let rect = Rect::from_center_size(pos2(area.center().x, y), size * scale.max(0.05));
    card(painter, rect, dark);
    let x = rect.center().x;
    let y_bot = rect.bottom() - 1.0;
    let (l, r, tip) = (pos2(x - 7.0 * zoom, y_bot), pos2(x + 7.0 * zoom, y_bot), pos2(x + zoom, rect.bottom() + 8.0 * zoom * scale));
    painter.add(egui::Shape::convex_polygon(vec![l, r, tip], fill, Stroke::NONE));
    if let Some(stroke) = border {
        painter.line_segment([l, tip], Stroke::new(1.0, stroke));
        painter.line_segment([tip, r], Stroke::new(1.0, stroke));
    }
    if scale > 0.75 {
        painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
    }
}

/// The day a buddy is picked for: the one the schedule's latest window opened on.
fn buddy_day(schedule: &Schedule, now: NaiveDateTime) -> NaiveDate {
    schedule.last_start(now).unwrap_or(now).date()
}

/// What to do when a pause ends at `now`.
#[derive(Debug, PartialEq)]
enum Wake {
    /// Nothing to change: outside the schedule, or the buddy is already in sight.
    Leave,
    /// Asked to stay in sight: back now, quietly.
    Show,
    /// Hidden with a glass already behind: back now, asking for it.
    Remind,
    /// Hidden and on pace: back when the next glass is due. `None` would mean no window ahead,
    /// which cannot happen while one is open.
    WaitUntil(Option<NaiveDateTime>),
}

/// A pause hides the buddy until it ends, which is not when the next glass is due: ask the pace,
/// as `drink` does, unless a glass is already behind, when the reminder is due on the spot.
/// Outside the schedule the buddy keeps waiting for its next window.
fn wake_after_pause(saved: &Saved, hidden: bool, mood: Mood, now: NaiveDateTime) -> Wake {
    if mood == Mood::Asleep {
        Wake::Leave
    } else if saved.stay {
        Wake::Show
    } else if !hidden {
        // Cannot happen today: a pause always hides the buddy. It keeps this right if showing
        // the buddy ever stops ending a pause.
        Wake::Leave
    } else if matches!(mood, Mood::Thirsty | Mood::Parched) {
        Wake::Remind
    } else {
        let daily = hydration::daily_goal_ml(&saved.profile);
        Wake::WaitUntil(hydration::comeback(now, &saved.drinks, &saved.schedule, daily, saved.glass_ml))
    }
}

fn theme_preference(dark: Option<bool>) -> egui::ThemePreference {
    dark.map_or(egui::ThemePreference::System, |dark| egui::Theme::from_dark_mode(dark).into())
}

/// What to remember after the light/dark switch: the other look, unless it is the system's, so
/// that switching back follows the system again.
fn switched_look(current: egui::Theme, system: egui::Theme) -> Option<bool> {
    let next = if current == egui::Theme::Dark { egui::Theme::Light } else { egui::Theme::Dark };
    (next != system).then_some(next == egui::Theme::Dark)
}

/// The light/dark switch: a sun to go light, a moon to go dark.
fn theme_switch(ui: &mut egui::Ui) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    let tip = if dark { tr("Cambiar a modo claro") } else { tr("Cambiar a modo oscuro") };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    let look = *ui.style().interact(&resp);
    let painter = ui.painter();
    painter.rect(rect, look.corner_radius, look.weak_bg_fill, look.bg_stroke, egui::StrokeKind::Inside);
    let (c, ink) = (rect.center(), look.fg_stroke.color);
    if dark {
        painter.circle_filled(c, 4.2, ink);
        for i in 0..8 {
            let d = Vec2::angled(i as f32 * TAU / 8.0);
            painter.line_segment([c + d * 6.6, c + d * 9.2], Stroke::new(1.6, ink));
        }
    } else {
        // a crescent: a disc with a bite out of it, in the button's own colour
        painter.circle_filled(c, 7.0, ink);
        painter.circle_filled(c + vec2(3.6, -2.8), 6.0, look.weak_bg_fill);
    }
    resp.on_hover_text(tip)
}

/// How much you've drunk, just above the buddy's head (`top`), however tall it is.
fn progress_pill(painter: &Painter, area: Rect, top: f32, st: &Status, zoom: f32, dark: bool, units: Units) {
    let (_, _, ink) = theme::bubble_colors(dark);
    let (track, bar_fill) = theme::pill_bar(dark);
    let center = pos2(area.center().x, (top - 26.0 * zoom).max(area.top() + 24.0 * zoom));
    let rect = Rect::from_center_size(center, vec2(150.0, 44.0) * zoom);
    card(painter, rect, dark);
    let text = units.ratio(st.drunk, st.goal);
    painter.text(rect.center() - vec2(0.0, 7.0) * zoom, Align2::CENTER_CENTER, text, FontId::new(14.0 * zoom, theme::heavy()), ink);
    let bar = Rect::from_center_size(rect.center() + vec2(0.0, 11.0) * zoom, vec2(118.0, 6.0) * zoom);
    painter.rect_filled(bar, CornerRadius::same(3), track);
    let frac = (st.drunk as f32 / st.goal as f32).clamp(0.0, 1.0);
    if frac > 0.0 {
        painter.rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * frac, bar.height())), CornerRadius::same(3), bar_fill);
    }
}

fn pop_label(painter: &Painter, center: Pos2, text: &str, alpha: f32, zoom: f32, dark: bool) {
    let (fill, ink) = theme::pop_colors(dark);
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::new(13.0 * zoom, theme::heavy()), ink.gamma_multiply(alpha));
    let rect = Rect::from_center_size(center, galley.size() + vec2(14.0, 6.0) * zoom);
    painter.rect_filled(rect, CornerRadius::same(10), fill.gamma_multiply(alpha));
    painter.galley(rect.center() - galley.size() / 2.0, galley, ink);
}

// ---------------------------------------------------------------- settings widgets

/// Short and long weekday names, Monday first.
fn day_names() -> [(&'static str, &'static str); 7] {
    [
        (tr("Lun"), tr("Lunes")),
        (tr("Mar"), tr("Martes")),
        (tr("Mié"), tr("Miércoles")),
        (tr("Jue"), tr("Jueves")),
        (tr("Vie"), tr("Viernes")),
        (tr("Sáb"), tr("Sábado")),
        (tr("Dom"), tr("Domingo")),
    ]
}

/// Height of every control in the settings, and the width of their labels.
const ROW_H: f32 = 30.0;
const LABEL_W: f32 = 96.0;
/// Responsive columns in the settings window: gap between columns, narrowest column and max content width.
const COL_GAP: f32 = 28.0;
const MIN_COL: f32 = 400.0;
const MAX_SETTINGS_W: f32 = 1520.0;

/// How many columns fit in `width` (1, 2 or 3).
fn settings_columns(width: f32) -> usize {
    (((width + COL_GAP).max(0.0) / (MIN_COL + COL_GAP)).floor() as usize).clamp(1, 3)
}

/// A settings row: the label in a fixed column, then `add` fills the rest of the width.
fn row<R>(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui, f32, Id) -> R) -> R {
    ui.horizontal(|ui| {
        let label = ui
            .allocate_ui_with_layout(vec2(LABEL_W, ROW_H), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_size(vec2(LABEL_W, ROW_H));
                ui.label(label)
            })
            .inner;
        let width = ui.available_width();
        add(ui, width, label.id)
    })
    .inner
}

/// Choices of equal width that fill `width`, unselected ones still framed so they look clickable.
fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, width: f32, value: &mut T, options: &[(T, &str)]) {
    let gap = 6.0;
    let w = (width - gap * (options.len() - 1) as f32) / options.len() as f32;
    ui.spacing_mut().item_spacing.x = gap;
    ui.spacing_mut().button_padding.x = 2.0; // the cell is the button: no padding can push it wider
    for &(option, text) in options {
        if ui.add_sized([w, ROW_H], egui::Button::selectable(*value == option, text).frame_when_inactive(true)).clicked() {
            *value = option;
        }
    }
}

/// One toggle per weekday, all the same width.
fn days(ui: &mut egui::Ui, width: f32, days: &mut [bool; 7]) {
    let gap = 6.0;
    let w = (width - gap * 6.0) / 7.0;
    ui.spacing_mut().item_spacing.x = gap;
    ui.spacing_mut().button_padding.x = 2.0;
    for (on, (short, long)) in days.iter_mut().zip(day_names()) {
        if ui.add_sized([w, ROW_H], egui::Button::selectable(*on, short).frame_when_inactive(true)).on_hover_text(long).clicked() {
            *on = !*on;
        }
    }
}

/// A slider across the row, with its value on the right.
fn slider(ui: &mut egui::Ui, width: f32, label: Id, value: &mut f32, range: RangeInclusive<f32>, step: f64, text: impl Fn(f32) -> String) {
    let value_w = 56.0;
    let gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().slider_width = width - value_w - gap;
    ui.add(egui::Slider::new(value, range).step_by(step).show_value(false)).labelled_by(label);
    ui.add_sized([value_w, ROW_H], egui::Label::new(text(*value)));
}

/// Links to the studies behind the daily amount for this profile.
fn sources(ui: &mut egui::Ui, profile: &Profile) {
    let list = hydration::sources(profile);
    if list.is_empty() {
        return;
    }
    let weak = ui.visuals().weak_text_color();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.label(RichText::new(tr("Fuentes: ")).small().color(weak));
        for (i, (name, url, about)) in list.iter().enumerate() {
            ui.hyperlink_to(RichText::new(*name).small(), *url).on_hover_text(*about);
            if i + 1 < list.len() {
                ui.label(RichText::new(", ").small().color(weak));
            }
        }
    });
}

fn section(ui: &mut egui::Ui, title: &str, hint: Option<&str>, divider: bool) {
    if divider {
        ui.add_space(14.0);
        ui.separator();
        ui.add_space(4.0);
    }
    ui.heading(title);
    if let Some(hint) = hint {
        ui.label(RichText::new(hint).color(ui.visuals().weak_text_color()));
    }
    ui.add_space(2.0);
}

fn callout(ui: &mut egui::Ui, title: &str, detail: &str) {
    let tint = ui.visuals().selection.bg_fill.gamma_multiply(0.14);
    egui::Frame::new().fill(tint).corner_radius(12).inner_margin(egui::Margin::symmetric(14, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).font(FontId::new(17.0, theme::heavy())));
        if !detail.is_empty() {
            ui.label(RichText::new(detail).color(ui.visuals().weak_text_color()));
        }
    });
}

fn buddy_tile(ui: &mut egui::Ui, look: Look, selected: bool, now: &Pose, width: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 98.0), Sense::click());
    let v = ui.visuals();
    let accent = v.selection.bg_fill;
    let fill = if selected {
        accent.gamma_multiply(0.18)
    } else if resp.hovered() {
        v.widgets.hovered.weak_bg_fill
    } else {
        v.widgets.inactive.weak_bg_fill
    };
    let stroke = if selected { Stroke::new(2.0, accent) } else { v.widgets.inactive.bg_stroke };
    ui.painter().rect(rect, CornerRadius::same(14), fill, stroke, StrokeKind::Inside);
    let pose = Pose { time: now.time, drift: now.drift, ..Pose::still(Mood::Happy, 0.6) };
    let art = Rect::from_center_size(pos2(rect.center().x, rect.top() + 40.0), Vec2::splat(60.0));
    buddy::paint(ui.painter(), art, look, &pose, &Water::default(), &Fish::default());
    let name = look.name().to_owned();
    // one line: a long name gets a smaller font instead of breaking in two
    let room = rect.width() - 8.0;
    let mut label = ui.painter().layout_no_wrap(name.clone(), FontId::proportional(13.5), v.text_color());
    if label.size().x > room {
        let size = (13.5 * room / label.size().x).max(9.0);
        label = ui.painter().layout_no_wrap(name.clone(), FontId::proportional(size), v.text_color());
    }
    ui.painter().galley(pos2(rect.center().x - label.size().x / 2.0, rect.bottom() - 15.0 - label.size().y / 2.0), label, v.text_color());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, &name));
    resp
}

/// An optional number: its value and a button to clear it, or a button to give one. `suffix`
/// gives the word after a value (it may depend on the number).
#[allow(clippy::too_many_arguments)]
fn optional<T: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    width: f32,
    label: Id,
    value: &mut Option<T>,
    default: T,
    range: RangeInclusive<T>,
    speed: f64,
    suffix: impl Fn(f64) -> String,
    add: &str,
) {
    let gap = ui.spacing().item_spacing.x;
    match value {
        Some(v) => {
            let unit = suffix(v.to_f64());
            let drag = egui::DragValue::new(v).range(range).suffix(unit).speed(speed).fixed_decimals(0);
            ui.add_sized([width - ROW_H - gap, ROW_H], drag).labelled_by(label);
            if ui.add_sized([ROW_H, ROW_H], egui::Button::new("×")).on_hover_text(tr("Quitar")).clicked() {
                *value = None;
            }
        }
        None => {
            let weak = ui.visuals().weak_text_color();
            if ui.add_sized([width, ROW_H], egui::Button::new(RichText::new(add).color(weak))).clicked() {
                *value = Some(default);
            }
        }
    }
}

/// A time of day in 15-minute steps, `width` wide.
fn time_edit(ui: &mut egui::Ui, width: f32, minutes: &mut u32, label: &str) {
    ui.scope(|ui| {
        let gap = 4.0;
        ui.spacing_mut().item_spacing.x = gap;
        if ui.add_sized([ROW_H, ROW_H], egui::Button::new("−")).on_hover_text(tr("15 min antes")).clicked() {
            *minutes = (*minutes + 1440 - 15) % 1440;
        }
        let drag =
            egui::DragValue::new(minutes).range(0..=1439).custom_formatter(|v, _| format!("{:02}:{:02}", v as u32 / 60, v as u32 % 60)).custom_parser(|s| {
                let (h, m) = s.trim().split_once(':').unwrap_or((s.trim(), "0"));
                let (h, m) = (h.trim().parse::<u32>().ok()?, m.trim().parse::<u32>().ok()?);
                (h < 24 && m < 60).then_some((h * 60 + m) as f64)
            });
        ui.add_sized([width - 2.0 * (ROW_H + gap), ROW_H], drag).on_hover_text(label);
        if ui.add_sized([ROW_H, ROW_H], egui::Button::new("+")).on_hover_text(tr("15 min después")).clicked() {
            *minutes = (*minutes + 15) % 1440;
        }
    });
}

// ---------------------------------------------------------------- words

fn quick_amounts(units: Units, current_ml: u32) -> Vec<(u32, String)> {
    match units {
        Units::Metric => [100, 200, 330, 500, 750, 1000]
            .into_iter()
            .filter(|&ml| ml != current_ml)
            .map(|ml| (ml, if ml >= 1000 { units.total(ml) } else { units.small(ml) }))
            .collect(),
        Units::Imperial => {
            let cur = units.fl_oz(current_ml);
            [4, 8, 12, 16, 24, 32].into_iter().filter(|&oz| oz != cur).map(|oz| (i18n::fl_oz_to_ml(oz), format!("{oz} fl oz"))).collect()
        }
    }
}

fn hours(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => trf("{m} min", &[("m", &m)]),
        (h, 0) => trf("{h} h", &[("h", &h)]),
        (h, m) => trf("{h} h {m} min", &[("h", &h), ("m", &m)]),
    }
}

/// "a las 11:20", "mañana a las 9:00" or "el lunes a las 9:00".
fn when(next: NaiveDateTime, now: NaiveDateTime) -> String {
    let weekdays = [tr("lunes"), tr("martes"), tr("miércoles"), tr("jueves"), tr("viernes"), tr("sábado"), tr("domingo")];
    let time = next.format("%H:%M");
    match (next.date() - now.date()).num_days() {
        0 => trf("a las {time}", &[("time", &time)]),
        1 => trf("mañana a las {time}", &[("time", &time)]),
        _ => trf("el {day} a las {time}", &[("day", &weekdays[next.weekday().num_days_from_monday() as usize]), ("time", &time)]),
    }
}

fn status_line(st: &Status, schedule: &Schedule, now: NaiveDateTime, units: Units) -> String {
    match st.mood {
        Mood::Asleep => match schedule.next_start(now) {
            Some(next) => trf("Fuera de tu horario. Vuelvo {when}.", &[("when", &when(next, now))]),
            None => tr("Activa algún día en tu horario para empezar.").to_owned(),
        },
        Mood::Done => tr("¡Objetivo cumplido! Lo que bebas ahora es un extra.").to_owned(),
        Mood::Happy => tr("Vas al día. ¡Así da gusto!").to_owned(),
        Mood::Fine => trf("Vas bien. Te quedan {amount} por beber.", &[("amount", &units.total(st.goal.saturating_sub(st.drunk)))]),
        Mood::Thirsty | Mood::Parched => trf("Vas {amount} por detrás de tu ritmo.", &[("amount", &units.small(st.behind))]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_state_is_set_aside_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("sorbi-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        // not even text, as after a disk error
        std::fs::write(&path, [0xFF, 0xFE, b'{']).unwrap();
        assert!(Saved::load_from(&path).is_none());
        assert!(!path.exists(), "nothing left to overwrite");
        assert_eq!(std::fs::read(dir.join("state.json.bad")).unwrap(), [0xFF, 0xFE, b'{']);
        std::fs::write(&path, r#"{ "glass_ml": 330 }"#).unwrap();
        assert_eq!(Saved::load_from(&path).map(|s| s.glass_ml), Some(330), "a good file still loads");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_switch_remembers_only_a_look_unlike_the_system() {
        use egui::Theme::{Dark, Light};
        assert_eq!(switched_look(Dark, Dark), Some(false), "light, against a dark system");
        assert_eq!(switched_look(Light, Dark), None, "back to the system's dark");
        assert_eq!(switched_look(Light, Light), Some(true));
        assert_eq!(switched_look(Dark, Light), None);
    }

    #[test]
    fn settings_adapt_columns_to_width() {
        assert_eq!(settings_columns(0.0), 1);
        assert_eq!(settings_columns(456.0), 1);
        assert_eq!(settings_columns(827.0), 1);
        assert_eq!(settings_columns(828.0), 2);
        assert_eq!(settings_columns(1255.0), 2);
        assert_eq!(settings_columns(1256.0), 3);
        assert_eq!(settings_columns(2400.0), 3);
    }

    #[test]
    fn slow_motion_does_not_jump_over_idle_gaps() {
        let mut anim = Anim::new();
        // smooth frames, five seconds without any, smooth again
        for dt in [0.016, 0.016, 4.968, 0.016, 0.016] {
            anim.advance(dt);
        }
        assert!((anim.clock - 0.064).abs() < 1e-9, "{}", anim.clock);
    }

    /// 2026-12-14 is a Monday: with the default schedule, a 2000 ml day and a 250 ml glass.
    fn at(day: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap().and_hms_opt(h, m, 0).unwrap()
    }

    /// The state of such a day, with these drinks.
    fn a_day_with(drinks: Vec<Drink>) -> Saved {
        Saved { profile: Profile { goal_ml: Some(2000), ..Profile::default() }, drinks, ..Saved::default() }
    }

    #[test]
    fn a_pause_ending_on_pace_waits_for_the_next_glass() {
        let saved = a_day_with(vec![Drink { at: at(14, 10, 0), ml: 250 }]);
        // the pause hid the buddy until 10:20, but nothing is due until 13:00
        assert_eq!(wake_after_pause(&saved, true, Mood::Happy, at(14, 10, 20)), Wake::WaitUntil(Some(at(14, 13, 0))));
        // a little behind is not a glass behind
        assert_eq!(wake_after_pause(&saved, true, Mood::Fine, at(14, 12, 30)), Wake::WaitUntil(Some(at(14, 13, 0))));
        // "Se queda a la vista": back at once, quietly
        assert_eq!(wake_after_pause(&Saved { stay: true, ..saved }, true, Mood::Happy, at(14, 10, 20)), Wake::Show);
    }

    #[test]
    fn a_pause_ending_a_glass_behind_asks_for_it_at_once() {
        let saved = a_day_with(vec![]);
        assert_eq!(wake_after_pause(&saved, true, Mood::Thirsty, at(14, 11, 5)), Wake::Remind);
        // near the end of the window too, where the pace alone would wait for the next day
        assert_eq!(wake_after_pause(&saved, true, Mood::Parched, at(14, 16, 40)), Wake::Remind);
    }

    #[test]
    fn a_pause_ending_with_the_goal_met_waits_for_the_next_window() {
        let drinks = (9..13).map(|h| Drink { at: at(14, h, 30), ml: 250 }).collect();
        assert_eq!(wake_after_pause(&a_day_with(drinks), true, Mood::Done, at(14, 12, 40)), Wake::WaitUntil(Some(at(15, 9, 0))));
    }

    #[test]
    fn a_pause_ending_outside_the_schedule_changes_nothing() {
        let saved = a_day_with(vec![Drink { at: at(14, 10, 0), ml: 250 }]);
        // the block that waits for the next window has it from here
        assert_eq!(wake_after_pause(&saved, true, Mood::Asleep, at(14, 20, 0)), Wake::Leave);
        assert_eq!(wake_after_pause(&Saved { stay: true, ..saved }, true, Mood::Asleep, at(14, 20, 0)), Wake::Leave);
    }

    #[test]
    fn a_buddy_in_sight_stays_as_it_is() {
        // cannot happen today (a pause always hides the buddy); see wake_after_pause
        let saved = a_day_with(vec![]);
        assert_eq!(wake_after_pause(&saved, false, Mood::Happy, at(14, 10, 20)), Wake::Leave);
        assert_eq!(wake_after_pause(&saved, false, Mood::Parched, at(14, 16, 40)), Wake::Leave);
    }
}
