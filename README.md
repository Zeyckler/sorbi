# Sorbi

A little desktop buddy that reminds you to drink water. It lives in a corner of your screen, above your windows, gets thirsty when you fall behind, and hides between glasses so it only shows up when it's time to drink.

*Una pequeña mascota de escritorio que te recuerda beber agua. Vive en una esquina de la pantalla, por encima de tus ventanas, se pone sedienta cuando no bebes a tu ritmo y se esconde entre vaso y vaso, así que solo aparece cuando toca beber.*

**Where the name comes from:** *sorbito* is Spanish for a little sip, and that's what Sorbi asks of you: small sips, often.

[Leer en español](README.es.md)

![The six buddies](docs/buddies.png)

## What it does

- **Click the buddy** every time you drink a glass. It hides with a little animation and comes back when the next glass is due, going by your schedule and what you've drunk so far. If you'd rather keep it in sight, set "Al beber" to "Se queda a la vista" in the settings: it then stays and reminds you with its face, a speech bubble and, if you want, notifications.
- **Drag it** wherever you like. It remembers the spot, and its water sloshes as it moves.
- **Right-click** to drink (your usual glass or another amount), undo, pause (`15 min`, `30 min`, `1 h`, or until tomorrow), open the settings or quit.
- **Hover** to see how much you've drunk and how much is left.
- **Tray icon**: click it to bring the buddy back. Its menu logs a glass, pauses reminders (`1 h` or until tomorrow), opens the settings or quits, and hovering it shows your progress and when the buddy will be back.
- **Launch it again** (from your app menu, say) to bring the buddy and its settings back even while it's hiding. Handy on desktops without a tray.

In the settings (which adapt from 1 to 3 columns as you widen the window), you can also change the buddy's size (`50 %` to `200 %`) and opacity (`40 %` to `100 %`), lock its position, reset what you've drunk today, get a different buddy every day, set a custom daily goal or glass size, view your **Last 7 days** bar chart and streak, enable an optional gentle water-droplet sound and autostart at login, switch between light and OLED-friendly dark mode with the sun and moon button (it follows your system until you do), pick metric (`L, ml, kg`) or imperial (`fl oz, lb`) units (auto-detected from your system region), and choose the language. Sorbi speaks Spanish, English, Chinese, Hindi, French, Bengali, Portuguese, Russian, Indonesian, German and Japanese, and follows your system's language by default (English when it doesn't speak it). Arabic and Urdu will come once the interface toolkit can lay out right-to-left text. Translations are welcome: they live in `locales/`.

**Make your own buddy**: a buddy pack is a folder with PNG pictures (one per mood) and a small `buddy.json`, and it can even bring simulated water. Drag its folder onto the settings window to add it. [docs/buddy-packs.md](docs/buddy-packs.md) explains how to make one, starting from the example in [docs/example-pack](docs/example-pack/vaso).

Each buddy shows your progress in its own way:

- **Sorbi** (the drop the app is named after), **Michi** (cat) and **Guagua** (dog) fill up with water. Guagua wags its tail once you meet your goal.
- **Planti** (plant) grows from a seedling, leaf by leaf, until it flowers.
- **Burbuja** (fishbowl) fills up while a goldfish swims around: it rests now and then, comes up to gulp air when you fall behind and darts for every glass you drink.
- **Varadita** (whale; *varada* is Spanish for stranded) starts out stranded on the sand. The sea comes in as you drink, over a seabed of shells and seagrass, until it floats.

![Planti and Varadita from 0 to 100 %](docs/progress.png)

The water is simulated: each glass falls in, makes a dent, throws droplets that fall back and sends ripples across, and the water sloshes when the buddy hops or you drag it. Everything is drawn as vectors, so it stays sharp at any size.

![The settings window](docs/settings.png)

## How much water

With no details, the goal is to drink 1.8 L a day: 1.6 L if you say you are a woman and 2 L if you say you are a man. These come from the European Food Safety Authority's reference values for water (2 L a day for women, 2.5 L for men, counting what comes with food), minus the roughly 20 % of our water that food provides.

With your weight (and, if you like, your age):

- weight × ml per kg by age: 40 up to 30 years, 35 from 31 to 55 (or with no age), 30 from 56 to 75 and 25 from 76;
- ×0.9 for women and ×0.95 if you don't say;
- minus the 20 % that comes with food;
- always between 1.2 L and 4.5 L.

The per-kilo numbers are a rule of thumb widely used in dietetics: we found no study behind these exact values, and the review below explains how formulas like this came about. Take the result as an estimate for healthy adults, not medical advice.

Sources (the app links to them too):

- EFSA Panel on Dietetic Products, Nutrition and Allergies (2010). *Scientific Opinion on Dietary Reference Values for water*. EFSA Journal 8(3):1459. https://doi.org/10.2903/j.efsa.2010.1459
- Institute of Medicine (2005). *Dietary Reference Intakes for Water, Potassium, Sodium, Chloride, and Sulfate*. The National Academies Press. https://doi.org/10.17226/10925
- Vivanti, A. (2012). *Origins for the estimations of water requirements in adults*. European Journal of Clinical Nutrition 66(12):1282–1289. https://pubmed.ncbi.nlm.nih.gov/23093341/

## Your schedule

Tell it when you want company (your working day, say, 9:00 to 17:00 Monday to Friday) and how many hours you are awake. The schedule gets its share of the day: 8 of 16 waking hours is half the day's water. The pace is spread evenly across the schedule: the buddy comes back once that pace reaches what you've drunk plus one glass (never sooner than 15 minutes, and in time for the last glass before the schedule ends), asks you for water and, if you want, sends a system notification too. Outside the schedule it stays away.

