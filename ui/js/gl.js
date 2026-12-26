// The picture itself: far stars, galaxy discs, dust, lines and stars.
import { farStars, dustFor } from "./dust.js";
import { PROJECT, colourOf, projectColour, radiusOf, rgb, shineOf } from "./kinds.js";
import { WOBBLE } from "./space.js";

const WIDE = 1024;
const HEAD = `#version 300 es
precision highp float;
precision highp sampler2D;
uniform vec3 uRight, uUp, uBack, uTarget;
uniform float uDist, uFocal, uTime;
uniform vec2 uView, uCentre;
// w is the depth, so that what is behind the camera is cut off.
vec4 project(vec3 p) {
  vec3 d = p - uTarget;
  vec3 v = vec3(dot(d, uRight), dot(d, uUp), dot(d, uBack));
  float depth = uDist - v.z;
  vec2 ndc = vec2(uCentre.x / uView.x * 2.0 - 1.0, 1.0 - uCentre.y / uView.y * 2.0);
  return vec4(ndc * depth + 2.0 * uFocal * v.xy / uView, 0.0, depth);
}
vec3 around(float radius, float angle, float height, float speed, float tilt, float lean) {
  float at = angle + speed * uTime;
  vec3 v = vec3(radius * cos(at), height + ${WOBBLE} * sin(uTime * 0.4 + angle * 7.0), radius * sin(at));
  vec3 u = vec3(cos(lean), 0.0, sin(lean));
  return v * cos(tilt) + cross(u, v) * sin(tilt) + u * dot(u, v) * (1.0 - cos(tilt));
}
`;
// Three texels a star: parent and orbit, speed and tilt, glide and crowding.
const PLACE = `
uniform sampler2D uData, uState;
uniform float uGlide;
vec4 data(int i, int k) { return texelFetch(uData, ivec2((i % ${WIDE}) * 3 + k, i / ${WIDE}), 0); }
vec4 state(int i) { return texelFetch(uState, ivec2(i % ${WIDE}, i / ${WIDE}), 0); }
vec3 place(int i) {
  vec3 p = data(i, 2).xyz * uGlide;
  for (int depth = 0; depth < 4; depth++) {
    vec4 a = data(i, 0), b = data(i, 1);
    if (a.x < 0.0) return p + a.yzw;
    p += around(a.y, a.z, a.w, b.x, b.y, b.z);
    i = int(a.x);
  }
  return p;
}
`;

const STAR_VS = `${HEAD}${PLACE}
layout(location = 0) in vec2 corner;
layout(location = 1) in float index;
layout(location = 2) in vec3 colour;
layout(location = 3) in vec3 form; // radius, 0 star / 1 project / 2 bulge, shine
uniform float uDim;
out vec2 vAt;
out vec3 vColour;
out float vShine, vForm, vExtent, vFocus;
void main() {
  int i = int(index);
  vec4 s = state(i);
  vec4 clip = project(place(i));
  float near = uFocal / max(clip.w, 1.0);
  float core, extent;
  if (form.y > 1.5) { core = form.x * near; extent = 1.0; }
  else if (form.y > 0.5) { core = clamp(form.x * 0.72 * pow(near, 0.6), 2.2, 17.0); extent = 5.5; }
  else { core = clamp(form.x * 0.56 * pow(near, 0.85), 0.55, 4.0 + form.x * 1.2); extent = 4.0; }
  // What is farther away is dimmer.
  float fog = clamp(pow(uDist / max(clip.w, 1.0), 1.1), 0.42, 1.15);
  float lit = s.g > 0.5 ? 1.35 : 0.13;
  // What is looked for grows as the rest dims, or it would be lost among galaxies.
  if (form.y < 0.5) core = mix(core, max(core * 1.5, 2.4), uDim * s.g);
  // From afar thousands of stars add up: each gives less.
  float far = form.y > 0.5 ? 1.0 : mix(0.36, 1.0, smoothstep(0.35, 2.2, near));
  // So do those in a crowd, until one is near enough to tell them apart.
  far *= mix(data(i, 2).w, 1.0, form.y > 0.5 ? 1.0 : smoothstep(1.2, 5.0, near));
  vShine = form.z * fog * far * mix(1.0, lit, uDim) * s.r;
  vFocus = form.y > 1.5 ? 0.0 : s.b;
  vColour = colour;
  vForm = form.y;
  vExtent = extent;
  vAt = corner * extent;
  clip.xy += corner * extent * core * vec2(2.0, -2.0) / uView * clip.w;
  gl_Position = s.r > 0.5 && clip.w > 2.0 ? clip : vec4(2.0, 2.0, 0.0, 1.0);
}`;

