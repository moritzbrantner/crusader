// The ground: the simulation's heightfield under eight blended materials, the country beyond
// it, the sea, and the grass, stones and grain that stand on it near the camera.
import * as T from "three";
import { library, noise, settings, wind } from "./surfaces.js";

// The simulation's ground kinds (sand, dry grass, grass, dirt, rock, beach, scree, field)
// to texture layers (sand, trail, scree, rock, drygrass, grass, field, beach).
const LAYER = [0, 4, 5, 1, 3, 7, 2, 6];

/** Exact heights: cells split along the same diagonal as the simulation's. */
export class Relief {
  constructor(field, heights) {
    Object.assign(this, {
      n: field.n,
      cell: field.cell,
      x0: field.origin[0],
      z0: field.origin[1],
      heights,
    });
    this.size = (this.n - 1) * this.cell;
  }
  at(i, j) {
    const m = this.n - 1;
    return this.heights[
      Math.max(0, Math.min(m, j)) * this.n + Math.max(0, Math.min(m, i))
    ];
  }
  height(x, z) {
    const m = this.n - 1 - 1e-4;
    const fx = Math.max(0, Math.min(m, (x - this.x0) / this.cell)),
      fz = Math.max(0, Math.min(m, (z - this.z0) / this.cell));
    const i = Math.floor(fx),
      j = Math.floor(fz),
      u = fx - i,
      w = fz - j;
    const b = this.at(i + 1, j),
      c = this.at(i, j + 1);
    if (u + w <= 1) {
      const a = this.at(i, j);
      return a + (b - a) * u + (c - a) * w;
    }
    const d = this.at(i + 1, j + 1);
    return d + (c - d) * (1 - u) + (b - d) * (1 - w);
  }
  /** Rise per metre along x and z. */
  slope(x, z, e = 1.5) {
    return [
      (this.height(x + e, z) - this.height(x - e, z)) / (2 * e),
      (this.height(x, z + e) - this.height(x, z - e)) / (2 * e),
    ];
  }
}

function dataTexture(data, w, h, format, type) {
  const t = new T.DataTexture(data, w, h, format, type);
  t.magFilter = t.minFilter = T.LinearFilter;
  t.needsUpdate = true;
  return t;
}

/** Layer weights, softened over a few metres, as two four-channel textures. */
function weights(kinds, n) {
  const w = [new Uint8Array(n * n * 4), new Uint8Array(n * n * 4)];
  const kernel = [1, 2, 1];
  for (let j = 0; j < n; j++)
    for (let i = 0; i < n; i++) {
      const sum = new Float32Array(8);
      for (let b = -1; b <= 1; b++)
        for (let a = -1; a <= 1; a++) {
          const y = Math.max(0, Math.min(n - 1, j + b)),
            x = Math.max(0, Math.min(n - 1, i + a));
          sum[LAYER[kinds[y * n + x]]] += (kernel[a + 1] * kernel[b + 1]) / 16;
        }
      for (let k = 0; k < 8; k++)
        w[k >> 2][(j * n + i) * 4 + (k & 3)] = Math.round(sum[k] * 255);
    }
  return w.map((d) => dataTexture(d, n, n, T.RGBAFormat, T.UnsignedByteType));
}

/**
 * What stands on the ground, painted over the field from above: red darkens (contact shade,
 * damp and soot), green keeps grass away, blue is trodden bare.
 */
