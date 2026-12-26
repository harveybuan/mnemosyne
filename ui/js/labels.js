// Names over the sky, the rings of new memories, and the last glow of what left.
import { PROJECT, SESSION, GROUP, PART, TOPIC, colourOf, projectColour, radiusOf } from "./kinds.js";
import { around, at } from "./space.js";

const MOST = 16, NEIGHBOURS = 22, RING_MS = 2500, GHOST_MS = 700, NAMED_FROM = 4.4;
// Memories have long names: they show theirs only from near. Tiny projects too.
const MEMORY_FROM = 5.6, TINY = 6, TINY_FROM = 0.62;
const FONT = "-apple-system, BlinkMacSystemFont, sans-serif";

/** A star's radius on screen, as the shader draws it. */
export function screenRadius(s, i, camera, depth) {
  const near = camera.focal() / Math.max(depth, 1), r = radiusOf(s.kind[i], s.weight[i]);
  return s.kind[i] === PROJECT ? Math.min(17, Math.max(2.2, r * 0.72 * Math.pow(near, 0.6))) : Math.min(4 + r * 1.2, Math.max(0.55, r * 0.56 * Math.pow(near, 0.85)));
}

export function createLabels(canvas) {
  const ctx = canvas.getContext("2d");
  const shown = new Map();
  let boxesOfProjects = [];
  const short = (text, most) => (text.length > most ? `${text.slice(0, most - 1).trimEnd()}…` : text);
  const overlaps = (boxes, b) => boxes.some((a) => b[0] < a[2] && b[2] > a[0] && b[1] < a[3] && b[3] > a[1]);
  // The window buttons, and all panels.
  const panels = () =>
    [[0, 0, 84, 34], ...[...document.querySelectorAll(".panel:not([hidden]), #status")].map((e) => {
      const r = e.getBoundingClientRect();
      return [r.left, r.top, r.right, r.bottom];
    })];

  /** The paths of the solar system around the chosen star, one for each step. */
  function paths(s, project) {
    const rings = new Map();
    for (let i = 0; i < s.n; i++) {
      if (s.parent[i] < 0) continue;
      const ring = rings.get(s.orbit[i * 6 + 4]) ?? { sum: 0, n: 0, i };
      ring.sum += s.orbit[i * 6];
      ring.n++;
      rings.set(s.orbit[i * 6 + 4], ring);
    }
    ctx.strokeStyle = "rgba(150, 170, 235, 0.16)";
    ctx.lineWidth = 1;
    const spot = [0, 0, 0], point = [0, 0, 0];
    for (const [tilt, ring] of rings) {
      const centre = at(s, s.parent[ring.i]);
      ctx.beginPath();
      for (let k = 0; k <= 90; k++) {
        around(ring.sum / ring.n, (k / 90) * Math.PI * 2, 0, 0, tilt, s.orbit[ring.i * 6 + 5], 0, point);
        const [x, y, depth] = project(centre[0] + point[0], centre[1] + point[1], centre[2] + point[2], spot);
        if (k && depth > 3) ctx.lineTo(x, y);
        else ctx.moveTo(x, y);
      }
      ctx.stroke();
    }
  }

  return {
    /** The project whose name is under the pointer. */
    nameAt(x, y) {
      return boxesOfProjects.find(([x0, y0, x1, y1]) => x >= x0 && x <= x1 && y >= y0 && y <= y1)?.[4] ?? -1;
    },
    /** True while something is still fading. */
    draw(s, camera, dt, now) {
      const dpr = devicePixelRatio || 1;
      if (canvas.width !== Math.round(innerWidth * dpr) || canvas.height !== Math.round(innerHeight * dpr)) {
        canvas.width = Math.round(innerWidth * dpr);
        canvas.height = Math.round(innerHeight * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, innerWidth, innerHeight);
      ctx.textBaseline = "middle";
      ctx.textAlign = "left";
      ctx.lineJoin = "round";
      let fading = false;

      const project = camera.projector();
      if (s.view.kind === "local") paths(s, project);
      const spot = [0, 0, 0];
      const where = (i) => project(s.pos[i * 3], s.pos[i * 3 + 1], s.pos[i * 3 + 2], spot);
      const boxes = panels();
      const placed = new Set();
      boxesOfProjects = [];
      let others = 0;
      const place = (i, forced) => {
        if (placed.has(i) || !s.visible[i]) return;
        const [x, y, depth] = where(i);
        if (depth < 3 || x < -40 || y < -20 || x > innerWidth + 40 || y > innerHeight + 20) return;
        const kind = s.kind[i], isProject = kind === PROJECT, focus = i === s.hover;
        const r = screenRadius(s, i, camera, depth);
        const size = isProject ? Math.min(14.5, 10.5 + Math.sqrt(s.weight[i]) / 12) : focus ? 12.5 : 11;
        ctx.font = `${isProject || focus ? 600 : 400} ${size}px ${FONT}`;
        const text = short(s.label[i], focus ? 70 : isProject ? 28 : kind === PART ? 26 : 30);
        const w = ctx.measureText(text).width, h = size + 3;
        const gap = Math.min(r, 16) + 4;
        const spots = [[x - w / 2, y + gap + h / 2], [x - w / 2, y - gap - h / 2], [x + gap + 3, y], [x - gap - 3 - w, y]];
        let at = spots.find(([lx, ly]) => !overlaps(boxes, [lx - 3, ly - h / 2, lx + w + 3, ly + h / 2]));
        if (!at && focus) at = spots[0];
        if (!at) return;
        const box = [at[0] - 3, at[1] - h / 2, at[0] + w + 3, at[1] + h / 2];
        boxes.push(box);
        if (isProject) boxesOfProjects.push([...box, i]);
        placed.add(i);
        const id = s.id[i];
        const alpha = Math.min(1, (shown.get(id) ?? 0) + dt * 6);
        shown.set(id, alpha);
        if (alpha < 1) fading = true;
        const dimmed = s.dim > 0 && !s.lit[i] ? 1 - 0.82 * s.dim : 1;
        const far = forced ? 1 : Math.min(1, Math.max(0.5, camera.dist / depth));
        ctx.globalAlpha = alpha * dimmed * far * (isProject || forced ? 1 : 0.85);
        ctx.strokeStyle = "rgba(4, 6, 12, 0.85)";
        ctx.lineWidth = 3;
        ctx.strokeText(text, at[0], at[1]);
        ctx.fillStyle = isProject ? (s.byProject ? projectColour(s.project[i]) : "#ffe4bd") : forced ? "#eef2ff"
          : kind === SESSION ? "#9aa6c6" : kind === GROUP ? "#d5ccff" : s.byProject ? projectColour(s.project[i]) : colourOf(kind);
        ctx.fillText(text, at[0], at[1]);
        if (!forced && !isProject) others++;
      };

      if (s.hover >= 0) {
        place(s.hover, true);
        s.near(s.hover).slice(0, NEIGHBOURS).forEach((i) => place(i, true));
      }
      if (s.selected >= 0) place(s.selected, true);
      if (s.matches) for (const i of s.order) if (s.lit[i] && others < 30) place(i, true);
      if (!(s.dim > 0.5)) {
        // Only when the camera is near enough can any small star be told apart.
        const close = camera.focal() / Math.max(camera.dist * 0.4, 1) > 1.6 || s.view.kind !== "sky";
        for (const i of s.order) {
          const depth = where(i)[2], kind = s.kind[i];
          if (depth < 3) continue;
          if (kind === PROJECT) {
            if (s.weight[i] >= TINY || camera.focal() / depth > TINY_FROM || s.recent.has(s.id[i])) place(i, false);
          } else if (close && others < MOST) {
            const from = s.view.kind === "sky" && kind < TOPIC && kind !== SESSION ? MEMORY_FROM : NAMED_FROM;
            if (screenRadius(s, i, camera, depth) >= from) place(i, false);
          }
        }
      }
      for (const id of shown.keys()) if (!placed.has(s.index.get(id))) shown.delete(id);

      const ring = (x, y, radius, width, colour, alpha) => {
        ctx.beginPath();
        ctx.arc(x, y, radius, 0, Math.PI * 2);
        ctx.lineWidth = width;
        ctx.strokeStyle = colour;
        ctx.globalAlpha = Math.max(0, alpha);
        ctx.stroke();
        ctx.globalAlpha = 1;
      };
      ctx.globalAlpha = 1;
      if (s.selected >= 0 && s.visible[s.selected]) {
        const [x, y, depth] = where(s.selected);
        if (depth > 3) ring(x, y, screenRadius(s, s.selected, camera, depth) + 6, 1.4, "#ffd8a1", 0.95);
      }
      for (const [id, since] of s.born) {
        const i = s.index.get(id), age = (now - since) / RING_MS;
        if (i === undefined || age >= 1) {
          s.born.delete(id);
          continue;
        }
        const [x, y, depth] = where(i);
        if (depth > 3) ring(x, y, screenRadius(s, i, camera, depth) + 3 + age * 30, 2 - age, "#e8efff", 1 - age);
        fading = true;
      }
      s.ghosts = s.ghosts.filter((ghost) => now - ghost.since < GHOST_MS);
      for (const ghost of s.ghosts) {
        const [x, y, depth] = project(...ghost.at, spot);
        const left = 1 - (now - ghost.since) / GHOST_MS;
        ctx.fillStyle = "#c4d5ff";
        ctx.globalAlpha = Math.max(0, left * 0.8);
        ctx.beginPath();
        if (depth > 3) ctx.arc(x, y, 3 * left + 1, 0, Math.PI * 2);
        ctx.fill();
        ctx.globalAlpha = 1;
        fading = true;
      }
      return fading;
    },
  };
}
