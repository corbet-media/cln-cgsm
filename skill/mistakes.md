# Typical mistakes with motion films

Handed to a fresh blind critic only (`cgs` `docs/LAYOUT.md`). Every entry reports what goes wrong, how to spot it, and what to do.

## 1. One-frame flicker, z-fighting, or pop-in
- **what goes wrong**: Overlapping translucent planes, unstable CSS subpixel transforms, or un-clamped per-frame branches flash for 1–2 frames (`m.flicker`).
- **how to spot it**: Scrub frame-by-frame across the contact sheet and flag strips around rapid entrances; look for a single frame whose brightness or colour snaps cleanly away from both neighbours.
- **what to do**: Offset coplanar layers cleanly in depth/opacity, avoid stateful `seek(t)` toggles across adjacent frames, and remove unguarded `>=` boundary conditions.

## 2. Unscripted frame jumps or missing cut/cue marks
- **what goes wrong**: Hard cuts, sudden camera leaps, or vanishing subjects happen without a declared scene cut (`m.frame_jump`), or audio/visual marks drift off the visible event (`cdsm/guide.md`).
- **how to spot it**: Play across scene joins and check the frame difference between `frame n` and `frame n+1`; compare `scene` and `cue` mark timestamps against visual transitions and hit transients.
- **what to do**: Declare intentional cuts in `brief.scenes`, ease continuous transitions in cleanly, and align every visual/sound cue mark to its exact millisecond.

## 3. Stale `seek(t)` state, timers, or frozen single-colour stretches
- **what goes wrong**: Keeping module state across `seek(t)` frames or using timers/CSS transitions causes non-deterministic jumps between parallel workers (`m.rules`), while static holds over `0.5 s` look frozen (`m.empty`).
- **how to spot it**: Scrub out of order (from end back to start) or inspect consecutive frames on a strip; check for identical static full-colour holds over `0.5 s`.
- **what to do**: Express every style, transform, and opacity as a pure mathematical function of `t` with gentle micro-motion during reading holds.

## 4. Strobing motion (`> 120 px/frame` or linear robotic pan)
- **what goes wrong**: Objects or captions whipping faster than `120 px/frame` at `1080p` (or `> 90 deg/s` rotation) strobe uncomfortably on `24`/`30 fps`, especially with `linear` instead of eased curves (`cdsm/guide.md`).
- **how to spot it**: Step frame-by-frame through any camera move or title entrance and measure horizontal/vertical pixel travel between two frames; watch for jerky steps or flat `linear` starts and hard stops.
- **what to do**: Lengthen travel duration, apply `ease-out` / `ease-in-out` easing (`arrive, overlap, settle` rather than arrive-stop-move-on), or pair intentional fast whips with gentle cross-dissolves.

## 5. Tiny or low-contrast on-screen type at phone width
- **what goes wrong**: Titles or captions sized only for desktop `1920x1080` become illegible when scaled down to `480 px` phone width, or bare text over moving graphics drops below `4.5:1` contrast (`cdsg/guide.md`, `cdsm/guide.md`).
- **how to spot it**: View key frames and contact-sheet tiles at `480 px` width without zooming; check subtitles and labels over bright backgrounds or gradients.
- **what to do**: Keep primary on-screen type large enough to read effortlessly at `480 px` width, place titles inside inner safe margins (`5–8%`), and back labels over imagery with an opaque pill or scrim (`fill-opacity = 1` on text).

## 6. Blown-out pale glare or glow hiding flat composition
- **what goes wrong**: Large pale surfaces (`> 25%` above `215/255` BT.709 luma) blow out detail, and decorative `box-shadow` glow hides weak figure-ground contrast (`cdsg/guide.md`).
- **how to spot it**: View frames in greyscale; check whether subject and typography separate cleanly from ground without glow filters and whether bright areas clip into chalky white.
- **what to do**: Establish clear luminance hierarchy between ground, surface, and ink, dial peak highlights below clipping, and trim additive glow.

## 7. Observer distance, dead camera, and uniform framing
- **what goes wrong**: Keeping every shot at one medium scale looking slightly down with a single stiff axis makes multi-second films feel like a slideshow.
- **how to spot it**: Inspect shot variety across the contact sheet: if every frame keeps identical horizon height and subject scale from first tile to last, the staging is flat.
- **what to do**: Vary framing (wide context vs focused detail), change camera height cleanly across scenes, and move elements intentionally toward the takeaway.

## 8. Off-beat audio mix, dead air, or clipped transients
- **what goes wrong**: Sound effects land off visual hits, background music collides with `500–2000 Hz` voiceover clarity, loudness drifts outside `±1 LU` of target (`-14 LUFS`), true peak clips over `-1.0 dBTP`, or `mono` mixes keep wide stereo side energy (`m.loudness`, `m.silence`, `m.stereo_width`).
- **how to spot it**: Listen and inspect loudness/true-peak measurements alongside cue marks; check whether voice stays crisp above backing beds and whether mono-ordered tracks collapse stereo phase cleanly.
- **what to do**: Trigger contracted sound parts at exact visual hit marks, duck backing gain smoothly around spoken cues, normalize loudness within `±0.5–1.0 LU`, and match `stereo-width`.

## 9. Ungrounded elements or cropped captions
- **what goes wrong**: Floating cards or props cross through one another without contact cues, or WebVTT captions overrun film duration, overlap in time, or cover key lower-third labels (`m.captions`).
- **how to spot it**: Scrub transition overlaps and cue endpoints; check final subtitle cue `end <= seconds` and verify lower-third graphics clear the subtitle band.
- **what to do**: Reserve the bottom safe band when captions are present, clamp every WebVTT cue within `0..seconds`, and separate overlapping elements in Z or timing.

## 10. Repeating the opening frame and generic template staging
- **what goes wrong**: Ending on the exact opening visual or reusing identical card-fly-in layouts across unrelated orders.
- **how to spot it**: Compare the first and last tiles of the contact sheet and check across adjacent works in `works/`: swapping topics should never leave the motion unchanged.
- **what to do**: Let the opening and closing frames show distinct state change or resolution, and tailor pacing, cadence, and staging to the order's actual takeaway and description.
