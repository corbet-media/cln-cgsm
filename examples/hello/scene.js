// The scene is a pure function of time: nothing is kept from one frame to the next.
document.getElementById("hello").textContent = window.WORDS.hello;
const card = document.getElementById("card");
const ease = (p) => (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2);
const span = (t, start, length) => Math.min(1, Math.max(0, (t - start) / length));
window.film = {
  seek(t) {
    card.style.transform = `translateX(${920 * ease(span(t, 0.2, 1.6))}px)`;
  },
};
