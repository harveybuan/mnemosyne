// Loose dust along the arms and the far stars. Drawn only: it is not memory.
const CORE = 16, TWIST = 2.6, MOST = 3600;

export function dustFor(galaxies) {
  let seed = 7;
  const random = () => ((seed = (seed * 48271) % 2147483647) / 2147483647);
  const spread = () => random() + random() + random() - 1.5;
  const armed = galaxies.filter((g) => g.arms > 0);
  const total = armed.reduce((sum, g) => sum + g.radius * g.radius, 0);
  const out = [];
  for (const g of armed) {
    const count = Math.round((MOST * g.radius * g.radius) / total);
    const direction = Math.sign(g.speed) || 1;
    for (let k = 0; k < count; k++) {
      const r = CORE * 0.7 + Math.pow(random(), 0.85) * (g.radius * 1.05 - CORE * 0.7);
      const arm = ((k % g.arms) * Math.PI * 2) / g.arms;
      const angle = arm - direction * TWIST * Math.log(r / CORE) + spread() * 0.5;
      out.push(g.core, r, angle, spread() * (2 + 8 * Math.exp(-r / 60)), g.speed, g.tilt, g.lean, random());
    }
  }
  return new Float32Array(out);
}

/** Far stars on a great sphere: they turn with the camera and hardly move. */
export function farStars(count = 1400) {
  let seed = 31;
  const random = () => ((seed = (seed * 48271) % 2147483647) / 2147483647);
  const out = new Float32Array(count * 4);
  for (let i = 0; i < count; i++) {
    const y = random() * 2 - 1, a = random() * Math.PI * 2;
    // A band of more stars across the sky, like the Milky Way.
    const flat = i % 3 === 0 ? 0.18 : 1;
    const v = [Math.cos(a) * Math.sqrt(1 - y * y), y * flat, Math.sin(a) * Math.sqrt(1 - y * y)];
    const length = Math.hypot(...v);
    out.set([v[0] / length, v[1] / length, v[2] / length, Math.pow(random(), 3)], i * 4);
  }
  return out;
}