function painted(relief, marks, field) {
  const size = 1024,
    c = document.createElement("canvas");
  c.width = c.height = size;
  const g = c.getContext("2d", { willReadFrequently: true });
  const k = size / relief.size;
  g.fillStyle = "#000";
  g.fillRect(0, 0, size, size);
  g.globalCompositeOperation = "lighter";
  const at = (x, z) => [(x - relief.x0) * k, (z - relief.z0) * k];
  for (const m of marks) {
    const [x, y] = at(m.x, m.z);
    g.save();
    g.translate(x, y);
    if (m.box) {
      g.rotate(-m.yaw);
      const [hx, hz] = m.box;
      for (const [grow, color] of [
        [1.5, `rgb(${m.shade * 0.32},0,${m.wear * 0.5})`],
        [0.75, `rgb(${m.shade * 0.34},0,${m.wear * 0.5})`],
        [0.3, `rgb(${m.shade * 0.34},255,0)`],
      ]) {
        g.fillStyle = color;
        const w = (hx + grow) * k,
          h = (hz + grow) * k;
        g.beginPath();
        g.roundRect(-w, -h, w * 2, h * 2, grow * k * 0.9);
        g.fill();
      }
    } else {
      const r = m.r * k;
      const fade = g.createRadialGradient(0, 0, 0, 0, 0, r);
      fade.addColorStop(0, `rgb(${m.shade},${m.clear ?? 0},${m.wear ?? 0})`);
      fade.addColorStop(
        0.55,
        `rgb(${m.shade * 0.62},${m.clear ?? 0},${(m.wear ?? 0) * 0.7})`,
      );
      fade.addColorStop(1, "rgb(0,0,0)");
      g.fillStyle = fade;
      g.fillRect(-r, -r, r * 2, r * 2);
    }
    g.restore();
  }
  // Roads: worn in the middle, clear of grass to their verges.
  g.lineCap = g.lineJoin = "round";
  if (!field.arena || field.roads.length)
    for (const road of field.roads)
      for (const [width, color] of [
        [6.4, "rgb(0,70,20)"],
        [4.6, "rgb(0,110,60)"],
        [2.8, "rgb(10,120,90)"],
      ]) {
        g.strokeStyle = color;
        g.lineWidth = width * k;
        g.beginPath();
        road.forEach(([x, z], i) => g[i ? "lineTo" : "moveTo"](...at(x, z)));
        g.stroke();
      }
  const t = new T.CanvasTexture(c);
  t.flipY = false;
  t.generateMipmaps = false;
  t.minFilter = T.LinearFilter;
  return t;
}

