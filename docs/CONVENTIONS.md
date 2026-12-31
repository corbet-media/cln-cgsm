# Conventions

The shapes, events, and the loop are [cgs](https://git.corbet.ch/corbet-media/cln-cgs)'s (`docs/CONVENTIONS.md`). This is what is motion's own, and where it differs.

| Point | Here |
|---|---|
| Kind | `motion.film`, `Determinism::Repeatable`, `rough: true`, no presets |
| Styles & `cds` | `Styles::none()` (orders may omit style or pass `entries` for `brand`, `motion`, `graphic`, `look`, `sound`, `tone`); `uses.toml` maps followable fields and leaves others in `notFollowed` |
| Rights | Every brief states explicit `rights` (`holder`, SPDX `license`, `territories`, `audience`) — verified by `schema --check` and `cgsm pack` |
| Brief schema | `schema/motion.film.brief.json`, checked against `cgsm schema --check [motion.film]` |
| `words.js` | Strict JSON after `window.WORDS =`; parsed as data, never executed |
| `design.js` | Generated per run as `window.DESIGN = {...}` with resolved `cds` tokens, `parts`, `scenes`, and `cues` |
| `m.page`, `m.rules` | Checked before drawing and recorded in round settings; findings stop drawing early with structured faults |
| Time limit and leftovers | Subprocess calls carry `CGSM_CALL` in their environment; all helpers including orphaned session children are reaped when the call ends |
| Tools port | Isolated behind `cgs::tools::ToolsPort` and `src/plan.rs` (`tools/default.toml` + `tools/hyperframes/main.rs` running `CGSM_ENGINE` inside `src/cage.rs`); unconfigured returns `unavailable` naming `CGSM_ENGINE` |
| Real engine test | Run the ignored smoke order with `CGSM_ENGINE=/path/to/engine cargo test --test it -- --ignored real_tool_makes_smallest_order` |