## Install

On Linux, once it's published, from your app store: `sudo snap install sorbi` (Snap Store: Ubuntu's App Center, Discover on Kubuntu) or `flatpak install flathub io.github.zeyckler.Sorbi` (Flathub: Discover, GNOME Software).

Or download the file for your system from the [Releases](../../releases) page:

- **Windows** (10 or 11, on Intel/AMD or ARM PCs): `sorbi-…-windows-setup.exe`. It installs for your user, without administrator rights, picks the right build for your PC and can open Sorbi when you sign in. The installer isn't signed yet, so SmartScreen may warn about an unknown publisher: choose "More info" and then "Run anyway". There are also portable `.zip` files for x64 and ARM64.
- **macOS** (11 or newer, Apple Silicon or Intel): `sorbi-…-macos-universal.dmg`. Open it and drag Sorbi into Applications. It isn't notarized by Apple yet, so macOS refuses to open it the first time: go to System Settings → Privacy & Security and choose "Open Anyway".
- **Linux** (x86-64): the `.flatpak` works on any distribution: open it with Discover or GNOME Software, or run `flatpak install --user sorbi-…-linux-x86_64.flatpak`. In its sandbox Sorbi gets X11 (to stay above your windows), notifications, the tray, audio playback (for the optional reminder sound), and read-only access to your home folder (to add the buddy packs you drag in). If you prefer a classic package: the `.deb` for Ubuntu, Kubuntu, Debian or Mint (`sudo apt install ./sorbi_…_amd64.deb`), the `.rpm` for Fedora or openSUSE (`sudo dnf install ./sorbi-….x86_64.rpm`), or the `.tar.gz` for anything else: unpack it and run `./install.sh`, which installs it for your user in `~/.local`.

## Build

You need Rust 1.95 or newer:

    cargo build --release

The program ends up in `target/release/sorbi` (`sorbi.exe` on Windows). Only one copy runs at a time.

### Install on KDE

    install -Dm755 target/release/sorbi ~/.local/bin/sorbi
    install -Dm644 assets/sorbi.desktop ~/.local/share/applications/sorbi.desktop
    install -Dm644 assets/sorbi.svg ~/.local/share/icons/hicolor/scalable/apps/sorbi.svg

`~/.local/bin` has to be on your `PATH`. To start it when you log in: System Settings → Autostart → Add Application → Sorbi.

## Platforms

- **KDE Plasma** (tested on Plasma 6, Wayland): the app runs through XWayland, which every Wayland desktop ships, because Wayland doesn't let an app keep a window above the others or choose where it goes. On an X11 session it runs directly, and with no X server at all it falls back to Wayland itself, as an ordinary window. The buddy stays out of the taskbar and Alt+Tab; the tray icon uses the desktop's StatusNotifierItem tray.
- **Other Linux desktops**: should work the same way. On GNOME the tray needs the AppIndicator extension.
- **Windows**: runs natively on Windows 10 and 11 (x64 and ARM64) using DirectX 12 with DirectComposition for per-pixel transparent buddy windows on hardware GPUs, real-time water physics while dragging, and native Registry/Startup autostart.
- **macOS**: it builds but hasn't been tried on a Mac. It has no Dock icon: use the buddy and its menu bar icon.

The window around the buddy is a small transparent rectangle: while the buddy is showing, its empty corners don't let clicks through to what's behind.

## Your data

Everything is kept in a single file on your computer, and nothing is sent anywhere:

- Linux: `~/.local/share/sorbi/state.json`
- macOS: `~/Library/Application Support/sorbi/state.json`
- Windows: `%APPDATA%\sorbi\state.json`

Buddy packs you add go in a `buddies` folder next to that file. The Flatpak keeps both in `~/.var/app/io.github.zeyckler.Sorbi/data/sorbi/`. Before it was called Sorbi, the app was Water Companion: its data moves over by itself the first time Sorbi runs.

## Resource use

The buddy only redraws while something moves (a blink every few seconds, a drink, the waves). Otherwise the process sleeps: about 0.3 % CPU and 45 MB of memory in our tests, and nothing while it hides. The goldfish swims in short outings at 30 frames a second and rests in between, so the fishbowl uses a little more (under 2 % in a software-rendered test session).

## Contributing

Issues and pull requests are welcome. Before sending changes, run `cargo fmt`, `cargo clippy --all-targets` and `cargo test`. [AGENTS.md](AGENTS.md) explains how the code is organised and the rules it follows.

### Releasing

1. Set the new version in `Cargo.toml`, add a `<release>` entry in `packaging/linux/flatpak/sorbi.metainfo.xml`, run `cargo build` so `Cargo.lock` follows, and commit.
2. Tag that commit and push the tag: `git tag v0.2.0 && git push origin v0.2.0`.
3. The Release workflow builds the Windows installer (x64 and ARM64) and portable `.zip` files, the macOS `.dmg` (Apple Silicon and Intel) and the Linux `.flatpak`, `.snap` (amd64 and arm64), `.deb`, `.rpm` and `.tar.gz`, and publishes them in a GitHub release with their checksums. It refuses a tag that doesn't match `Cargo.toml` or lacks release notes in `sorbi.metainfo.xml`.

Signing the Windows installer and notarizing the macOS app need a certificate and an Apple Developer account; once you have them, add them as repository secrets and a signing step to the workflow.

## Licence

Sorbi is available under either the [MIT licence](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option. The bundled Nunito and Noto Sans fonts are distributed under the SIL Open Font License (`assets/fonts/OFL.txt` and `assets/fonts/Noto-OFL.txt`).