const splat = (count) => `
uniform mediump sampler2DArray groundColor, groundDetail;
uniform sampler2D weightA, weightB, paint, macro;
uniform vec4 frame; // origin x, z, 1 / size, samples
uniform vec3 meadow;
uniform float seaLevel, gScale[8];
varying vec3 vGround; varying vec3 vUp;
vec3 gNormal; float gRough;
struct Skin { vec4 color; vec3 normal; };
vec3 bend(vec4 d, vec3 n, vec3 t, vec3 b, float k) {
  vec2 q = (d.xy * 2. - 1.) * k;
  return n + t * q.x + b * q.y;
}
// One layer at its own scale, and again larger and turned: the seam of neither shows.
vec3 gDx, gDy;
Skin plane(float layer, vec2 p, vec2 px, vec2 py, vec3 n, vec3 t, vec3 b, float far, float k) {
  float s = gScale[int(layer)];
  const mat2 turn = mat2(.8, -.6, .6, .8);
  vec2 a = p * s, c = turn * p * s * .31 + .37;
  vec2 ax = px * s, ay = py * s, cx = turn * ax * .31, cy = turn * ay * .31;
  float m = clamp(mix(.32, .74, far) + (textureLod(macro, p * .043, 0.).b - .5) * .7, 0., 1.);
  vec4 c0 = textureGrad(groundColor, vec3(a, layer), ax, ay), c1 = textureGrad(groundColor, vec3(c, layer), cx, cy);
  vec4 d0 = textureGrad(groundDetail, vec3(a, layer), ax, ay), d1 = textureGrad(groundDetail, vec3(c, layer), cx, cy);
  Skin skin;
  skin.color = mix(c0, c1, m * .75);
  skin.normal = bend(mix(d0, d1, m * .6), n, t, b, k);
  return skin;
}
Skin layerAt(float layer, vec3 p, vec3 n, float far, float k) {
  Skin top = plane(layer, vec2(p.x, -p.z), vec2(gDx.x, -gDx.z), vec2(gDy.x, -gDy.z), n, vec3(1., 0., 0.), vec3(0., 0., -1.), far, k);
  float steep = smoothstep(.80, .60, n.y);
  if (steep < .01) return top;
  bool alongX = abs(n.x) > abs(n.z);
  // Blend the two upright projections softly across the corner between them.
  float w = smoothstep(.35, .65, abs(n.x) / (abs(n.x) + abs(n.z) + 1e-4));
  Skin side;
  Skin sx = plane(layer, vec2(p.z, p.y), gDx.zy, gDy.zy, n, vec3(0., 0., 1.), vec3(0., 1., 0.), far, k);
  Skin sz = plane(layer, vec2(p.x, p.y), gDx.xy, gDy.xy, n, vec3(1., 0., 0.), vec3(0., 1., 0.), far, k);
  side.color = mix(sz.color, sx.color, w);
  side.normal = mix(sz.normal, sx.normal, w);
  top.color = mix(top.color, side.color, steep);
  top.normal = mix(top.normal, side.normal, steep);
  return top;
}
vec3 ground(vec3 p, vec3 n, float dist) {
  gDx = dFdx(p); gDy = dFdy(p);
  vec4 big = texture(macro, p.xz * .0061), mid = texture(macro, p.xz * .031), small = texture(macro, p.xz * .19);
  // Ragged borders between kinds, not the simulation's two-metre cells.
  vec2 q = p.xz + (mid.xy - .5) * 5. + (small.zw - .5) * 1.6;
  vec2 uv = ((q - frame.xy) * frame.z * (frame.w - 1.) + .5) / frame.w;
  float w[8];
  vec4 a = texture(weightA, uv), b = texture(weightB, uv);
  w[0] = a.x; w[1] = a.y; w[2] = a.z; w[3] = a.w; w[4] = b.x; w[5] = b.y; w[6] = b.z; w[7] = b.w;
  vec3 mark = texture(paint, (p.xz - frame.xy) * frame.z).rgb;
  // Grazed patches, stony patches, bare trodden earth.
  float dry = smoothstep(.45, .72, mid.b * .6 + small.r * .4);
  w[4] += w[5] * dry * .75; w[5] *= 1. - dry * .75;
  float bare = smoothstep(.55, .78, mid.a * .55 + small.g * .45);
  w[1] += (w[4] + w[5]) * bare * .7; w[4] *= 1. - bare * .7; w[5] *= 1. - bare * .7;
  float stony = smoothstep(.62, .85, small.b * .5 + big.g * .5);
  w[2] += (w[0] + w[1] + w[4]) * stony * .55;
  float worn = clamp(mark.b * 1.2 + (small.r - .5) * .5 * step(.02, mark.b), 0., 1.);
  for (int i = 0; i < 8; i++) w[i] *= i == 1 || i == 0 ? 1. : 1. - worn * .85;
  w[1] += worn * .7;
  // Steep ground sheds its soil.
  float steep = smoothstep(.79, .66, n.y + (small.a - .5) * .12);
  for (int i = 0; i < 8; i++) w[i] *= 1. - steep;
  w[3] += steep;
  float far = smoothstep(12., 70., dist), k = 1.25 * (1. - smoothstep(30., 160., dist) * .7);
  // The heaviest few layers, less the next one's weight so none pops in or out.
  vec3 color = vec3(0.); vec3 normal = vec3(0.); float total = 0., height = 0.;
  int used[3]; float best[3];
  float floor_ = 0.;
  for (int r = 0; r < ${count + 1}; r++) {
    int id = 0; float m = -1.;
    for (int i = 0; i < 8; i++) if (w[i] > m) { m = w[i]; id = i; }
    if (r == ${count}) { floor_ = m; break; }
    used[r] = id; best[r] = m; w[id] = -2.;
  }
  for (int r = 0; r < ${count}; r++) {
    float m = best[r] - floor_ * .999;
    // Next to the heaviest, which always counts: where all weigh alike each is as light.
    if (r > 0 && m < .015 * (best[0] - floor_ * .999)) continue;
    Skin s = layerAt(float(used[r]), p, n, far, k);
    // Stones stand proud of sand: weigh by height as well.
    float g = m * mix(.12 + pow(s.color.a, 1.5) * 1.6, 1., max(m * m, far * .6));
    if (used[r] == 5) s.color.rgb *= meadow;
    color += s.color.rgb * g; normal += s.normal * g; height += s.color.a * g; total += g;
  }
  color /= total; height /= total;
  gNormal = normalize(normal);
  // Sun-bleached rises, darker hollows and old damp, over tens of metres.
  float broad = big.r * .55 + mid.g * .3 + small.r * .15;
  color *= mix(vec3(.66, .63, .61), vec3(1.22, 1.2, 1.15), smoothstep(.2, .8, broad));
  color *= mix(vec3(1.), vec3(1.05, .99, .93), big.b * .8);
  // Scuffs, spills and dried puddles where men and horses stand.
  float scuff = texture(macro, p.xz * .47).g * .6 + texture(macro, p.zx * 1.3).a * .4;
  color *= 1. - worn * (.12 + .5 * smoothstep(.48, .78, scuff * .7 + mid.r * .3) * (1. - far * .6));
  color *= 1. - mark.r * mix(.78, .92, small.g);
  gRough = .96 - .1 * height;
  if (seaLevel > -90.) {
    float wet = smoothstep(.75, .1, p.y - seaLevel + (mid.r - .5) * .5);
    color *= mix(1., .52, wet);
    gRough = mix(gRough, .38, wet * .8);
  }
  return color;
}`;

