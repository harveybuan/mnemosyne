// Where one looks from: circling a point, at a distance.
const FOV = (45 * Math.PI) / 180;
const FLIGHT = 1.4;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
const mix = (a, b, k) => a.map((v, i) => v + (b[i] - v) * k);

export function createCamera(reduced) {
  const camera = { target: [0, 0, 0], dist: 1500, yaw: 0, pitch: (35 * Math.PI) / 180, shift: 0, flight: null, follow: null, touched: false };

  camera.focal = () => innerHeight / 2 / Math.tan(FOV / 2);
  /** Screen point that looks at the target; left of the middle while the pane is open. */
  camera.centre = () => [innerWidth / 2 - camera.shift, innerHeight / 2];
  camera.basis = () => {
    const sy = Math.sin(camera.yaw), cy = Math.cos(camera.yaw), sp = Math.sin(camera.pitch), cp = Math.cos(camera.pitch);
    return { right: [cy, 0, -sy], up: [-sp * sy, cp, -sp * cy], back: [cp * sy, sp, cp * cy] };
  };
  /** A function from a point of the sky to [screen x, screen y, depth]. */
  camera.projector = () => {
    const { right, up, back } = camera.basis(), f = camera.focal(), [cx, cy] = camera.centre(), [tx, ty, tz] = camera.target;
    return (x, y, z, out = [0, 0, 0]) => {
      const dx = x - tx, dy = y - ty, dz = z - tz;
      const depth = camera.dist - (dx * back[0] + dy * back[1] + dz * back[2]);
      out[0] = cx + (f * (dx * right[0] + dy * right[1] + dz * right[2])) / depth;
      out[1] = cy - (f * (dx * up[0] + dy * up[1] + dz * up[2])) / depth;
      out[2] = depth;
      return out;
    };
  };

  /** The target and distance that show all these balls {c, r} in the free part of the window. */
  camera.fitting = (balls, margin) => {
    if (!balls.length) return { target: [0, 0, 0], dist: 600 };
    const { right, up, back } = camera.basis(), f = camera.focal();
    const tx = Math.max(100, innerWidth - margin.left - margin.right) / 2 / f;
    const ty = Math.max(100, innerHeight - margin.top - margin.bottom) / 2 / f;
    // The free part of the window need not be centred on what the camera looks at,
    // which is `margin.shift` to the left of the window's middle.
    const cx = ((margin.left - margin.right) / 2 + margin.shift) / f, cy = (margin.bottom - margin.top) / 2 / f;
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let target = [0, 1, 2].map((k) => balls.reduce((sum, b) => sum + b.c[k], 0) / balls.length);
    let dist = 3000;
    for (let pass = 0; pass < 12; pass++) {
      let left = Infinity, rightmost = -Infinity, low = Infinity, high = -Infinity, front = -Infinity;
      for (const { c, r } of balls) {
        const d = c.map((v, k) => v - target[k]);
        const z = dot(d, back), depth = Math.max(dist - z, dist * 0.2);
        const x = dot(d, right) / depth, y = dot(d, up) / depth, w = r / depth;
        // A disc seen from above is flatter than it is wide.
        left = Math.min(left, x - w); rightmost = Math.max(rightmost, x + w);
        low = Math.min(low, y - w * 0.65); high = Math.max(high, y + w * 0.65);
        front = Math.max(front, z);
      }
      const mx = (left + rightmost) / 2 - cx, my = (low + high) / 2 - cy;
      target = target.map((v, k) => v + (right[k] * mx + up[k] * my) * dist * 0.8);
      const scale = Math.max((rightmost - left) / 2 / tx, (high - low) / 2 / ty);
      dist = Math.max(40, front + 20, dist * (0.3 + 0.7 * scale));
    }
    return { target, dist };
  };

  /** A smooth arc to `goal()`, which may move while we are on the way. */
  camera.fly = (goal, follow = null) => {
    camera.follow = follow;
    const to = goal();
    if (reduced.matches) {
      camera.flight = null;
      Object.assign(camera, to);
      return;
    }
    const gap = Math.hypot(...to.target.map((v, k) => v - camera.target[k]));
    const arc = clamp(gap / (camera.dist + to.dist) - 0.3, 0, 0.45);
    camera.flight = { target: [...camera.target], dist: camera.dist, goal, arc, at: 0 };
  };
  const stop = () => {
    camera.flight = camera.follow = null;
    camera.touched = true;
  };
  camera.turn = (dx, dy) => {
    camera.yaw -= dx * 0.0052;
    camera.pitch = clamp(camera.pitch + dy * 0.0052, -1.5, 1.5);
    camera.touched = true;
  };
  camera.pan = (dx, dy) => {
    stop();
    const { right, up } = camera.basis(), k = camera.dist / camera.focal();
    camera.target = camera.target.map((v, i) => v - right[i] * dx * k + up[i] * dy * k);
  };
  /** Nearer or farther, towards the point under the pointer. */
  camera.zoom = (factor, x, y) => {
    const following = camera.follow;
    camera.flight = null;
    camera.touched = true;
    const next = clamp(camera.dist / factor, 30, 14000), k = next / camera.dist;
    // While travelling with a star it stays where it is.
    if (!following && x !== undefined) {
      const { right, up } = camera.basis(), [cx, cy] = camera.centre(), w = camera.dist / camera.focal();
      const under = camera.target.map((v, i) => v + right[i] * (x - cx) * w - up[i] * (y - cy) * w);
      camera.target = camera.target.map((v, i) => under[i] + (v - under[i]) * k);
    }
    camera.dist = next;
  };

  /** Moves a step; true while flying. */
  camera.tick = (dt, shift) => {
    const before = camera.shift;
    camera.shift = reduced.matches ? shift : camera.shift + (shift - camera.shift) * (1 - Math.exp(-dt * 9));
    const shifting = Math.abs(camera.shift - before) > 0.3;
    const flight = camera.flight;
    if (flight) {
      flight.at = Math.min(1, flight.at + dt / FLIGHT);
      const e = 1 - Math.pow(1 - flight.at, 3), to = flight.goal();
      camera.target = mix(flight.target, to.target, e);
      camera.dist = Math.exp(Math.log(flight.dist) * (1 - e) + Math.log(to.dist) * e) * (1 + flight.arc * Math.sin(Math.PI * e));
      if (flight.at === 1) camera.flight = null;
      return true;
    }
    if (camera.follow) camera.target = camera.follow();
    return shifting;
  };
  return camera;
}
