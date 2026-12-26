// Holds what is on screen, runs the one clock, and keeps in step with the app.
import { createCamera } from "./camera.js";
import { createRenderer } from "./gl.js";
import { createInput } from "./input.js";
import { PROJECT, SESSION, TOPIC, GROUP, PART, isTask, radiusOf } from "./kinds.js";
import { createLabels } from "./labels.js";
import { createLegend } from "./legend.js";
import { createPane } from "./pane.js";
import { createSearch } from "./search.js";
import { at, crowding, orderByDepth, placeAll } from "./space.js";
import { ago, element } from "./text.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);
const reduced = matchMedia("(prefers-reduced-motion: reduce)");
const GLIDE_MS = 1000;

/** The open view as the page holds it. */
const s = {
  version: -1, view: { kind: "sky" }, n: 0, id: [], label: [], index: new Map(), links: [], projects: [], recent: new Set(), galaxies: [], status: null,
  kind: new Uint8Array(0), weight: new Float32Array(0), project: new Int32Array(0),
  parent: new Int32Array(0), orbit: new Float32Array(0), pos: new Float32Array(0), offset: new Float32Array(0), crowd: new Float32Array(0), depthOrder: new Int32Array(0),
  glide: 0, glideFrom: 0, visible: new Uint8Array(0), lit: new Uint8Array(0), order: [], adjacent: [],
  hover: -1, selected: -1, matches: null, dim: 0, byProject: false, born: new Map(), ghosts: [],
  near: (i) => s.adjacent[i] ?? [],
};
const clock = { t: 0, rate: 1, paused: false };
const camera = createCamera(reduced);
const gl = createRenderer($("sky"));
const labels = createLabels($("names"));
const dirty = { state: true };
let loading = false, again = false, busy = 0;
/** How far one has flown in: the whole sky, a galaxy, or a star. */
let level = { kind: "all" };
let skyWas = null;

const margin = () => ({ left: innerWidth > 1000 ? 120 : 60, top: 60, bottom: 40, right: $("pane").hidden ? 50 : $("pane").offsetWidth + 40 });
const paneShift = () => ($("pane").hidden ? 0 : ($("pane").offsetWidth + 10) / 2);
const fitMargin = () => ({ ...margin(), shift: paneShift() });

/** Balls that hold everything in the view. */
function everything() {
  if (s.view.kind === "sky" && s.galaxies.length) return s.galaxies.map((g) => ({ c: at(s, g.core), r: g.radius }));
  return Array.from({ length: s.n }, (_, i) => ({ c: at(s, i), r: 6 }));
}
function all() {
  level = { kind: "all" };
  camera.fly(() => camera.fitting(everything(), fitMargin()));
  crumbs();
  wake();
}

/** The galaxy a star belongs to, or -1. */
function galaxyOf(i) {
  for (let k = i; k >= 0; k = s.parent[k]) if (s.kind[k] === PROJECT) return k;
  const rank = s.project[i];
  return rank >= 0 ? (s.index.get(s.projects[rank]?.id) ?? -1) : -1;
}
/** Flies to a galaxy, or to a star and then travels with it. */
function flyTo(i) {
  const id = s.id[i];
  const now = () => s.index.get(id) ?? i;
  if (s.kind[i] === PROJECT) {
    level = { kind: "galaxy", id };
    const galaxy = s.galaxies.find((g) => g.core === i);
    const radius = galaxy?.radius ?? 90;
    camera.fly(() => ({ ...camera.fitting([{ c: at(s, now()), r: radius * 1.04 }], fitMargin()), target: at(s, now()) }), () => at(s, now()));
  } else {
    level = { kind: "star", id };
    // The system: what circles it, or what it circles.
    const centre = s.kind[i] === SESSION || s.kind[i] === GROUP ? i : s.parent[i] >= 0 && s.kind[s.parent[i]] !== PROJECT ? s.parent[i] : i;
    let reach = 9;
    for (let k = 0; k < s.n; k++) if (s.parent[k] === centre) reach = Math.max(reach, s.orbit[k * 6]);
    if (centre !== i) reach *= 1.5;
    const dist = Math.min(520, Math.max(95, (reach * camera.focal()) / (innerHeight * 0.3)));
    camera.fly(() => ({ target: at(s, now()), dist }), () => at(s, now()));
  }
  camera.touched = true;
  crumbs();
}

