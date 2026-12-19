# AGENTS.md

Notes for AI coding agents (and people) working on Sorbi: a small always-on-top
desktop buddy that reminds you to drink water. Rust, eframe/egui (`glow` on Linux/macOS, `wgpu` DX12 + DirectComposition on Windows).
The interface supports 11 languages (Spanish is the key); code, comments and commit messages are in English.

## Commands

- Build: `cargo build --release` (Rust 1.95 or newer)
- Test: `cargo test`. The tests cover the pure logic: daily goal, schedule and pace
  (`hydration.rs`), water physics (`water.rs`) and the goldfish (`fish.rs`).
- Lint: `cargo clippy --all-targets -- -D warnings`, must stay clean.
- Format: `cargo fmt` (see `rustfmt.toml`: 160 columns).
- Try it without touching your real data (Linux): `XDG_DATA_HOME=/tmp/wc cargo run --release`.
  Launching it a second time opens the settings of the copy that is running.
- Other platforms: `cargo check --target x86_64-pc-windows-msvc` and
  `cargo check --target aarch64-apple-darwin` (needs the rustup targets; the macOS check also
  needs a C compiler for that target, or a stub `CC_aarch64_apple_darwin`).

## Layout

- `src/main.rs`: entry point, single-instance lock (a second launch asks the running copy to
  show up), native window options.
- `src/app.rs`: the buddy window (showing, hiding, the animation clock, when to repaint),
  reminders and notifications, the tray icon, the settings window, saving `state.json`.
- `src/buddy.rs`: procedural vector art for the six buddies and their moods.
- `src/water.rs`: the water surface: standing-wave modes with the dispersion of real water,
  splashes, droplets and sloshing.
- `src/fish.rs`: where the goldfish swims and how its body moves.
- `src/pack.rs`: buddy packs made by users (a folder with `buddy.json` and PNG pictures):
  reading and checking them, loading their pictures, installing them. The format is documented
  in `docs/buddy-packs.md`, with an example in `docs/example-pack/`.
- `src/hydration.rs`: pure logic: daily goal and its sources, schedule windows, pace, moods,
  when the buddy comes back. No UI.
- `src/i18n.rs`: the interface's languages: `tr`/`trf`, the system language, decimal commas.
  Translations in `locales/` (Spanish is the key).
- `src/theme.rs`: fonts (Nunito, plus Noto for Devanagari, Bengali, Chinese and Japanese) and the
  light and dark looks.
- `assets/`: font and its licence, icon (SVG and PNG), `.desktop` file.
- `docs/`: the buddy pack guide and its example, and pictures for the README.
- `packaging/`, `snap/` and `.github/workflows/release.yml`: installers, built when a `v*` tag is
  pushed. `packaging/version.sh` refuses a tag that does not match `Cargo.toml` or has no
  `<release>` in `packaging/linux/flatpak/sorbi.metainfo.xml` (the release notes software centres
  show). Windows gets one Inno
  Setup installer for x64 and ARM64 (`packaging/windows/installer.iss`; never change its `AppId`,
  Windows uses it to recognise updates), macOS a universal `.app` in a `.dmg`
  (`packaging/macos/`), Linux a Flatpak (`packaging/linux/flatpak/`, built from the same program
  in the Freedesktop runtime), a `.deb` and an `.rpm` (metadata in `Cargo.toml`) and a
  `.tar.gz` with `install.sh` (`packaging/linux/`), and a Snap for amd64 and arm64
  (`snap/snapcraft.yaml`, built from source; published to the Snap Store when the
  `SNAPCRAFT_STORE_CREDENTIALS` secret is set). Flathub builds from source with
  `packaging/linux/flathub/` (regenerate `cargo-sources.json` when `Cargo.lock` changes).
  `packaging/STORES.md` explains how to publish to both stores. The Linux app id is
  `io.github.zeyckler.Sorbi` everywhere: never change it, stores and installed copies go by it. Sorbi was called Water Companion:
  `app::move_old_data` moves the old data folder over, keep it.

## House rules

- **Idle costs nothing.** Never request repaints unconditionally. Animations are start times
  (`Anim`) and `schedule()` asks for the next frame only while something moves. Anything new
  that moves must also say when it is still and when it next wakes (see `Water::moving`,
  `Fish::moving` and `Fish::wake_at`). Slow endless motion (the sea's roll, swaying weeds) uses
  `Pose::drift`, a clock that runs only while the water is stirred, the goldfish swims or the stars
  of a goal met twinkle, and slows down with them: an idle buddy stays still instead of twitching
  at each blink. Event wiggles (a wagging tail) use `Pose::time`. After a change, check that the process sleeps when the
  buddy is idle or hidden.
- **`logic` and `ui`.** eframe keeps calling `logic` while the window is hidden, so reminders
  and state changes live there; `ui` paints and handles input.
- **Art.** Everything is drawn in a 100×100 box: x from -50 to 50, y from -100 (top) to 0 (the
  floor). `Pen` maps it to the screen. egui only fills convex polygons (`Pen` turns them
  clockwise for you); anything else, like water or sand, is a strip mesh (`strips`,
  `wavy_water`). Use enough segments for curves to look round at 2× scale.
- **Words.** UI text is written in Spanish, short, sentence case, speaking to the user (tú), and
  always goes through `i18n::tr("…")` (or `trf("… {name} …", &[("name", &value)])` with named
  placeholders): the Spanish text is the key into `locales/<code>.json`. When you add or change a
  text, add it to every locale (`cargo test` lists what is missing or no longer used, and checks
  the placeholders). After changing `zh.json` or `ja.json`, run `packaging/fonts/subset-cjk.py`
  so the bundled Chinese and Japanese fonts have every character (a test checks that too).
  Right-to-left languages (Arabic, Urdu) need bidirectional text layout, which egui lacks.
- **Saved state.** One JSON file, written atomically (temporary file, then rename); a file that
  cannot be read is moved aside as `.json.bad`. New fields need `#[serde(default)]` so older
  files keep loading.
- **Platforms.** On Linux the app runs on X11/XWayland, the only way to stay on top and keep
  its position; EWMH hints keep it out of the taskbar and Alt+Tab, and are sent again after
  showing because eframe shows the window late. The tray uses `tray-icon` with its `ksni`
  backend (StatusNotifierItem over D-Bus, no GTK). On macOS it is an accessory app (no Dock
  icon). Light or dark follows the system: eframe asks it on Windows and macOS, and on Linux
  `theme::follow_desktop` asks the XDG desktop portal (winit cannot on X11). Most platform crates are already built by eframe: keep new dependencies rare. On Windows the app uses `wgpu` (DirectX 12 + DirectComposition `DxgiFromVisual`) so per-pixel alpha transparency works on hardware GPU drivers (AMD/NVIDIA/Intel); when committing from Windows (`core.filemode=true`), always run explicit `git add <file>` (never `git add -A`) so the `100755` bit on scripts under `packaging/` stays intact.
- **Packs are untrusted.** They come from anywhere: keep the checks in `pack.rs` (plain PNG
  names inside the pack folder, size and count limits, no symlinks) and never run anything a pack
  brings. If the format changes, keep old packs loading and update the guide.
- **Health numbers.** The goal formula, its explanation and its sources live together in
  `hydration.rs` (`daily_goal_ml`, `explain`, `sources`). Change them together, and the README
  too.
