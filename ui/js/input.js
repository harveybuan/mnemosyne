// Pointer and keys.
import { PROJECT } from "./kinds.js";
import { screenRadius } from "./labels.js";

export function createInput(canvas, s, camera, labels, actions) {
  let press = null;

  function pick(x, y) {
    const project = camera.projector(), spot = [0, 0, 0];
    let best = -1, score = Infinity;
    for (let i = 0; i < s.n; i++) {
      if (!s.visible[i]) continue;
      project(s.pos[i * 3], s.pos[i * 3 + 1], s.pos[i * 3 + 2], spot);
      if (spot[2] < 3) continue;
      const reach = Math.max(screenRadius(s, i, camera, spot[2]) + 4, 7);
      const d = Math.hypot(spot[0] - x, spot[1] - y);
      if (d > reach) continue;
      // The closest to the pointer; a core is the easier to hit, what is in front wins a tie.
      const value = d / reach - (s.kind[i] === PROJECT ? 0.35 : 0) + spot[2] * 1e-5;
      if (value < score) [best, score] = [i, value];
    }
    return best >= 0 ? best : labels.nameAt(x, y);
  }

  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener("pointerdown", (e) => {
    document.activeElement?.blur();
    canvas.setPointerCapture(e.pointerId);
    const star = pick(e.clientX, e.clientY);
    const shift = e.button === 2 || e.shiftKey;
    // Only a galaxy can be carried; dragging anything else turns the sky.
    const carry = !shift && star >= 0 && s.kind[star] === PROJECT && s.view.kind === "sky";
    press = { x: e.clientX, y: e.clientY, star, id: s.id[star], moved: false, shift, carry };
  });
  canvas.addEventListener("pointermove", (e) => {
    if (!press) {
      actions.hover(pick(e.clientX, e.clientY));
      return;
    }
    const dx = e.clientX - press.x, dy = e.clientY - press.y;
    if (!press.moved && Math.hypot(dx, dy) < 4) return;
    if (press.carry) actions.carry(press.id, dx, dy);
    else if (press.shift) camera.pan(dx, dy);
    else camera.turn(dx, dy);
    Object.assign(press, { x: e.clientX, y: e.clientY, moved: true });
    canvas.classList.add("dragging");
    actions.moved();
  });
  const release = (e) => {
    if (!press) return;
    canvas.classList.remove("dragging");
    if (!press.moved) {
      if (press.id !== undefined && e.button === 0) actions.open(press.id);
    } else if (press.carry) actions.drop(press.id);
    press = null;
    actions.moved();
  };
  canvas.addEventListener("pointerup", release);
  canvas.addEventListener("pointercancel", release);
  canvas.addEventListener("pointerleave", () => !press && actions.hover(-1));
  canvas.addEventListener("dblclick", (e) => {
    const star = pick(e.clientX, e.clientY);
    if (star < 0) return actions.frame();
    if (s.kind[star] === PROJECT) actions.show({ kind: "project", name: s.label[star] });
    else actions.show({ kind: "local", id: s.id[star], depth: 1 });
  });
  canvas.addEventListener("wheel", (e) => {
    e.preventDefault();
    const step = e.deltaY * (e.deltaMode === 1 ? 16 : 1);
    camera.zoom(Math.exp(-step * (e.ctrlKey ? 0.012 : 0.0022)), e.clientX, e.clientY);
    actions.moved();
  }, { passive: false });
  // The trackpad pinch of WebKit.
  let pinch = 1;
  canvas.addEventListener("gesturestart", (e) => {
    e.preventDefault();
    pinch = 1;
  });
  canvas.addEventListener("gesturechange", (e) => {
    e.preventDefault();
    camera.zoom(e.scale / pinch, e.clientX, e.clientY);
    pinch = e.scale;
    actions.moved();
  });

  const ARROWS = { ArrowLeft: [30, 0], ArrowRight: [-30, 0], ArrowUp: [0, 30], ArrowDown: [0, -30] };
  addEventListener("keydown", (e) => {
    const typing = e.target.tagName === "INPUT";
    if (e.metaKey && (e.key === "f" || e.key === "k")) {
      e.preventDefault();
      actions.search();
    } else if (e.key === "Escape") actions.escape();
    else if (typing || e.metaKey || e.ctrlKey) return;
    else if (e.key === "/") {
      e.preventDefault();
      actions.search();
    } else if (ARROWS[e.key]) {
      e.preventDefault();
      camera.turn(...ARROWS[e.key]);
      actions.moved();
    } else if (e.key === " " && e.target.tagName !== "BUTTON") {
      e.preventDefault();
      actions.pause();
    } else if (e.key === "+" || e.key === "=") actions.zoom(1.35);
    else if (e.key === "-") actions.zoom(1 / 1.35);
    else if (e.key === "0") actions.wholeSky();
    else if (e.key === "[") actions.back();
  });
  document.getElementById("pause").addEventListener("click", () => actions.pause());
  document.getElementById("zoom-in").addEventListener("click", () => actions.zoom(1.35));
  document.getElementById("zoom-out").addEventListener("click", () => actions.zoom(1 / 1.35));
  document.getElementById("zoom-fit").addEventListener("click", () => actions.wholeSky());
}