const STAR_FS = `#version 300 es
precision mediump float;
in vec2 vAt;
in vec3 vColour;
in float vShine, vForm, vExtent, vFocus;
out vec4 colour;
void main() {
  float d = length(vAt);
  if (vForm > 1.5) {
    colour = vec4(vColour * exp(-d * d * 4.5) * (1.0 - smoothstep(0.7, 1.0, d)) * vShine, 1.0);
    return;
  }
  bool big = vForm > 0.5;
  float core = 1.0 - smoothstep(0.65, 1.2, d);
  float halo = big ? exp(-d * 0.95) * 0.6 : exp(-d * d * 0.45) * 0.26;
  halo *= 1.0 - smoothstep(vExtent * 0.6, vExtent, d);
  vec3 heart = vec3(1.0) * (1.0 - smoothstep(0.0, 0.9, d)) * (big ? 0.55 : 0.2);
  vec3 ring = vColour * vFocus * exp(-pow(d - 2.2, 2.0) * 6.0) * 0.8;
  colour = vec4((vColour * (core + halo) + heart * core + ring) * vShine, 1.0);
}`;

const LINE_VS = `${HEAD}${PLACE}
layout(location = 1) in vec2 ends;
layout(location = 2) in vec3 colourA;
layout(location = 3) in vec3 colourB;
uniform float uDim, uAlpha;
out vec4 vColour;
void main() {
  int a = int(ends.x), b = int(ends.y);
  vec3 from = place(a), to = place(b);
  vec4 p = project(from), q = project(to);
  vec4 here = gl_VertexID == 0 ? p : q;
  vec4 sa = state(a), sb = state(b);
  // Long lines fade, or those between galaxies would veil the sky; so do far ones.
  float alpha = uAlpha * clamp(60.0 / max(distance(from, to), 1.0), 0.07, 1.0) * clamp(uDist / max(here.w, 1.0), 0.3, 1.2);
  float focus = max(sa.b, sb.b);
  float lit = focus > 0.5 ? 7.0 : (sa.g > 0.5 && sb.g > 0.5 ? 1.6 : 0.2);
  alpha = (focus > 0.5 ? max(alpha, 0.08 * uDim) : alpha) * mix(1.0, lit, uDim) * sa.r * sb.r;
  vColour = vec4(gl_VertexID == 0 ? colourA : colourB, min(alpha, 0.7));
  gl_Position = here;
}`;

const LINE_FS = `#version 300 es
precision mediump float;
in vec4 vColour;
out vec4 colour;
void main() { colour = vec4(vColour.rgb * vColour.a, vColour.a); }`;

// The soft light of a disc, with its arms.
const DISC_VS = `${HEAD}${PLACE}
layout(location = 0) in vec2 corner;
layout(location = 1) in vec4 galaxy; // core, radius, arms, speed
layout(location = 2) in vec3 lie; // tilt, lean, strength
out vec2 vAt;
out vec4 vGalaxy;
out float vStrength;
void main() {
  vec2 at = corner * galaxy.y * 1.18;
  vec3 v = vec3(at.x, 0.0, at.y);
  vec3 u = vec3(cos(lie.y), 0.0, sin(lie.y));
  v = v * cos(lie.x) + cross(u, v) * sin(lie.x) + u * dot(u, v) * (1.0 - cos(lie.x));
  vAt = at;
  vGalaxy = galaxy;
  vStrength = lie.z;
  gl_Position = project(place(int(galaxy.x)) + v);
}`;

