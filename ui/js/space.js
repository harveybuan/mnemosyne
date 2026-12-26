// Where a star is at a moment: the same short formula as in the shader (gl.js).
export const WOBBLE = 0.5;

/** The orbit of a star about its parent: a circle, tilted about an axis in the plane. */
export function around(radius, angle, height, speed, tilt, lean, t, out) {
  const at = angle + speed * t;
  const x = radius * Math.cos(at);
  const y = height + WOBBLE * Math.sin(t * 0.4 + angle * 7);
  const z = radius * Math.sin(at);
  const ux = Math.cos(lean), uz = Math.sin(lean), c = Math.cos(tilt), s = Math.sin(tilt);
  const along = (ux * x + uz * z) * (1 - c);
  out[0] = x * c - uz * y * s + ux * along;
  out[1] = y * c + (uz * x - ux * z) * s;
  out[2] = z * c + ux * y * s + uz * along;
  return out;
}

/** Parents before children, so that one pass places every star. */
export function orderByDepth(parent) {
  const depth = (i) => {
    let d = 0;
    for (let p = parent[i]; p >= 0 && d < 4; p = parent[p]) d++;
    return d;
  };
  const all = Array.from(parent, (_, i) => [depth(i), i]);
  return Int32Array.from(all.sort((a, b) => a[0] - b[0]), (a) => a[1]);
}

/** How much of its light a star keeps among its siblings: hundreds together would burn out. */
export function crowding(parent, kind, session, part) {
  const siblings = new Map();
  let parts = 0;
  for (let i = 0; i < parent.length; i++) {
    siblings.set(parent[i], (siblings.get(parent[i]) ?? 0) + 1);
    if (kind[i] === part) parts++;
  }
  return Float32Array.from(parent, (p, i) => {
    if (kind[i] === part) return Math.max(0.3, Math.min(1, Math.sqrt(400 / parts)));
    return p >= 0 && kind[p] === session ? Math.max(0.28, Math.min(1, Math.sqrt(70 / siblings.get(p)))) : 1;
  });
}

const scratch = [0, 0, 0];
/** Writes every star's place at time `t` into `s.pos`, with whatever glide is still on. */
export function placeAll(s, t) {
  const { parent, orbit, pos, offset, glide } = s;
  for (const i of s.depthOrder) {
    const o = i * 6, p = parent[i];
    if (p < 0) {
      pos[i * 3] = orbit[o];
      pos[i * 3 + 1] = orbit[o + 1];
      pos[i * 3 + 2] = orbit[o + 2];
    } else {
      around(orbit[o], orbit[o + 1], orbit[o + 2], orbit[o + 3], orbit[o + 4], orbit[o + 5], t, scratch);
      for (let k = 0; k < 3; k++) pos[i * 3 + k] = scratch[k] + pos[p * 3 + k] - offset[p * 3 + k] * glide;
    }
    if (glide) for (let k = 0; k < 3; k++) pos[i * 3 + k] += offset[i * 3 + k] * glide;
  }
}

export const at = (s, i) => [s.pos[i * 3], s.pos[i * 3 + 1], s.pos[i * 3 + 2]];