/** Which stars are shown, and which are lit while the rest dim. */
function restate() {
  s.lit.fill(0);
  for (let i = 0; i < s.n; i++) s.visible[i] = legend.isOff(s.kind[i]) ? 0 : 1;
  if (s.hover >= 0) {
    s.lit[s.hover] = 1;
    for (const i of s.near(s.hover)) s.lit[i] = 1;
  } else if (s.matches) {
    for (const id of s.matches) if (s.index.has(id)) s.lit[s.index.get(id)] = 1;
  }
  dirty.state = true;
  wake();
}

/** Takes a new picture from the app. What was on screen glides to where it now belongs. */
function take(picture) {
  const before = new Map(s.id.map((id, i) => [id, at(s, i)]));
  const moved = JSON.stringify(picture.view) !== JSON.stringify(s.view);
  const first = s.n === 0;
  const hovered = s.id[s.hover];
  const nodes = picture.nodes;
  s.view = picture.view;
  s.version = picture.version;
  s.n = nodes.length;
  s.id = nodes.map((n) => n[0]);
  s.label = nodes.map((n) => n[1]);
  s.kind = Uint8Array.from(nodes, (n) => n[2]);
  s.weight = Float32Array.from(nodes, (n) => n[3]);
  s.project = Int32Array.from(nodes, (n) => n[4]);
  s.parent = Int32Array.from(nodes, (n) => n[5]);
  s.orbit = new Float32Array(s.n * 6);
  nodes.forEach((n, i) => s.orbit.set(n.slice(6, 12), i * 6));
  s.links = picture.links;
  s.projects = picture.projects;
  // The projects of these days keep their names from afar, however small.
  s.recent = new Set([...s.projects].sort((a, b) => (a.last < b.last ? 1 : -1)).slice(0, 5).map((p) => p.id));
  s.galaxies = picture.galaxies.map(([core, radius, arms, speed, tilt, lean]) => ({ core, radius, arms, speed, tilt, lean }));
  s.index = new Map(s.id.map((id, i) => [id, i]));
  s.adjacent = Array.from({ length: s.n }, () => []);
  for (let k = 0; k < s.links.length; k += 2) {
    s.adjacent[s.links[k]].push(s.links[k + 1]);
    s.adjacent[s.links[k + 1]].push(s.links[k]);
  }
  s.depthOrder = orderByDepth(s.parent);
  s.crowd = crowding(s.parent, s.kind, SESSION, PART);
  s.pos = new Float32Array(s.n * 3);
  s.offset = new Float32Array(s.n * 3);
  s.glide = 0;
  s.visible = new Uint8Array(s.n);
  s.lit = new Uint8Array(s.n);
  // Names are tried in this order: projects, then tasks, topics, sessions, the rest.
  const rank = (i) => (s.kind[i] === PROJECT ? 0 : isTask(s.kind[i]) ? 1 : s.kind[i] === TOPIC || s.kind[i] === GROUP ? 2 : s.kind[i] === SESSION ? 3 : 4);
  s.order = [...s.id.keys()].sort((a, b) => rank(a) - rank(b) || radiusOf(s.kind[b], s.weight[b]) - radiusOf(s.kind[a], s.weight[a]) || s.weight[b] - s.weight[a] || b - a);
  s.hover = s.index.get(hovered) ?? -1;
  s.selected = s.index.get(pane.id) ?? -1;
  placeAll(s, clock.t);

  if (!first) {
    let glides = false;
    for (let i = 0; i < s.n; i++) {
      const old = before.get(s.id[i]);
      if (!old) continue;
      const gap = [0, 1, 2].map((k) => old[k] - s.pos[i * 3 + k]);
      if (Math.hypot(...gap) > 0.5 && !reduced.matches) {
        s.offset.set(gap, i * 3);
        glides = true;
      }
    }
    if (glides) {
      s.glide = 1;
      s.glideFrom = performance.now();
    }
    if (!moved) {
      const born = s.id.filter((id, i) => !before.has(id) && (id.startsWith("m:") || s.kind[i] === PROJECT));
      if (born.length < 80) born.forEach((id) => s.born.set(id, performance.now()));
      const gone = [...before].filter(([id]) => !s.index.has(id));
      if (gone.length < 80) s.ghosts.push(...gone.map(([, place]) => ({ at: place, since: performance.now() })));
    }
  }
  return { moved, first };
}