const DISC_FS = `#version 300 es
precision highp float;
in vec2 vAt;
in vec4 vGalaxy;
in float vStrength;
uniform float uTime, uDim;
out vec4 colour;
void main() {
  float R = vGalaxy.y, arms = vGalaxy.z, r = length(vAt), k = r / R;
  if (k > 1.18) discard;
  float light = exp(-k * k * 2.6) * 0.55;
  if (arms > 0.5) {
    float turned = atan(vAt.y, vAt.x) - vGalaxy.w * uTime + sign(vGalaxy.w) * 2.6 * log(max(r, 4.0) / 16.0);
    float arm = pow(0.5 + 0.5 * cos(arms * turned), 3.0);
    light = light * 0.45 + arm * exp(-k * k * 1.7) * smoothstep(0.05, 0.3, k) * 0.95;
  }
  light *= 1.0 - smoothstep(0.85, 1.18, k);
  vec3 warm = vec3(0.62, 0.45, 0.34), cool = vec3(0.24, 0.30, 0.62);
  float grain = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
  colour = vec4((mix(warm, cool, smoothstep(0.0, 0.55, k)) * light * vStrength + (grain - 0.5) / 340.0 * step(0.02, light)) * (1.0 - 0.7 * uDim), 1.0);
}`;

const DUST_VS = `${HEAD}${PLACE}
layout(location = 1) in vec4 mote; // core, radius, angle, height
layout(location = 2) in vec4 turn; // speed, tilt, lean, shade
uniform float uDim, uDpr;
out vec3 vColour;
void main() {
  vec4 clip = project(place(int(mote.x)) + around(mote.y, mote.z, mote.w, turn.x, turn.y, turn.z));
  float near = uFocal / max(clip.w, 1.0);
  // Always smaller and dimmer than any real star.
  gl_PointSize = clamp(pow(near, 0.5) * (1.1 + turn.w), 1.2, 1.9) * uDpr;
  vColour = mix(vec3(0.55, 0.62, 1.0), vec3(1.0, 0.86, 0.72), step(0.8, turn.w))
    * (0.34 + 0.34 * turn.w) * clamp(uDist / max(clip.w, 1.0), 0.4, 1.1) * (1.0 - 0.8 * uDim);
  gl_Position = clip;
}`;

const POINT_FS = `#version 300 es
precision mediump float;
in vec3 vColour;
out vec4 colour;
void main() {
  float d = length(gl_PointCoord - 0.5) * 2.0;
  colour = vec4(vColour * (1.0 - smoothstep(0.35, 1.0, d)), 1.0);
}`;

const FAR_VS = `${HEAD}
layout(location = 1) in vec4 star; // direction, brightness
uniform float uDpr;
out vec3 vColour;
void main() {
  vec3 v = vec3(dot(star.xyz, uRight), dot(star.xyz, uUp), dot(star.xyz, uBack));
  gl_PointSize = (0.9 + star.w * 1.3) * uDpr;
  vColour = vec3(0.62, 0.7, 1.0) * (0.13 + 0.45 * star.w);
  gl_Position = v.z < -0.2 ? vec4(2.2 * v.xy / -v.z * vec2(uView.y / uView.x, 1.0), 0.0, 1.0) : vec4(2.0, 2.0, 0.0, 1.0);
}`;

const HAZE_VS = `#version 300 es
void main() { gl_Position = vec4(vec2(gl_VertexID == 1 ? 3.0 : -1.0, gl_VertexID == 2 ? 3.0 : -1.0), 0.0, 1.0); }`;

