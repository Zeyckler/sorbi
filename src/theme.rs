//! Fonts, colors and widget styling.

use crate::i18n::Lang;
use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Shadow, Stroke, TextStyle, Theme, Visuals};
use eframe::epaint::text::{FontTweak, VariationCoords};
use std::sync::Arc;

/// Text on the white speech bubbles, readable over any wallpaper.
pub const INK: Color32 = Color32::from_rgb(0x15, 0x33, 0x47);
pub const WATER: Color32 = Color32::from_rgb(0x1E, 0x96, 0xD8);

pub fn heavy() -> FontFamily {
    FontFamily::Name("heavy".into())
}

/// Nunito for Latin and Cyrillic, then Noto for Hindi, Bengali, Chinese and Japanese. Chinese and
/// Japanese share characters but not their shapes, so the one in use goes first.
pub fn fonts(ctx: &egui::Context, lang: Lang) {
    let nunito = |weight: f32| {
        let tweak = FontTweak { coords: VariationCoords::new([("wght", weight)]), ..Default::default() };
        Arc::new(FontData::from_static(include_bytes!("../assets/fonts/Nunito.ttf")).tweak(tweak))
    };
    let noto = |bytes: &'static [u8]| Arc::new(FontData::from_static(bytes));
    let mut fonts = FontDefinitions::default();
    for (name, data) in [
        ("nunito", nunito(560.0)),
        ("nunito-heavy", nunito(850.0)),
        ("deva", noto(include_bytes!("../assets/fonts/NotoSansDevanagari-Regular.ttf"))),
        ("deva-heavy", noto(include_bytes!("../assets/fonts/NotoSansDevanagari-Bold.ttf"))),
        ("beng", noto(include_bytes!("../assets/fonts/NotoSansBengali-Regular.ttf"))),
        ("beng-heavy", noto(include_bytes!("../assets/fonts/NotoSansBengali-Bold.ttf"))),
        ("sc", noto(include_bytes!("../assets/fonts/NotoSansSC-Regular.otf"))),
        ("sc-heavy", noto(include_bytes!("../assets/fonts/NotoSansSC-Bold.otf"))),
        ("jp", noto(include_bytes!("../assets/fonts/NotoSansJP-Regular.otf"))),
        ("jp-heavy", noto(include_bytes!("../assets/fonts/NotoSansJP-Bold.otf"))),
    ] {
        fonts.font_data.insert(name.into(), data);
    }
    let cjk = if lang == Lang::Ja { ["jp", "sc"] } else { ["sc", "jp"] };
    let fallbacks = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let family = |suffix: &str| -> Vec<String> {
        ["nunito", "deva", "beng", cjk[0], cjk[1]].iter().map(|f| format!("{f}{suffix}")).chain(fallbacks.iter().cloned()).collect()
    };
    fonts.families.insert(FontFamily::Proportional, family(""));
    fonts.families.insert(heavy(), family("-heavy"));
    ctx.set_fonts(fonts);
}

/// Menus: egui's flat menu look, with room around the words for the hover tint, and a scroll bar
/// (when a long menu needs one) that takes its own room instead of covering the items.
pub fn menu(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = egui::vec2(12.0, 4.0);
    style.spacing.item_spacing.y = 2.0;
    style.spacing.scroll = egui::style::ScrollStyle::solid();
}

/// Light or dark, as the desktop prefers. eframe gets that from the system on Windows and macOS,
/// but not on Linux (the buddy runs on X11), so ask the XDG desktop portal (KDE, GNOME and others,
/// also inside Flatpak) and follow its changes. egui uses it when the system says nothing.
#[cfg(target_os = "linux")]
pub fn follow_desktop(ctx: &egui::Context) {
    use zbus::blocking::{Proxy, connection::Builder};
    use zbus::zvariant::{OwnedValue, Value};
    const SCHEME: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");
    fn apply(ctx: &egui::Context, value: &Value) {
        ctx.options_mut(|o| o.fallback_theme = portal_theme(value));
        ctx.request_repaint();
    }
    // a portal that is slow or stuck must not hold the window back
    let session = Builder::session().and_then(|b| b.method_timeout(std::time::Duration::from_millis(300)).build());
    let Ok(bus) = session else { return };
    let Ok(portal) = Proxy::new(&bus, "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings") else { return };
    // listen before reading, so no change slips through in between
    let changes = portal.receive_signal("SettingChanged");
    // read now, so the very first frame already has the right look (Read is for older portals)
    let now: zbus::Result<OwnedValue> = portal.call("ReadOne", &SCHEME).or_else(|_| portal.call("Read", &SCHEME));
    if let Ok(value) = now {
        apply(ctx, &value);
    }
    let (Ok(changes), ctx) = (changes, ctx.clone()) else { return };
    std::thread::spawn(move || {
        for change in changes {
            if let Ok((group, key, value)) = change.body().deserialize::<(String, String, OwnedValue)>()
                && (group.as_str(), key.as_str()) == SCHEME
            {
                apply(&ctx, &value);
            }
        }
    });
}