async function load() {
  if (loading) {
    again = true;
    return;
  }
  loading = true;
  try {
    const picture = await invoke("graph");
    if (picture.status) s.status = picture.status;
    if (picture.version) {
      const { moved, first } = take(picture);
      gl.graph(s);
      legend.count(s.kind);
      restate();
      if (first) {
        Object.assign(camera, camera.fitting(everything(), fitMargin()));
      } else if (moved) {
        level = { kind: "all" };
        camera.follow = null;
        const back = s.view.kind === "sky" && skyWas;
        if (back) {
          camera.fly(() => ({ target: back.target, dist: back.dist }));
          [camera.yaw, camera.pitch] = [back.yaw, back.pitch];
          if (back.level.id && s.index.has(back.level.id)) flyTo(s.index.get(back.level.id));
          skyWas = null;
        } else {
          s.glide = 0;
          all();
        }
      } else if (level.id && !s.index.has(level.id)) {
        all();
      }
      crumbs();
      if (pane.id) pane.open(pane.id);
    }
  } catch (error) {
    console.error(error);
  }
  loading = false;
  tell();
  if (again) {
    again = false;
    load();
  }
  wake();
}

/** The status line, and the words shown when there is nothing to draw. */
function tell() {
  const status = s.status;
  if (!status) return;
  const problem = status.state === "missing" ? "No memory found" : status.state === "unreadable" ? "The memory cannot be read just now"
    : status.state === "ok" && !status.service ? "The memory service is not running, so nothing new is being remembered" : "";
  const line = $("status");
  line.textContent = problem || (status.state === "starting" ? "Reading your memory…" : `Live${status.last ? ` · last memory ${ago(status.last)}` : ""}`);
  line.classList.toggle("problem", Boolean(problem));
  const empty = $("empty");
  empty.hidden = s.n > 0 || status.state === "starting";
  if (!empty.hidden) {
    empty.textContent = status.state === "missing" ? `No memory found at ${status.path}. It appears here as soon as harness-mem writes one.`
      : status.state === "unreadable" ? `The memory at ${status.path} cannot be read. It is tried again every second.`
      : "The memory is empty so far.";
  }
}

/** The breadcrumb: the view, then how far one has flown in. */
function crumbs() {
  const nav = $("crumbs");
  nav.hidden = s.view.kind === "sky" && level.kind === "all";
  if (nav.hidden) return;
  const sep = () => element("span", { className: "sep" }, "›");
  const step = (label, go) => (go ? element("button", { onclick: go }, label) : element("span", { className: "here" }, label));
  const short = (text) => (text.length > 34 ? `${text.slice(0, 33)}…` : text);
  const home = s.view.kind === "sky" ? () => (closePane(), all()) : () => show({ kind: "sky" });
  const parts = [step("Whole sky", home)];
  if (s.view.kind === "project") parts.push(sep(), step(s.view.name, level.kind === "all" ? null : all));
  if (s.view.kind === "local") {
    const { id, depth } = s.view;
    parts.push(sep(), step(`Around “${short(s.label[s.index.get(id)] ?? "")}”`, level.kind === "all" ? null : all),
      element("div", { className: "segment", role: "group", "aria-label": "Steps" },
        ...[1, 2, 3].map((d) => element("button", { "aria-pressed": String(d === depth), onclick: () => show({ kind: "local", id, depth: d }) }, String(d)))));
  }
  const i = level.id === undefined ? -1 : (s.index.get(level.id) ?? -1);
  if (i >= 0) {
    const galaxy = galaxyOf(i);
    if (level.kind === "star" && galaxy >= 0 && s.view.kind === "sky") parts.push(sep(), step(s.label[galaxy], () => (closePane(), flyTo(galaxy))));
    parts.push(sep(), step(short(s.label[i])));
  }
  nav.replaceChildren(...parts);
}