function groundMaterial(uniforms, count) {
  const mat = new T.MeshStandardMaterial({ roughness: 1 });
  mat.name = "ground";
  mat.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, uniforms);
    s.vertexShader = s.vertexShader
      .replace(
        "#include <common>",
        "#include <common>\nvarying vec3 vGround; varying vec3 vUp;",
      )
      .replace(
        "#include <project_vertex>",
        "vGround = (modelMatrix * vec4(transformed, 1.)).xyz; vUp = normal;\n#include <project_vertex>",
      );
    s.fragmentShader = s.fragmentShader
      .replace("#include <common>", "#include <common>\n" + splat(count))
      .replace(
        "#include <map_fragment>",
        "diffuseColor.rgb = ground(vGround, normalize(vUp), length(vViewPosition));",
      )
      .replace(
        "#include <roughnessmap_fragment>",
        "float roughnessFactor = gRough;",
      )
      .replace(
        "#include <normal_fragment_maps>",
        "normal = normalize((viewMatrix * vec4(gNormal, 0.)).xyz);",
      );
  };
  mat.customProgramCacheKey = () => "ground" + count;
  return mat;
}

const heightGLSL = `
uniform highp sampler2D relief; uniform vec4 frame;
float reliefAt(ivec2 c) { return texelFetch(relief, clamp(c, ivec2(0), ivec2(int(frame.w) - 1)), 0).r; }
float standOn(vec2 p) {
  vec2 f = clamp((p - frame.xy) * frame.z * (frame.w - 1.), vec2(0.), vec2(frame.w - 1.001));
  ivec2 c = ivec2(floor(f)); vec2 q = f - vec2(c);
  float b = reliefAt(c + ivec2(1, 0)), d = reliefAt(c + ivec2(0, 1));
  if (q.x + q.y <= 1.) { float a = reliefAt(c); return a + (b - a) * q.x + (d - a) * q.y; }
  float e = reliefAt(c + ivec2(1, 1));
  return e + (d - e) * (1. - q.x) + (b - e) * (1. - q.y);
}`;

/**
 * Cards or stones on a jittered grid that wraps round the camera: every instance finds its
 * own ground, kind and size in the vertex shader, so nothing is uploaded per frame.
 */
