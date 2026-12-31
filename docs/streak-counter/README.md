# Karustoke streak counter: TV handover

The approved design (shape locked 31 Dec 2026). `preview.mp4` shows it drawn the way mpv will: text through libass, flame bitmap on top.

## What to build

1. At the start of each song, work out the singer's run and song count for the night, then call the equivalent of `plan()` in `tools/reference.py`. It returns nothing when there is nothing to show. A broken run shows nothing.
2. While the song plays, draw `scene(plan, name, picture, t)` 25 times a second. It returns the ASS events and one flame frame.
3. When the song ends, pass `end` so it fades out.

`tools/reference.py` is the source of truth for positions, sizes and motion. Port `plan()` and `scene()`; the rest is helpers. After the shrink nothing in the text changes, so only the flame needs updating.

## Drawing in mpv

| Layer | Command | Notes |
|---|---|---|
| Wash, dark mic head, number, words, bar | `osd-overlay`, `ass-events`, res 1280x720 | IDs 42 to 44 are taken in the player crate; use another. Send new events for each step of the motion rather than relying on `\t` or `\move`. |
| Flame | `overlay-add`, `fmt=bgra` | Drawn above every `osd-overlay`. That is why the ring centre is clear: the number shows through. |

- `overlay-add` works in **screen pixels**, not 1280x720. Read `osd-width` and `osd-height`, multiply positions by `osd-height / 720`, and pick the `720p` or `1080p` sheets. Use `dw` and `dh` for other sizes and for the shrink (they are in the mpv 0.40 manual; check the version on the machine).
- It needs **premultiplied BGRA**. The PNGs are ordinary straight-alpha RGBA, so multiply B, G and R by alpha after decoding.
- For the fade in and out, multiply all four channels by the opacity.
- Before mpv 0.42 a large `offset` maps the whole file, so give each frame its own small buffer or file.
- Swap from the large to the badge sheet at the same frame number: both sizes have the same frames.

## Sprites

25 fps, frames left to right then top to bottom. `sprites/sprites.json` has the cell size, columns, frame count, and where the mark and ring sit in the cell. Names end in `-large` or `-badge`, then `-720p` or `-1080p`.

| Sheet | Frames | Use |
|---|---|---|
| `enter-campfire` | 65 | Pilot light to Campfire: the first run shown (2 in a row) |
| `enter-third` | 65 | Pilot light, Campfire, then Wildfire on the tick: 3 in a row |
| `enter-wildfire-tick` | 65 | Pilot light to Wildfire, flaring again on the tick: 4 or more |
| `enter-wildfire` | 65 | Pilot light to Wildfire: every 10th song |
| `campfire` | 183, loops | After its entry clip |
| `wildfire` | 142, loops | After its entry clip |

Each entry clip starts at 0 s with the slide-in and hands over to frame 0 of its loop. Entry clips come in the large size only.

## Settings

`counter.env.example` lists every adjustable value with its approved default. `tools/reference.py` already reads these names, so you can try a value with, for example:

    KARAOKE_STREAK_LARGE_SECONDS=5 python3 tools/preview.py test.mp4

Keep `KARAOKE_STREAK_LARGE_SECONDS` at 2.6 or more, so the entry clip finishes before the shrink.

Three things are baked into the sprites. Change them in `tools/config.json` and run `python3 tools/render.py`:

- the flame's coral
- the mark's size (225 units tall; `MARK_H` in the reference must match)
- the land and tick beats, if they move by more than about 0.1 s. `LAND_SECONDS` and `TICK_SECONDS` move the number, but the flame flares on the beats it was rendered with.

If you expose only a few settings, take `ENABLED`, `RUN_FROM`, `WILD_FROM`, `TOTAL_EVERY`, `LARGE_SECONDS`, `BADGE_SCALE` and `WASH_OPACITY`. If `BADGE_SCALE` is not 0.5, scale the large sheet instead of using the badge sheet.

## Fonts

Inter Black, Inter Black Italic and Inter ExtraBold Italic (`fonts/`, SIL Open Font License) must be installed in the image, or put in a folder passed as `--osd-fonts-dir`. ASS `\fs` is 1.21 times the CSS size for Inter; the reference handles that. `widths.json` holds letter widths for placing the words. Names in other scripts fall back to another installed font, with estimated widths.

## Other files

- `web/karustoke-combo.js` with `web/karustoke-flame-streak.js`: the same counter for a browser. These have their own constants and do not read the env file.
- `web/karustoke-flame.js`: the original flame with the known bug fixed (its animation handle is now `this._raf`, not `this.id`). Nothing else changed.
- `pictures.json`: the same drawings as `PICTURE_DRAWINGS` in `tv_notices.rs`; use those in Rust.

## Not tested

A real mpv window or the TV. The preview used ffmpeg with libass at 1280x720. Check on the TV: text size from the far end of the room, CPU use at 25 updates a second, and a bright video behind the badge.
