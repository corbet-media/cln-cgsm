# cgsm: media, motion

Deterministic `motion.film` generator on [cgs](https://git.corbet.ch/corbet-media/cln-cgs). Renders HTML/CSS/JavaScript scene programs (`window.film = { seek(t) }`) into checked MP4 films, PNG posters, and WebVTT captions with reproducible recipes.

## What `cgsm` makes — and where the border is

- **Makes**: `motion.film` (`Determinism::Repeatable`, `rough: true`) — encoded `video/mp4` (`H.264`, `yuv420p`, BT.709, optional `AAC 48 kHz` stereo), `image/png` poster, optional `text/vtt` captions, and `scene` / `cue` time marks (plus tiled PNG inspection strips via `cgsm strip`).
- **Composes from sibling generators**: `graphic.*` (`chart`, `diagram`, `icon`, `card`, `markup`), `image.picture`, `sound.effect`, and `audio.voiceover` via `cgs` part assembly (`brief.parts`), placing visual assets into `assets/<role>.<ext>`, timing audio hits from part marks, and exposing part metadata/marks under `window.DESIGN.parts`.
- **Does NOT make**:
  - AI-generated or camera-captured live-action video, or video transcoding/editing pipelines (`cgsf`).
  - Interactive runtime web pages or client applications (`cgsu`, `cgsw`).
  - Standalone charts/diagrams/icons/cards (`cgsg`), slide decks (`cgsd`), solo sound/music/speech (`cgsz`, `cgsa`), or standalone still illustrations/photos (`cgsi`).

## Commands

| Command | What it does |
|---|---|
| `cgsm check <folder>` | Static scene rules + engine layout check as JSON; exit `1` on findings |
| `cgsm stills <folder> --at 0,4,8.4 --out <dir>` | Render PNG frames at given seconds |
| `cgsm strip <folder> --from 11 --to 12.4 --out <file.png>` | Neighbouring frames tiled into one PNG (at most 100) |
| `cgsm draft <folder> [--from s --to s] --out <file.mp4>` | Half-size preview MP4 using `sound/` files if present |
| `cgsm pack <folder> [--entries <json>] [--style <id>] [--input role=creation:version] --out order.json` | Package a scene folder into a `cgs` order (validating `brief.rights`) |
| `cgsm run --order <file> --store <dir> --door <cds or bundle.json> [--routes <file>]` | Run `motion.film` through `cgs::kit` (requires `CGSM_ENGINE`) |
| `cgsm declaration` | Print the `cgs` declaration JSON |
| `cgsm schema [--check] [motion.film]` | Print or verify `schema/motion.film.brief.json` |

Exit codes: `0` done, `1` refused or failed check, `2` CLI usage error, `3` abandoned.

## Scene program, `cds`, and `parts`

| Item | Behaviour |
|---|---|
| `schema/motion.film.brief.json` | Order brief schema: `title`, `alt`, `rights`, `width`, `height`, `fps`, `seconds`, `poster`, `sheet`, `scenes`, `cues`, `parts`, `sound`, `loudness`, `captions`, `words`, `program`, `thirdParty` |
| `cds` categories (`uses.toml`) | Follows `brand`, `motion`, `graphic`, `look`, `sound`, and `tone` (`cgsm-neutral-light` default). Person verbatim `words` override derived entry fields; unfollowed fields are reported via `notFollowed` |
| `design.js` / `words.js` | Generated per run as `window.DESIGN = {...}` (resolved tokens + `parts` + `scenes` + `cues`) and `window.WORDS = {...}` (strict parsed JSON) |
| `rough: true` | Generates a self-contained pure-function placeholder film when `program` is omitted, forwarding `rough` to contracted parts and emitting complete `scene`/`cue` marks |

## Checks (`cdsq` answers)

| Check | Answers `cdsq` (`category.field` / `measure`) | Passes when |
|---|---|---|
| `m.rules` | — | Scene program follows pure `seek(t)` rules of [docs/SCENE.md](docs/SCENE.md) |
| `m.page` | — | Engine layout probe reports zero errors |
| `m.picture` | `motion.whole` (`video.encoded_stream`) | `H.264`, `yuv420p`, BT.709 `tv` range, monotonic PTS, exact ordered width/height/fps |
| `m.duration` | — | Exact frame count `round(seconds * fps)` |
| `m.empty` | — | No contiguous single-colour run exceeding `0.5 s` |
| `m.flicker` | `motion.whole` (`video.flicker`) | No 1-frame luma/colour flash outside declared scene cuts |
| `m.frame_jump` | `motion.whole` (`video.frame_jump`) | No unscripted frame jump outside declared cuts (`unproven` if non-continuous without `scenes`) |
| `m.cadence` | `motion.cadence` (`video.cadence`) | Matches ordered cadence (`ones`, `twos`, `threes`, `fours`; `unproven` on static/short clips) |
| `m.aspect` | `graphic.aspect` (`image.aspect`) | Encoded aspect ratio matches `graphic.aspect` within tolerance |
| `m.canvas_width` | `graphic.canvas-width` (`layout.canvas_width`) | Pixel width matches ordered `graphic.canvas-width` (or `unproven` if overridden by `brief.width`) |
| `m.loudness` | (`sound.loudness` via `entry_checks`) | Integrated loudness within `1.0 LU` (`0.5 LU` for `entry_checks`) of target and true peak `<= -1.0 dBTP` |
| `m.silence` | — | Ordered audio is present and louder than `-60 LUFS` |
| `m.stereo_width` | `sound.stereo-width` (`audio.stereo_width`) | Side/mid ratio matches ordered `mono`, `focused`, or `wide` |
| `m.captions` | — | Valid WebVTT with strictly increasing cues inside `0..seconds` |
| `m.language_tag` | `tone.language-tag` (`text.language_tag`) | Regional orthography matches the active BCP 47 tag (and each `alt`/caption track's own tag) |
| `m.contractions` | `tone.contractions` (`text.contractions`) | Copy follows `tone.contractions` (`never`, `allowed`, `preferred`) |
| `m.prefer_words` | `tone.prefer-words` (`text.prefer_words`) | Copy avoids discouraged phrasing listed in `tone.prefer-words` |
| `m.aside_marks` | `tone.aside-marks` (`text.aside_marks`) | Parenthetical/aside marks match `tone.aside-marks` |
| `m.heading_case` | `tone.heading-case` (`text.heading_case`) | Film title matches ordered `tone.heading-case` |
| `m.exclamation_marks` | `tone.exclamation-marks` (`text.exclamation_marks`) | Exclamation mark count respects `tone.exclamation-marks` |
| `m.emoji` | `tone.emoji` (`text.emoji`) | Copy respects `tone.emoji` (`never`, `rare`, `free`) |

## Kitchen (`tools/` and `ToolsPort`)

`src/` knows no rendering tool by name: planning and results cross the root `cgs::tools::ToolsPort` contract (`src/plan.rs`, `tools/default.toml`, `tools/<tool>/tool.toml`, `skill.md`). The default `hyperframes` adapter (`tools/hyperframes/main.rs`, binary `cgsm-hyperframes`) runs HyperFrames (`0.10.78`) inside `src/cage.rs` (`bwrap` cage using fixed system directories `/usr/bin`, `/bin`, `/run/current-system/sw/bin`, or `PATH` entries whose canonical path lies inside `/nix/store/`; `CGSM_SANDBOX=none` only inside an outer cage, `CGSM_RASTER=card` never used in CI), or delegates to `CGSM_ENGINE` when it names an executable stand-in. When `CGSM_ENGINE` is unset or invalid, `cgsm-hyperframes` returns `Refusal::unavailable` naming `CGSM_ENGINE`.

`bwrap`, `ffmpeg`, and `ffprobe` in those fixed system directories or `/nix/store/` on `PATH` (and `node` inside `CGSM_ENGINE`) are required for real engine runs. Tests use a deterministic `ffmpeg` `LocalTools` stand-in unless `CGSM_ENGINE` is set. To run the ignored real-engine test on the smallest order (`orders/01-headline-card.json`):

```sh
CGSM_ENGINE=/path/to/engine cargo test --test it -- --ignored real_tool_makes_smallest_order
```

## Build and test

```sh
cargo build --locked
cargo test --locked
```

## Licence

The tools are licensed under LGPL-3.0-only WITH LGPL-3.0-linking-exception; see [LICENSE.md](LICENSE.md).