function carpet({
  geometry,
  material,
  uniforms,
  count,
  reach,
  size,
  grow,
  blade,
  stones = false,
}) {
  const g = new T.InstancedBufferGeometry();
  g.index = geometry.index;
  for (const [k, a] of Object.entries(geometry.attributes))
    g.setAttribute(k, a);
  const side = Math.floor(Math.sqrt(count)),
    seat = new Float32Array(side * side * 4);
  const cell = (reach * 2) / side;
  for (let j = 0; j < side; j++)
    for (let i = 0; i < side; i++)
      seat.set(
        [
          (i + Math.random() * 0.98) * cell,
          (j + Math.random() * 0.98) * cell,
          Math.random(),
          Math.random(),
        ],
        (j * side + i) * 4,
      );
  g.setAttribute("seat", new T.InstancedBufferAttribute(seat, 4));
  g.instanceCount = side * side;
  const mat = material.clone();
  const base = material.onBeforeCompile;
  mat.onBeforeCompile = (s, r) => {
    base.call(mat, s, r);
    Object.assign(s.uniforms, uniforms);
    s.vertexShader = s.vertexShader
      .replace(
        "#include <common>",
        `#include <common>
attribute vec4 seat;
uniform sampler2D weightA, weightB, paint, macro;
uniform float seaLevel;
${heightGLSL}
uniform vec4 atmos[4]; const float lowSun = ${stones ? "0." : ".5"};
mat3 standing; vec3 standAt; float standScale; vec3 standTint;`,
      )
      .replace(
        "vColor = vec4(color.rgb * 1.25, 1.);",
        `vec2 span = vec2(${(reach * 2).toFixed(1)});
 vec2 here = seat.xy + floor((cameraPosition.xz - seat.xy) / span + .5) * span;
 vec2 st = (here - frame.xy) * frame.z;
 vec2 wuv = (st * (frame.w - 1.) + .5) / frame.w;
 vec4 wa = texture2D(weightA, wuv), wb = texture2D(weightB, wuv);
 vec3 mark = texture2D(paint, st).rgb;
 vec4 patchy = texture2D(macro, here * .031), fine = texture2D(macro, here * .19);
 float d = distance(here, cameraPosition.xz);
 float want = 0.;
 standTint = vec3(1.);
 ${grow}
 want *= 1. - smoothstep(.25, .6, mark.g);
 want *= step(0., st.x) * step(st.x, 1.) * step(0., st.y) * step(st.y, 1.);
 float ground = standOn(here);
 if (seaLevel > -90.) want *= smoothstep(1.0, 1.8, ground - seaLevel);
 float keep = step(seat.z, want);
 standScale = keep * ${size} * (1. - smoothstep(${(reach * 0.62).toFixed(1)}, ${(reach * 0.98).toFixed(1)}, d + fine.r * 6.));
 float turn = seat.w * 6.2832;
 standing = mat3(cos(turn), 0., -sin(turn), 0., 1., 0., sin(turn), 0., cos(turn));
 standAt = vec3(here.x, ground, here.y);
 vColor = vec4(color.rgb * 1.25 * standTint, 1.);`,
      )
      .replace(
        "#include <beginnormal_vertex>",
        "#include <beginnormal_vertex>\n // Upright blades catch a low sun.\n objectNormal = standing * objectNormal + lowSun * vec3(atmos[0].x, 0., atmos[0].z);",
      )
      .replace(
        "#include <begin_vertex>",
        `#include <begin_vertex>
 transformed = standing * transformed * standScale;
 transformed.y -= .05;
 ${blade}
 transformed += standAt;`,
      )
      .replace("kitOrigin += instanceMatrix[3].xyz;", "")
      .replace(
        "vec3 kitOrigin = vec3(modelMatrix[3].xyz);",
        "vec3 kitOrigin = standAt;",
      )
      .replace(
        "transformed.xz += color.a",
        "transformed.xz += standScale * color.a",
      );
  };
  mat.customProgramCacheKey = () => "carpet" + grow + size + reach;
  const mesh = new T.Mesh(g, mat);
  mesh.frustumCulled = false;
  mesh.receiveShadow = true;
  return mesh;
}

