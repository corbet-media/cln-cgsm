# HyperFrames (`motion.film`)

HyperFrames renders an HTML/CSS/JS scene program frame by frame in headless Chromium (`chrome-headless-shell`), inside `cgsm`'s `bwrap` cage (`CGSM_RASTER=cpu` by default, no network, no writable host paths).

## What the scene must give HyperFrames

- Keep one composition element `<div id="film">...</div>` inside `<body>`; `cgsm-hyperframes` stamps `data-composition-id="main"`, `data-start="0"`, `data-duration`, `data-width`, `data-height`, `data-fps`, and `data-no-timeline` onto it at render time.
- Drive every animated property strictly from `window.film.seek(seconds)` (fired on `hf-seek` events). Wait for nothing asynchonously: at any seek time `t`, the DOM must settle synchronously in the same call.
- Never use `Math.random()`, `Date.now()`, `new Date()`, `performance.now()`, `requestAnimationFrame`, `setTimeout`, `setInterval`, CSS `transition`/`animation`, `@keyframes`, or `http://`/`https://`/`//` URLs. Static checks (`m.rules`) refuse them before paying parts or starting Chromium.
- Read resolved `cds` tokens from `window.DESIGN` (`design.js`) and brief copy from `window.WORDS` (`words.js`). Place visual part SVGs/PNGs under `assets/<role>.<ext>`, and size `<img>` elements explicitly inside `#film` (for example with `max-width: 100%`, `max-height: 100%`, or flex/grid constraints) because scenes preserve standard HTML image sizing.

## Determinism and traps

- **Warm helper state**: HyperFrames normally spawns a long-lived background helper; `cgsm-hyperframes` sets `HYPERFRAMES_NO_WARM_CHECK=1` so scenes cannot leak state across cages.
- **CPU raster by default**: Set `CGSM_RASTER=card` only for interactive previewing; delivery renders stay on `cpu` (`WORKERS=3`) for byte-reproducible output across runs.
- **Cadence quantization**: When `motion.cadence` is `twos`/`threes`/`fours`, `cgsm-hyperframes` quantizes `e.detail.time` fed into `window.film.seek` to multiples of `cadenceStep` frames.
- **Sandbox and `CGSM_ENGINE`**: `CGSM_ENGINE` must point to a directory containing `engine/node_modules/.bin/hyperframes` and `browser/chrome-headless-shell/` (or an executable engine stand-in). Keep `CGSM_SANDBOX=none` out of normal use; use it only inside an outer namespace-restricted runner.
- **Fast iteration**: Use `cgsm check <folder>`, `cgsm stills <folder> --at ... --out ...`, `cgsm strip <folder> --from ... --to ... --out ...`, and `cgsm draft <folder> --out ...` before submitting a full `run` order.