const HAZE_FS = `#version 300 es
precision highp float;
uniform vec2 uSize, uShift;
out vec4 colour;
float cloud(vec2 p, vec2 at, vec2 spread) { vec2 d = (p - at) / spread; return exp(-dot(d, d)); }
void main() {
  vec2 p = gl_FragCoord.xy / uSize + uShift;
  vec3 c = vec3(0.0196, 0.0275, 0.051);
  c += vec3(0.022, 0.028, 0.085) * cloud(p, vec2(0.38, 0.62), vec2(0.42, 0.34));
  c += vec3(0.040, 0.018, 0.064) * cloud(p, vec2(0.70, 0.38), vec2(0.34, 0.30));
  c += vec3(0.006, 0.022, 0.038) * cloud(p, vec2(0.22, 0.20), vec2(0.30, 0.26));
  float grain = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
  colour = vec4(c + (grain - 0.5) / 255.0, 1.0);
}`;

export function createRenderer(canvas) {
  const gl = canvas.getContext("webgl2", { alpha: false, antialias: true, powerPreference: "low-power" });
  const program = (vs, fs, feedback) => {
    const p = gl.createProgram();
    for (const [type, source] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, source);
      gl.compileShader(shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader));
      gl.attachShader(p, shader);
    }
    if (feedback) gl.transformFeedbackVaryings(p, feedback, gl.INTERLEAVED_ATTRIBS);
    gl.linkProgram(p);
    const uniforms = {};
    for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i++) {
      const { name } = gl.getActiveUniform(p, i);
      uniforms[name] = gl.getUniformLocation(p, name);
    }
    return { p, uniforms };
  };
  const stars = program(STAR_VS, STAR_FS), lines = program(LINE_VS, LINE_FS), discs = program(DISC_VS, DISC_FS);
  const dust = program(DUST_VS, POINT_FS), far = program(FAR_VS, POINT_FS), haze = program(HAZE_VS, HAZE_FS);

  const texture = (unit) => {
    const t = gl.createTexture();
    gl.activeTexture(gl.TEXTURE0 + unit);
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, gl.NEAREST);
    return t;
  };
  const dataTexture = texture(0), stateTexture = texture(1);

  /** A vertex array from [location, size, buffer data, divisor, stride, offset] entries. */
  const array = (entries, into) => {
    const vao = into?.vao ?? gl.createVertexArray();
    const buffers = into?.buffers ?? entries.map(() => gl.createBuffer());
    gl.bindVertexArray(vao);
    entries.forEach(([at, size, data, divisor, stride = 0, offset = 0], i) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, buffers[i]);
      gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, size, gl.FLOAT, false, stride, offset);
      gl.vertexAttribDivisor(at, divisor);
    });
    return { vao, buffers };
  };

  const corners = new Float32Array([-1, -1, 1, -1, -1, 1, 1, 1]);
  const sky = farStars();
  const farArray = array([[1, 4, sky, 0]]);
  let starArray, lineArray, discArray, dustArray;
  let count = 0, instances = 0, lineCount = 0, discCount = 0, dustCount = 0, rows = 1, data, state;

  const upload = () => {
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, dataTexture);
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, WIDE * 3, rows, gl.RGBA, gl.FLOAT, data);
  };
  const fill = (s, i) => {
    const o = i * 6, p = s.parent[i];
    data.set([p, s.orbit[o], s.orbit[o + 1], s.orbit[o + 2], s.orbit[o + 3], s.orbit[o + 4], s.orbit[o + 5], 0,
      s.offset[i * 3], s.offset[i * 3 + 1], s.offset[i * 3 + 2], s.crowd[i]], i * 12);
  };
  const uniforms = (program, view) => {
    const u = program.uniforms;
    gl.useProgram(program.p);
    const { camera } = view;
    const { right, up, back } = camera.basis();
    gl.uniform3fv(u.uRight, right);
    gl.uniform3fv(u.uUp, up);
    gl.uniform3fv(u.uBack, back);
    gl.uniform3fv(u.uTarget, camera.target);
    gl.uniform1f(u.uDist, camera.dist);
    gl.uniform1f(u.uFocal, camera.focal());
    gl.uniform2fv(u.uCentre, camera.centre());
    gl.uniform2f(u.uView, canvas.clientWidth, canvas.clientHeight);
    gl.uniform1f(u.uTime, view.time);
    gl.uniform1i(u.uData, 0);
    gl.uniform1i(u.uState, 1);
    gl.uniform1f(u.uGlide, view.glide);
    gl.uniform1f(u.uDim, view.dim);
    gl.uniform1f(u.uDpr, window.devicePixelRatio || 1);
    return u;
  };

  return {
    /** New set of stars, lines and galaxies. */
    graph(s) {
      count = s.n;
      lineCount = s.links.length / 2;
      rows = Math.max(1, Math.ceil(count / WIDE));
      data = new Float32Array(WIDE * 3 * rows * 4);
      state = new Uint8Array(WIDE * rows * 4);
      for (let i = 0; i < count; i++) fill(s, i);
      gl.activeTexture(gl.TEXTURE0);
      gl.bindTexture(gl.TEXTURE_2D, dataTexture);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, WIDE * 3, rows, 0, gl.RGBA, gl.FLOAT, data);
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, stateTexture);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, WIDE, rows, 0, gl.RGBA, gl.UNSIGNED_BYTE, state);
      const motes = dustFor(s.galaxies);
      dustCount = motes.length / 8;
      dustArray = array([[1, 4, motes, 0, 32, 0], [2, 4, motes, 0, 32, 16]], dustArray);
      discCount = s.galaxies.length;
      const galaxy = new Float32Array(discCount * 4), lie = new Float32Array(discCount * 3);
      s.galaxies.forEach((g, i) => {
        galaxy.set([g.core, g.radius, g.arms, g.speed], i * 4);
        // Small systems keep only a breath of light.
        lie.set([g.tilt, g.lean, g.arms ? 0.44 : 0.18], i * 3);
      });
      discArray = array([[0, 2, corners, 0], [1, 4, galaxy, 1], [2, 3, lie, 1]], discArray);
      this.colours(s);
    },
    /** Colours and sizes; again when the colouring changes. */
    colours(s) {
      const stars = s.n + s.galaxies.length;
      const colour = new Float32Array(stars * 3), form = new Float32Array(stars * 3), index = new Float32Array(stars);
      const own = (i) => rgb(s.byProject ? projectColour(s.project[i]) : colourOf(s.kind[i]));
      // The soft bulge of light at each core goes first, under the stars.
      s.galaxies.forEach((g, i) => {
        index[i] = g.core;
        colour.set(own(g.core), i * 3);
        form.set([Math.max(14, g.radius * 0.3), 2, g.arms ? 0.3 : 0.14], i * 3);
      });
      for (let i = 0; i < s.n; i++) {
        const at = s.galaxies.length + i, kind = s.kind[i];
        index[at] = i;
        colour.set(own(i), at * 3);
        form.set([radiusOf(kind, s.weight[i]), kind === PROJECT ? 1 : 0, shineOf(kind)], at * 3);
      }
      instances = stars;
      starArray = array([[0, 2, corners, 0], [1, 1, index, 1], [2, 3, colour, 1], [3, 3, form, 1]], starArray);
      const ends = new Float32Array(s.links), a = new Float32Array(lineCount * 3), b = new Float32Array(lineCount * 3);
      for (let i = 0; i < lineCount; i++) {
        a.set(own(s.links[i * 2]), i * 3);
        b.set(own(s.links[i * 2 + 1]), i * 3);
      }
      lineArray = array([[1, 2, ends, 1], [2, 3, a, 1], [3, 3, b, 1]], lineArray);
    },
    /** One star's orbit changed (a galaxy being carried). */
    moved(s, i) {
      fill(s, i);
      upload();
    },
    state(visible, lit, focus) {
      for (let i = 0; i < count; i++) {
        state[i * 4] = visible[i] * 255;
        state[i * 4 + 1] = lit[i] * 255;
        state[i * 4 + 2] = focus === i ? 255 : 0;
      }
      gl.activeTexture(gl.TEXTURE1);
      gl.bindTexture(gl.TEXTURE_2D, stateTexture);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, WIDE, rows, gl.RGBA, gl.UNSIGNED_BYTE, state);
    },
    draw(view) {
      const dpr = window.devicePixelRatio || 1;
      const w = canvas.clientWidth, h = canvas.clientHeight;
      if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
        canvas.width = Math.round(w * dpr);
        canvas.height = Math.round(h * dpr);
      }
      gl.viewport(0, 0, canvas.width, canvas.height);
      gl.disable(gl.BLEND);
      gl.useProgram(haze.p);
      gl.bindVertexArray(null);
      gl.uniform2f(haze.uniforms.uSize, canvas.width, canvas.height);
      gl.uniform2f(haze.uniforms.uShift, Math.sin(view.camera.yaw) * 0.08, -view.camera.pitch * 0.05);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      uniforms(far, view);
      gl.bindVertexArray(farArray.vao);
      gl.drawArrays(gl.POINTS, 0, sky.length / 4);
      if (!count) return;
      uniforms(discs, view);
      gl.bindVertexArray(discArray.vao);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, discCount);
      if (dustCount) {
        uniforms(dust, view);
        gl.bindVertexArray(dustArray.vao);
        gl.drawArrays(gl.POINTS, 0, dustCount);
      }
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      const u = uniforms(lines, view);
      // Fewer lines, each may show more; a full sky keeps them very faint.
      gl.uniform1f(u.uAlpha, Math.min(0.4, Math.max(0.13, 24 / Math.sqrt(lineCount + 1))));
      gl.bindVertexArray(lineArray.vao);
      gl.drawArraysInstanced(gl.LINES, 0, 2, lineCount);
      gl.blendFunc(gl.ONE, gl.ONE);
      uniforms(stars, view);
      gl.bindVertexArray(starArray.vao);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, instances);
    },
    /** For the test that the shader and the page agree: every star's place as the GPU has it. */
    probe(view) {
      const vs = `${HEAD}${PLACE}
out vec3 vPlace;
void main() { vPlace = place(gl_VertexID); gl_Position = vec4(0.0); gl_PointSize = 1.0; }`;
      const fs = `#version 300 es
precision mediump float;
out vec4 colour;
void main() { colour = vec4(0.0); }`;
      const test = program(vs, fs, ["vPlace"]);
      const out = new Float32Array(count * 3);
      const buffer = gl.createBuffer();
      gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, buffer);
      gl.bufferData(gl.TRANSFORM_FEEDBACK_BUFFER, out.byteLength, gl.STREAM_READ);
      uniforms(test, view);
      gl.bindVertexArray(null);
      gl.bindBufferBase(gl.TRANSFORM_FEEDBACK_BUFFER, 0, buffer);
      gl.enable(gl.RASTERIZER_DISCARD);
      gl.beginTransformFeedback(gl.POINTS);
      gl.drawArrays(gl.POINTS, 0, count);
      gl.endTransformFeedback();
      gl.disable(gl.RASTERIZER_DISCARD);
      gl.bindBufferBase(gl.TRANSFORM_FEEDBACK_BUFFER, 0, null);
      gl.bindBuffer(gl.TRANSFORM_FEEDBACK_BUFFER, buffer);
      gl.getBufferSubData(gl.TRANSFORM_FEEDBACK_BUFFER, 0, out);
      gl.deleteBuffer(buffer);
      return out;
    },
  };
}
