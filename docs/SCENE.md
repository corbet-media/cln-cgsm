# The rules of a scene

Every frame is a pure function of time. Frames are drawn out of order by several browsers.

| Do | Do not (found by `m.rules`, with file and line) |
|---|---|
| set `window.film = { seek(t) }`, `t` in seconds | keep anything from an earlier frame |
| compute every position and colour from `t` | `Math.random`, `Date`, `performance.now` |
| use files of the program | any address of the network, `fetch`, sockets |
| | timers, `requestAnimationFrame`, `.animate()` |
| | CSS `transition`, `animation`, `@keyframes`, SVG `<animate>` |

The rules check reads the text of the program; it is a help for the writer. The protection is the
cage the engine runs in.

```html
<div id="film"><div id="card"></div></div>
<script>
  const card = document.getElementById("card");
  const span = (t, start, length) => Math.min(1, Math.max(0, (t - start) / length));
  window.film = { seek(t) { card.style.transform = `translateX(${900 * span(t, 0.2, 1.6)}px)`; } };
</script>
```

Leave no stretch over half a second in one single colour, and write text that can be read: the
engine's check looks at contrast and layout. Size any `<img src="assets/...">` explicitly in your scene CSS so stacked or wide assets fit inside the film bounds. A whole example is in `examples/hello/`.