/** Hills beyond the simulated square, out to the haze. */
function country(relief, seed, sea) {
  const rings = 26,
    around = 192,
    half = relief.size / 2;
  const cx = relief.x0 + half,
    cz = relief.z0 + half;
  const pos = [],
    idx = [];
  const hash = (i, j) => {
    const s = Math.sin(i * 127.1 + j * 311.7 + seed * 7.13) * 43758.5453;
    return s - Math.floor(s);
  };
  const value = (x, z) => {
    const i = Math.floor(x),
      j = Math.floor(z),
      u = (x - i) ** 2 * (3 - 2 * (x - i)),
      v = (z - j) ** 2 * (3 - 2 * (z - j));
    return (
      (hash(i, j) * (1 - u) + hash(i + 1, j) * u) * (1 - v) +
      (hash(i, j + 1) * (1 - u) + hash(i + 1, j + 1) * u) * v
    );
  };
  for (let r = 0; r <= rings; r++) {
    const t = r / rings,
      out = half * (0.985 + 3.4 * t ** 1.7);
    for (let k = 0; k < around; k++) {
      const a = (k / around) * Math.PI * 2;
      // A square that rounds as it leaves the field.
      const c = Math.cos(a),
        s = Math.sin(a);
      const square = 1 / Math.max(Math.abs(c), Math.abs(s));
      const m = square + (1 - square) * Math.min(1, t * 1.6);
      const x = cx + c * out * m,
        z = cz + s * out * m;
      const ex = Math.max(
          relief.x0 + 0.5,
          Math.min(relief.x0 + relief.size - 0.5, x),
        ),
        ez = Math.max(
          relief.z0 + 0.5,
          Math.min(relief.z0 + relief.size - 0.5, z),
        );
      const edge = relief.height(ex, ez);
      const away = Math.hypot(x - ex, z - ez);
      const fade = Math.min(1, away / 260);
      const wide =
        value(x / 210 + 9, z / 210) * 0.62 +
        value(x / 83, z / 83 + 5) * 0.27 +
        value(x / 31, z / 31) * 0.11;
      const drowned = sea && edge < 1.5;
      const hill = drowned
        ? -9
        : edge * (1 - fade * 0.4) +
          (wide - 0.34) * (26 + 90 * fade) * Math.min(1, away / 120);
      pos.push(x, (r ? hill : edge - 0.4) - 0.3, z);
    }
  }
  for (let r = 0; r < rings; r++)
    for (let k = 0; k < around; k++) {
      const a = r * around + k,
        b = r * around + ((k + 1) % around),
        c = a + around,
        d = b + around;
      idx.push(a, b, c, b, d, c);
    }
  const g = new T.BufferGeometry();
  g.setAttribute("position", new T.Float32BufferAttribute(pos, 3));
  g.setIndex(idx);
  g.computeVertexNormals();
  return g;
}

function seaMaterial(uniforms) {
  const mat = new T.MeshStandardMaterial({
    color: 0x0d3f49,
    roughness: 0.09,
    transparent: true,
  });
  mat.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, uniforms, { windTime: wind });
    s.vertexShader = s.vertexShader
      .replace("#include <common>", "#include <common>\nvarying vec3 vGround;")
      .replace(
        "#include <project_vertex>",
        "vGround = (modelMatrix * vec4(transformed, 1.)).xyz;\n#include <project_vertex>",
      );
    s.fragmentShader = s.fragmentShader
      .replace(
        "#include <common>",
        `#include <common>
varying vec3 vGround; uniform float windTime; uniform sampler2D macro; ${heightGLSL}
vec2 swell(vec2 p) {
  vec2 a = texture2D(macro, p * .035 + windTime * vec2(.006, .004)).rg + texture2D(macro, p.yx * .083 - windTime * vec2(.011, .003)).ba;
  vec2 b = texture2D(macro, p * .31 + windTime * vec2(.03, -.02)).gb;
  return (a - 1.) * .55 + (b - .5) * .35;
}`,
      )
      .replace(
        "#include <map_fragment>",
        `vec2 f = (vGround.xz - frame.xy) * frame.z;
 float inside = step(0., min(min(f.x, f.y), min(1. - f.x, 1. - f.y)));
 float deep = inside > .5 ? vGround.y - standOn(vGround.xz) : 6.;
 float murk = 1. - exp(-max(0., deep) * .75);
 diffuseColor.rgb = mix(vec3(.17, .33, .30), diffuseColor.rgb, murk);
 float lace = texture2D(macro, vGround.xz * .22 + windTime * .012).g * .6 + texture2D(macro, vGround.xz * .9 - windTime * .02).r * .4;
 float beat = sin(windTime * .55 + texture2D(macro, vGround.xz * .02).r * 7. - deep * 5.5);
 float foam = smoothstep(.55, .8, lace + .34 * beat * smoothstep(1.2, .1, deep) + .25 * smoothstep(.35, 0., deep)) * smoothstep(1.5, .15, deep);
 diffuseColor.rgb = mix(diffuseColor.rgb, vec3(.86, .88, .86), foam);
 diffuseColor.a = clamp(max(murk * .93 + .05, foam), 0., 1.) * smoothstep(0., .06, deep);`,
      )
      .replace(
        "#include <roughnessmap_fragment>",
        "float roughnessFactor = mix(roughness, .8, foam) + .16 * smoothstep(20., 300., length(vViewPosition));",
      )
      .replace(
        "#include <normal_fragment_maps>",
        `vec2 w = swell(vGround.xz) * (1. - .75 * smoothstep(30., 320., length(vViewPosition)));
 normal = normalize((viewMatrix * vec4(-w.x * .42, 1., -w.y * .42, 0.)).xyz);`,
      );
  };
  return mat;
}