const history = [];
async function show(view, remember = true) {
  if (JSON.stringify(view) === JSON.stringify(s.view)) return;
  const from = s.view;
  if (s.view.kind === "sky") skyWas = { target: [...camera.target], dist: camera.dist, yaw: camera.yaw, pitch: camera.pitch, level };
  search.clear();
  s.hover = -1;
  camera.touched = true;
  try {
    await invoke("view", { view });
    const asked = opening;
    closePane();
    opening = asked;
    if (view.kind === "sky") history.length = 0;
    else if (remember) history.push(from);
    await load();
  } catch (error) {
    $("status").textContent = String(error);
  }
}
/** From wherever one is, to all galaxies. */
function wholeSky() {
  closePane();
  if (s.view.kind === "sky") return all();
  skyWas = null;
  show({ kind: "sky" });
}
const back = () => s.view.kind !== "sky" && show(history.pop() ?? { kind: "sky" }, false);

function select(id) {
  s.selected = s.index.get(id) ?? -1;
  wake();
}
/** Selects a star: the pane opens and the camera flies in. */
let opening = 0;
async function open(id) {
  const mine = ++opening;
  if (!s.index.has(id) && s.view.kind !== "sky") await show({ kind: "sky" });
  // Another star may have been chosen, or the pane closed, while this one was read.
  if (mine !== opening || !(await pane.open(id)) || mine !== opening) return;
  document.body.classList.add("reading");
  select(id);
  if (s.selected >= 0) flyTo(s.selected);
  wake();
}
function closePane() {
  opening++;
  pane.close();
  document.body.classList.remove("reading");
  select(null);
}
/** Out one level: star, galaxy, whole sky, and then out of the view. */
function escape() {
  if (search.active) return search.clear();
  const open = !$("pane").hidden;
  const i = level.id === undefined ? -1 : (s.index.get(level.id) ?? -1);
  closePane();
  if (level.kind === "star" && i >= 0) {
    const galaxy = galaxyOf(i);
    if (galaxy >= 0 && s.view.kind === "sky") return flyTo(galaxy);
    return all();
  }
  if (level.kind === "galaxy") return all();
  if (!open) back();
}

const pane = createPane($("pane"), { invoke, open, close: closePane, show });
const legend = createLegend({
  changed: restate,
  colouring: (byProject) => {
    s.byProject = byProject;
    gl.colours(s);
    wake();
  },
});
const search = createSearch({
  invoke,
  projects: () => s.projects,
  choose: open,
  matched: (ids) => {
    s.matches = ids;
    restate();
  },
});

/** A galaxy being carried: its core follows the pointer, and takes the rest along. */
let carried = null;
function carry(id, dx, dy) {
  const i = s.index.get(id);
  if (i === undefined) return;
  const [, , depth] = camera.projector()(...at(s, i));
  const { right, up } = camera.basis(), k = depth / camera.focal();
  for (let c = 0; c < 3; c++) s.orbit[i * 6 + c] += right[c] * dx * k - up[c] * dy * k;
  camera.follow = null;
  gl.moved(s, i);
  carried = id;
}
function drop(id) {
  const i = s.index.get(id);
  if (carried !== id || i === undefined) return;
  carried = null;
  const [x, y, z] = s.orbit.subarray(i * 6, i * 6 + 3);
  invoke("move_project", { name: s.label[i], x, y, z }).catch(console.error);
}

function pause() {
  clock.paused = !clock.paused;
  const button = $("pause");
  button.setAttribute("aria-pressed", String(clock.paused));
  button.textContent = clock.paused ? "▶" : "❚❚";
  button.title = clock.paused ? "Start the sky (Space)" : "Pause the sky (Space)";
  wake();
}

