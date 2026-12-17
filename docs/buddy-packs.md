# Buddy packs

A buddy pack adds a companion of your own to Sorbi: a folder with a `buddy.json` file and some PNG pictures. Nothing in a pack runs as code. It is only pictures and a few numbers, so packs are safe to share.

![The example pack at 0, 25, 50, 75 and 100 %, thirsty, parched, asleep and with waves](buddy-pack-example.png)

## Installing a pack

- Drag the pack's folder (or its `buddy.json`) onto the settings window. It is copied in and becomes your buddy.
- Or copy the folder into the buddies folder yourself and press "Buscar compañeros nuevos" in the settings. "Abrir carpeta de compañeros" opens it:
  - Linux: `~/.local/share/sorbi/buddies/` (with the Flatpak, `~/.var/app/io.github.zeyckler.Sorbi/data/sorbi/buddies/`)
  - macOS: `~/Library/Application Support/sorbi/buddies/`
  - Windows: `%APPDATA%\sorbi\buddies\`
- To remove a pack, delete its folder.

If a pack has a problem, the settings say which one and why.

## Making a pack

Start from the example in [`example-pack/vaso`](example-pack/vaso): copy it, rename the folder, and replace the pictures with yours.

### Pictures

- PNG with transparency. Square pictures work best: 512 × 512 is plenty. Bigger pictures are scaled down to 512 pixels; anything over 4096 pixels or 8 MB is refused.
- Every picture covers the same square box. Draw your buddy standing on the bottom edge: that is the floor, and the app draws a soft shadow under it. A picture that is not square is fitted inside the box, centred at the bottom.
- Draw still pictures. The app adds the motion (hops, squashes, shakes, breathing) and the extras (the falling drop and its splash, sweat drops when thirsty, the "z"s when asleep, sparkles and confetti when the goal is met).
- File names may use letters, numbers, `.`, `_`, `-` and spaces, must end in `.png`, and must sit in the same folder as `buddy.json` (no subfolders).

### `buddy.json`

The smallest pack needs a name and one picture:

```json
{
  "name": "Cactus",
  "moods": { "happy": "happy.png" }
}
```

Everything else is optional:

```json
{
  "name": "Vaso",
  "author": "Your name",
  "moods": {
    "happy": "happy.png",
    "fine": "fine.png",
    "thirsty": "thirsty.png",
    "parched": "parched.png",
    "done": "done.png",
    "asleep": "asleep.png"
  },
  "blink": "blink.png",
  "back": "back.png",
  "progress": ["stage-1.png", "stage-2.png", "stage-3.png"],
  "front": "front.png",
  "water": {
    "container": [[-26.5, -84], [26.5, -84], [20.5, -6.5], [-20.5, -6.5]],
    "empty": -7,
    "full": -80,
    "top": "#8EDCFA",
    "bottom": "#1E8EE0",
    "over": false
  },
  "anchors": { "sweat": [31, -78], "zzz": [27, -88], "pour": [0, -40] }
}
```

| Field | What it does |
|---|---|
| `name` | Shown under its tile and in notifications (up to 32 characters). |
| `author` | Shown when you hover its tile. |
| `moods.happy` | The main picture, and the one any missing mood falls back to. |
| `moods.fine`, `thirsty`, `parched`, `done`, `asleep` | One picture per mood (see below). A missing `parched` uses `thirsty` first. |
| `blink` | Shown for a moment every few seconds instead of the mood picture (not while asleep). |
| `back` | Drawn behind everything, for example the inside of a glass. |
| `progress` | Up to 12 pictures, from nothing drunk to the goal met, drawn behind the mood picture. The one shown follows the day's progress: with 4 pictures, the first one up to 25 %, the second up to 50 %, and so on. |
| `front` | Drawn over everything, for example reflections on glass. |
| `water` | Simulated water with waves, splashes and droplets, inside `container`: a convex polygon of 3 to 64 points. It rises from `empty` (the water level with nothing drunk) to `full` (with the goal met). `top` and `bottom` are its colours (`#RRGGBB` or `#RRGGBBAA`). It is drawn behind the mood picture, so leave the inside of your buddy transparent, unless `over` is `true`. |
| `anchors` | Where the sweat drop and the "z"s go, and where drinks fall (`pour`; with water, they fall at its `x`). |

Unknown fields are ignored, so packs made for newer versions still load.

### Coordinates

Positions use the box the pictures cover: `x` goes from -50 (left) to 50 (right) and `y` from -100 (top) to 0 (the floor). In a 512 × 512 picture, the pixel at (`px`, `py`) is at `x = px / 5.12 - 50`, `y = py / 5.12 - 100`.

### Layers

From back to front: `back`, the `progress` stage, the water (unless `over`), the mood picture (or `blink`), the water (if `over`), `front`, and the app's extras on top.

### Moods

| Mood | When |
|---|---|
| `happy` | On pace or ahead. |
| `fine` | A little behind, less than a glass. |
| `thirsty` | A glass behind. |
| `parched` | Two glasses behind. |
| `done` | Goal met. |
| `asleep` | Outside the schedule (or after showing it at night). |

## Sharing a pack

Zip the folder; whoever receives it unzips it and drags the folder onto the settings window. If you want others to reuse or change your pictures, add a licence file and say so in your post.