/// The look a portal's colour scheme asks for: 1 prefers dark, 2 light, 0 has no preference (most
/// desktops are light then). Older portals wrap the answer in one more variant.
#[cfg(target_os = "linux")]
fn portal_theme(value: &zbus::zvariant::Value) -> Theme {
    use zbus::zvariant::Value;
    match value {
        Value::U32(1) => Theme::Dark,
        Value::Value(inner) => portal_theme(inner),
        _ => Theme::Light,
    }
}

pub fn install(ctx: &egui::Context, lang: Lang) {
    fonts(ctx, lang);

    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |s| {
            s.text_styles = [
                (TextStyle::Small, FontId::proportional(12.5)),
                (TextStyle::Body, FontId::proportional(15.0)),
                (TextStyle::Button, FontId::proportional(15.0)),
                (TextStyle::Heading, FontId::new(19.0, heavy())),
                (TextStyle::Monospace, FontId::monospace(13.0)),
            ]
            .into();
            s.spacing.item_spacing = egui::vec2(8.0, 8.0);
            s.spacing.button_padding = egui::vec2(10.0, 5.0);
            s.spacing.interact_size.y = 26.0;
            s.visuals = visuals(theme == Theme::Dark);
        });
    }
}

fn visuals(dark: bool) -> Visuals {
    let c = |x: u32| Color32::from_rgb((x >> 16) as u8, (x >> 8) as u8, x as u8);
    let mut v = if dark { Visuals::dark() } else { Visuals::light() };
    // (page, raised surface, sunken surface, text, hairline, accent, text on accent)
    let (page, raised, sunken, ink, line, accent, on_accent) = if dark {
        (c(0x0F1D24), c(0x173039), c(0x0A161B), c(0xE2F2F6), c(0x2A4752), c(0x45BDF0), c(0x05202E))
    } else {
        (c(0xF1F8FA), c(0xFFFFFF), c(0xE2EEF2), c(0x14323E), c(0xCFE2E8), c(0x0A7BB5), Color32::WHITE)
    };
    v.panel_fill = page;
    v.window_fill = raised;
    v.faint_bg_color = raised;
    v.extreme_bg_color = sunken;
    v.hyperlink_color = accent;
    v.selection.bg_fill = accent;
    v.selection.stroke = Stroke::new(1.0, on_accent);
    v.slider_trailing_fill = true;
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);
    v.popup_shadow = Shadow { offset: [0, 4], blur: 14, spread: 0, color: Color32::from_black_alpha(70) };
    let widgets = &mut v.widgets;
    for (w, stroke) in [
        (&mut widgets.noninteractive, line),
        (&mut widgets.inactive, line),
        (&mut widgets.hovered, accent),
        (&mut widgets.active, accent),
        (&mut widgets.open, accent),
    ] {
        w.corner_radius = CornerRadius::same(9);
        w.weak_bg_fill = raised;
        w.bg_fill = sunken;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.fg_stroke.color = ink;
    }
    widgets.noninteractive.bg_fill = page;
    // a clear tint under the pointer, so menus and buttons show what you are about to pick
    widgets.hovered.weak_bg_fill = raised.lerp_to_gamma(accent, if dark { 0.24 } else { 0.16 });
    widgets.hovered.bg_fill = sunken.lerp_to_gamma(accent, 0.14);
    widgets.active.weak_bg_fill = raised.lerp_to_gamma(accent, 0.28);
    widgets.active.bg_fill = sunken.lerp_to_gamma(accent, 0.24);
    widgets.open.weak_bg_fill = raised.lerp_to_gamma(accent, 0.12);
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n;

    #[cfg(target_os = "linux")]
    #[test]
    fn the_desktop_colour_scheme_picks_the_look() {
        use zbus::zvariant::Value;
        assert_eq!(portal_theme(&Value::U32(1)), Theme::Dark);
        assert_eq!(portal_theme(&Value::Value(Box::new(Value::U32(1)))), Theme::Dark);
        assert_eq!(portal_theme(&Value::U32(2)), Theme::Light);
        assert_eq!(portal_theme(&Value::U32(0)), Theme::Light);
    }

    #[test]
    fn every_text_has_its_glyphs() {
        let en: std::collections::BTreeMap<String, String> = serde_json::from_str(include_str!("../locales/en.json")).unwrap();
        for lang in Lang::ALL {
            let ctx = egui::Context::default();
            fonts(&ctx, lang);
            // the font atlas upload is never handed to a painter here: drop it on purpose
            ctx.run_ui(Default::default(), |_| {}).textures_delta.clear();
            for family in [FontFamily::Proportional, heavy()] {
                let font = FontId::new(15.0, family);
                // the catalogue texts are 'static in the app; leaking here keeps the test simple
                let texts = en.keys().map(|es| i18n::text_in(lang, Box::leak(es.clone().into_boxed_str())));
                // the language menu shows every language's name in its own script
                for text in texts.chain(Lang::ALL.map(Lang::name)) {
                    let missing: String = text.chars().filter(|c| !c.is_whitespace() && !ctx.fonts_mut(|f| f.has_glyph(&font, *c))).collect();
                    assert!(missing.is_empty(), "{}: no glyph for {missing:?} in {text:?}", lang.code());
                }
            }
        }
    }
}