createInput($("sky"), s, camera, labels, {
  open,
  show,
  back,
  frame: () => (closePane(), all()),
  wholeSky,
  escape,
  pause,
  carry,
  drop,
  search: () => search.focus(),
  moved: () => {
    busy = performance.now();
    wake();
  },
  zoom: (factor) => {
    camera.zoom(factor);
    wake();
  },
  hover: (i) => {
    busy = performance.now();
    $("sky").classList.toggle("on-star", i >= 0);
    if (i !== s.hover) {
      s.hover = i;
      restate();
    }
    wake();
  },
});

// Full rate while something is done, gently while only the sky turns, not at all when hidden.
let frameAsked = false, timer = 0, then = performance.now();
function wake() {
  clearTimeout(timer);
  timer = 0;
  if (!frameAsked && !document.hidden) {
    frameAsked = true;
    requestAnimationFrame(tick);
  }
}
function tick(now) {
  frameAsked = false;
  // After a rest only a small step is taken, so that nothing leaps.
  const dt = Math.min(0.12, Math.max(0, (now - then) / 1000));
  then = now;
  // Pointing at a star brings the sky to a gentle stop.
  const rate = clock.paused || reduced.matches || s.hover >= 0 ? 0 : 1;
  clock.rate += (rate - clock.rate) * (1 - Math.exp(-dt * 8));
  if (Math.abs(rate - clock.rate) < 0.01) clock.rate = rate;
  clock.t += dt * clock.rate;
  const turning = !camera.touched && s.view.kind === "sky" && !clock.paused && !reduced.matches && s.hover < 0;
  if (turning) camera.yaw += dt * 0.012 * clock.rate;

  let moving = false;
  if (s.glide) {
    const u = Math.min(1, (now - s.glideFrom) / GLIDE_MS);
    s.glide = Math.pow(1 - u, 3);
    moving = true;
  }
  if (s.n) placeAll(s, clock.t);
  // Until it is touched, the first view stays framed as it turns.
  if (turning && !camera.flight && s.n && level.kind === "all") {
    const goal = camera.fitting(everything(), fitMargin()), k = 1 - Math.exp(-dt * 1.5);
    camera.target = camera.target.map((v, i) => v + (goal.target[i] - v) * k);
    camera.dist += (goal.dist - camera.dist) * k;
  }
  moving = camera.tick(dt, paneShift()) || moving;
  const dim = s.hover >= 0 || s.matches ? 1 : 0;
  if (s.dim !== dim) {
    s.dim = reduced.matches ? dim : dim > s.dim ? Math.min(dim, s.dim + dt / 0.12) : Math.max(dim, s.dim - dt / 0.12);
    moving = true;
  }
  if (s.n && dirty.state) {
    gl.state(s.visible, s.lit, s.hover);
    dirty.state = false;
  }
  gl.draw({ camera, time: clock.t, glide: s.glide, dim: s.dim });
  moving = labels.draw(s, camera, dt, now) || moving;

  const running = clock.rate > 0;
  if (moving || now - busy < 250 || clock.rate !== rate) wake();
  // Travelling with a star or the slow turning: thirty times a second is plenty.
  else if (running && !document.hidden) timer = setTimeout(wake, document.hasFocus() ? 25 : 92);
}

addEventListener("resize", () => {
  if (level.kind === "all") Object.assign(camera, camera.fitting(everything(), fitMargin()));
  wake();
});
addEventListener("focus", wake);
document.addEventListener("visibilitychange", wake);
reduced.addEventListener("change", wake);
setInterval(tell, 30000);

listen("changed", (e) => e.payload !== s.version && load());
listen("status", (e) => {
  s.status = e.payload;
  tell();
});
// The words behind a star may change, or be hidden, though the sky looks the same.
listen("read", () => {
  if (pane.id) pane.open(pane.id);
  search.refresh();
});
load();
wake();

// A handle for trying the window from outside (the `drive` feature).
window.brain = { frame: () => tick(performance.now()), s, clock, camera, gl, open, show, all, flyTo, escape, pause, restate, pane, search, invoke, wake, level: () => level };
