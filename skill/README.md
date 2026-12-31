---
name: cgsm
description: Make deterministic motion films (MP4, poster PNG, WebVTT captions) from HTML/CSS/JS scene programs and contracted parts.
---

# cgsm: motion films

1. **Look at `works/` first.** Run `cgsm list --store .` and `cgsm find --store . <words>` to inspect similar films and `works/<name>/notes.md`. When derived `cds` entry fields disagree with the person's verbatim `words`, the person's words win.
2. **Code-made (`repeatable`) through the engine port.** No image/video model is asked at runtime. With a configured engine (`CGSM_ENGINE`) and identical inputs, order, and descriptions, `cgsm` drives deterministic frame-by-frame seeking (`3` workers). Without `CGSM_ENGINE`, `cgsm run` refuses cleanly with `unavailable`.

## Kind & borders

| Order here (`motion.film`) | Send elsewhere instead |
|---|---|
| Kinetic typography, UI walkthroughs, data motion, explainers, logo stingers, annotated product demos driven as pure HTML/CSS/JS functions of `t` | Live AI/camera video synthesis or cutting (`cgsf`), interactive runtime web apps (`cgsu`), static charts/cards (`cgsg`), slide decks (`cgsd`), solo sound/voice (`cgsz`/`cgsa`), standalone pictures (`cgsi`) |

`cgsm` composes parts made by `cgsg` (`graphic.*`), `cgsi` (`image.picture`), `cgsz` (`sound.effect`), and `cgsa` (`audio.voiceover`) rather than synthesizing charts, illustrations, or audio waveforms itself.

## Scene program rules (`window.film = { seek(t) }`)

- Put `index.html` (with `<div id="film">`) plus `.css`, `.js`, and `assets/` under `program`. Hidden files, symlinks, and external URLs are refused.
- Every frame is rendered independently in parallel and out of order: compute all positions, sizes, colours, and visibility strictly as pure functions of `t` (seconds). Never use `Math.random`, `Date`, `performance.now`, `requestAnimationFrame`, `setTimeout`, `.animate()`, CSS `transition`/`animation`/`@keyframes`, SVG `<animate>`, or `fetch`.
- Read resolved `cds` styling tokens from `window.DESIGN`, spoken/title copy from `window.WORDS`, and contracted part assets + marks from `window.DESIGN.parts["<role>"]`.
- The page is given the design's faces: their files stand in `design-fonts/`, declared with `@font-face` under their family names. Set text in `DESIGN.look.displayFace`, `bodyFace` or `monoFace` (the first name is a family that is there; a family without a file is replaced and told in `adjustments`). A generic name such as `sans-serif` is still the machine's font.

## Brief, `cds`, `parts`, and `rough`

- **Schema**: `schema/motion.film.brief.json` (`cgsm schema motion.film`).
- **Mandatory fields**: `title`, `alt` (`{ "<lang>": "..." }`), `rights` (`holder`, SPDX `license`, `territories`, `audience`), and scene content (or `"rough": true` to synthesize a placeholder timing/layout reel with no `program`).
- **Dimensions & cadence**: `width` and `height` are even pixels (or omitted to follow `graphic.canvas-width` and `graphic.aspect`), `fps` in `{24, 25, 30, 50, 60}`, `seconds * fps` exact whole integer, `poster` inside `0..seconds`.
- **`cds` categories**: supply entries via `entries` (`brand`, `motion`, `graphic`, `look`, `sound`, `tone`). When omitted, `cgsm` applies `cgsm-neutral-light` (`-14 LUFS`, `ease-out`, continuous cut-rhythm, standard motion). Unfollowed category fields are reported through `notFollowed`.
- **Parts (`brief.parts`)**: list visual or audio parts with `role`, `kind`, and part `brief`/`entries`/`words`. `cgs` builds parts before assembling the film; changing one part produces a new film version leaving sibling parts untouched. Visual parts stage assets at `assets/<role>.<ext>`; sound parts attach audio inputs, inherit timing marks (`at[]`) and captions when omitted in `brief`, and appear in `window.DESIGN.parts`.
- **Marks**: declare `"scenes"` (`id`, `start`, `end`, optional `words`) and `"cues"` (`id`, `at`, optional `length`, optional `words`) in the brief; `cgsm` emits `scene` and `cue` `MarkKind::Time` marks plus part cue marks.

## Maker commands

- `cgsm check <folder>`: static scene rules + engine layout check before rendering.
- `cgsm stills <folder> --at 0,2.5 --out <dir>` / `cgsm strip <folder> --from 1 --to 2 --out strip.png` / `cgsm draft <folder> --out draft.mp4`: fast folder inspection.
- `cgsm pack <folder> --entries entries.json --out order.json`: turn a folder into a runnable order.
- `CGSM_ENGINE=<dir> cgsm run --order order.json --store <dir> --door <cds>`: render `film` and `poster`, and evaluate all 21 `m.*` checks + offered `cdsq` `entry_checks`.

## Examples (`brief` payloads)

### Standalone title card (rough placeholder or custom `program`)

```json
{
  "title": "Q3 latency drop",
  "alt": { "en": "Animated headline card showing p95 latency drop from 210 ms to 110 ms." },
  "width": 1280,
  "height": 720,
  "fps": 30,
  "seconds": 3.0,
  "poster": 2.4,
  "scenes": [{ "id": "intro", "start": 0.0, "end": 3.0 }],
  "cues": [{ "id": "reveal", "at": 1.2, "words": "Show 110 ms stat" }],
  "words": { "headline": "p95 fell 48%" },
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
}
```

### Composing a `graphic.chart` part + `sound.effect` part

```json
{
  "title": "Chart reveal with hit",
  "alt": { "en": "Bar chart animating Q1 to Q3 latency alongside a soft wooden impact cue." },
  "width": 1280,
  "height": 720,
  "fps": 30,
  "seconds": 4.0,
  "poster": 3.0,
  "parts": [
    {
      "role": "chart",
      "kind": "graphic.chart",
      "brief": { "title": "Latency fell", "takeaway": "p95 dropped 48%" }
    },
    {
      "role": "hit",
      "kind": "sound.effect",
      "gain": -6,
      "brief": { "title": "Beat hit", "event": "hit", "material": "wood" }
    }
  ],
  "rights": { "holder": "House", "license": "CC-BY-4.0", "territories": ["001"], "audience": "general" }
}
```