export class Ground {
  constructor(scene, game, field, relief, marks) {
    const kinds = game.ground(),
      n = field.n;
    this.scene = scene;
    this.field = field;
    this.own = [];
    const [weightA, weightB] = weights(kinds, n);
    const paint = painted(relief, marks, field);
    const reliefMap = dataTexture(
      new Float32Array(relief.heights),
      n,
      n,
      T.RedFormat,
      T.FloatType,
    );
    reliefMap.magFilter = reliefMap.minFilter = T.NearestFilter;
    this.own.push(weightA, weightB, paint, reliefMap);
    const biome = field.biome;
    const uniforms = (this.uniforms = {
      groundColor: { value: library.ground[0] },
      groundDetail: { value: library.ground[1] },
      weightA: { value: weightA },
      weightB: { value: weightB },
      paint: { value: paint },
      macro: { value: noise },
      relief: { value: reliefMap },
      frame: {
        value: new T.Vector4(relief.x0, relief.z0, 1 / relief.size, n),
      },
      meadow: {
        value: {
          Green: new T.Color(0.98, 1.08, 0.82),
          Coastal: new T.Color(1.02, 1.06, 0.86),
          Arid: new T.Color(1.3, 1.14, 0.98),
          Desert: new T.Color(1.35, 1.12, 0.95),
        }[biome],
      },
      seaLevel: { value: field.sea ? 0 : -100 },
      gScale: { value: library.manifest.ground.map((g) => 1 / g.metres) },
    });
    // The heightfield, split as the simulation splits it, in tiles that can be culled.
    const material = groundMaterial(uniforms, settings.layers);
    this.own.push(material);
    const normals = new Float32Array(n * n * 3),
      v = new T.Vector3();
    for (let j = 0; j < n; j++)
      for (let i = 0; i < n; i++) {
        v.set(
          relief.at(i - 1, j) - relief.at(i + 1, j),
          (Math.min(n - 1, i + 1) - Math.max(0, i - 1)) * relief.cell,
          relief.at(i, j - 1) - relief.at(i, j + 1),
        )
          .normalize()
          .toArray(normals, (j * n + i) * 3);
      }
    const tiles = 4,
      step = Math.ceil((n - 1) / tiles);
    for (let b = 0; b < tiles; b++)
      for (let a = 0; a < tiles; a++) {
        const i0 = a * step,
          i1 = Math.min(n - 1, i0 + step),
          j0 = b * step,
          j1 = Math.min(n - 1, j0 + step),
          w = i1 - i0 + 1,
          h = j1 - j0 + 1;
        const pos = new Float32Array(w * h * 3),
          nor = new Float32Array(w * h * 3),
          idx = new Uint32Array((w - 1) * (h - 1) * 6);
        let at = 0;
        for (let j = j0; j <= j1; j++)
          for (let i = i0; i <= i1; i++, at += 3) {
            const k = j * n + i;
            pos[at] = relief.x0 + i * relief.cell;
            pos[at + 1] = relief.heights[k];
            pos[at + 2] = relief.z0 + j * relief.cell;
            nor.set(normals.subarray(k * 3, k * 3 + 3), at);
          }
        at = 0;
        for (let j = 0; j < h - 1; j++)
          for (let i = 0; i < w - 1; i++) {
            const p = j * w + i;
            idx.set([p, p + w, p + 1, p + w, p + w + 1, p + 1], at);
            at += 6;
          }
        const g = new T.BufferGeometry();
        g.setAttribute("position", new T.BufferAttribute(pos, 3));
        g.setAttribute("normal", new T.BufferAttribute(nor, 3));
        g.setIndex(new T.BufferAttribute(idx, 1));
        const mesh = new T.Mesh(g, material);
        mesh.receiveShadow = true;
        mesh.matrixAutoUpdate = false;
        scene.add(mesh);
        this.own.push(g);
      }
    const hills = country(relief, relief.heights[7] + n, field.sea);
    const beyond = new T.Mesh(hills, material);
    scene.add(beyond);
    this.own.push(hills);
    if (field.sea) {
      const g = new T.PlaneGeometry(2400, 2400).rotateX(-Math.PI / 2);
      const m = seaMaterial(uniforms);
      const sea = new T.Mesh(g, m);
      sea.receiveShadow = true;
      sea.renderOrder = 2;
      scene.add(sea);
      this.own.push(g, m);
    }
    this.carpets = [];
    const kit = library.kit,
      many = settings.grass;
    const lay = (o) => {
      const mesh = carpet({ uniforms, ...o });
      this.carpets.push(mesh);
      this.own.push(mesh.geometry, mesh.material);
      scene.add(mesh);
    };
    const upright = "transformed.y *= 1. - .3 * smoothstep(.2, .9, mark.b);";
    const lush = { Green: 1, Coastal: 0.85, Arid: 0.6, Desert: 0.4 }[biome];
    lay({
      geometry: kit.get("grass_dry")[0].leaf,
      material: library.leaf,
      count: 52000 * many,
      reach: many > 0.3 ? 44 : 26,
      size: "(.42 + .75 * seat.w * seat.w) * (.7 + .6 * patchy.g)",
      grow: `want = (wb.x * .95 + wb.y * .3 + wa.x * .08 + wa.z * .12 + wa.y * .05) * smoothstep(.32, .72, patchy.r * .55 + fine.g * .45) * ${(1.05 * (0.55 + 0.45 * lush)).toFixed(2)};
 want *= 1. - .8 * mark.b;
 standTint = mix(vec3(.88, .84, .78), vec3(1.12, 1.1, 1.05), fine.b);`,
      blade: upright,
    });
    lay({
      geometry: kit.get("grass_green")[0].leaf,
      material: library.leaf,
      count: 48000 * many * (biome === "Desert" ? 0.4 : 1),
      reach: many > 0.3 ? 38 : 22,
      size: "(.4 + .5 * seat.w) * (.65 + .7 * patchy.b)",
      grow: `want = (wb.y * 1.05 + wb.x * .1) * smoothstep(.25, .6, patchy.g * .5 + fine.r * .5) * ${lush.toFixed(2)};
 want *= 1. - .8 * mark.b;
 standTint = mix(vec3(1.18, 1.02, .82), vec3(.92, 1., .8), smoothstep(.35, .7, patchy.a)) * mix(.85, 1.1, fine.b);`,
      blade: upright,
    });
    lay({
      geometry: kit.get("pebble")[0].solid,
      material: library.solid,
      stones: true,
      count: 15000 * many,
      reach: many > 0.3 ? 30 : 20,
      size: "(.025 + .15 * pow(seat.w, 5.))",
      grow: `want = (wa.z * .9 + wa.w * .7 + wa.x * .22 + wa.y * .5 + wb.x * .26 + wb.w * .1) * smoothstep(.3, .75, patchy.b * .4 + fine.a * .6);
 mark.g = mark.g * .4 + mark.b * .5;
 standTint = mix(vec3(.72, .69, .66), vec3(1.12, 1.08, 1.), fine.g);`,
      blade: "transformed.y = transformed.y * .8 - standScale * .3;",
    });
  }
  dispose() {
    for (const o of this.own) o.dispose();
  }
}
