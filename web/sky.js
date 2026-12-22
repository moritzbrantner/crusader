// Sky, sun and haze. Single scattering through a clear, dusty atmosphere is integrated on the
// CPU into a small table whenever the sun moves; the dome, the haze, the sunlight's colour and
// the environment map that lights and reflects in everything all read the same numbers.
import * as T from "three";
import { SunLight } from "three/addons/lights/SunLight.js";
import { atmos, hazeGLSL } from "./atmosphere.js";
import { noise, settings } from "./surfaces.js";

const RAYLEIGH = [5.8e-6, 13.5e-6, 33.1e-6],
  OZONE = [0.65e-6, 1.88e-6, 0.085e-6],
  EARTH = 6.36e6,
  TOP = 6.42e6;
const MIE = 9e-6;

/** Distance along a ray from height h (metres) to the top of the atmosphere. */
function reach(r, mu) {
  return -r * mu + Math.sqrt(Math.max(0, r * r * (mu * mu - 1) + TOP * TOP));
}
/** Optical depths (Rayleigh, Mie, ozone) from radius r toward cosine mu. */
function depth(r, mu, steps = 6) {
  const length = reach(r, mu),
    out = [0, 0, 0];
  let from = 0;
  for (let i = 1; i <= steps; i++) {
    const to = length * (i / steps) ** 2,
      t = (from + to) / 2,
      ds = to - from;
    const h = Math.sqrt(r * r + t * t + 2 * r * mu * t) - EARTH;
    if (h < -200) return [1e9, 1e9, 1e9];
    out[0] += Math.exp(-h / 8000) * ds;
    out[1] += Math.exp(-h / 1200) * ds;
    out[2] += Math.max(0, 1 - Math.abs(h - 25000) / 15000) * ds;
    from = to;
  }
  return out;
}
const through = ([r, m, o], c, dust) =>
  Math.exp(-(RAYLEIGH[c] * r + MIE * dust * 1.1 * m + OZONE[c] * o));

export function transmittance(y, dust = 1) {
  const d = depth(EARTH + 20, Math.max(-0.02, y));
  return [0, 1, 2].map((c) => through(d, c, dust));
}
/** Radiance of the clear sky along `dir` with the sun (irradiance 1) at `sun`. */
export function scatter(dir, sun, dust = 1, out = [0, 0, 0]) {
  const mu = dir.x * sun.x + dir.y * sun.y + dir.z * sun.z;
  const g = 0.76;
  const phaseR = (3 / (16 * Math.PI)) * (1 + mu * mu);
  const phaseM =
    ((3 / (8 * Math.PI)) * (1 - g * g) * (1 + mu * mu)) /
    ((2 + g * g) * (1 + g * g - 2 * g * mu) ** 1.5);
  const r0 = EARTH + 20,
    up = Math.max(0.004, dir.y),
    length = reach(r0, up),
    steps = 14;
  const along = [0, 0, 0];
  out[0] = out[1] = out[2] = 0;
  let from = 0;
  for (let i = 1; i <= steps; i++) {
    const to = length * (i / steps) ** 2.4,
      t = (from + to) / 2,
      ds = to - from;
    from = to;
    const r = Math.sqrt(r0 * r0 + t * t + 2 * r0 * up * t),
      h = r - EARTH;
    const dR = Math.exp(-h / 8000) * ds,
      dM = Math.exp(-h / 1200) * ds;
    along[0] += dR;
    along[1] += dM;
    along[2] += Math.max(0, 1 - Math.abs(h - 25000) / 15000) * ds;
    const local = (r0 * sun.y + t * mu) / r;
    const light = depth(r, local, 5);
    for (let c = 0; c < 3; c++) {
      const view = through(along, c, dust);
      // A share of light has scattered more than once: it arrives from everywhere.
      const direct = through(light, c, dust);
      const again =
        0.16 *
        Math.exp(-0.35 * (RAYLEIGH[c] * light[0] + OZONE[c] * light[2])) *
        Math.max(0, Math.min(1, sun.y * 5 + 0.6));
      out[c] +=
        view *
        (dR * RAYLEIGH[c] * (phaseR * direct + (again / (4 * Math.PI)) * 2) +
          dM * MIE * dust * (phaseM * direct + (again / (4 * Math.PI)) * 2));
    }
  }
  return out;
}

const W = 48,
  H = 40;
const SUN = 11; // the strength of the sky against its sun
const quad = new T.SphereGeometry(1, 48, 32);

function dome(uniforms, env) {
  return new T.ShaderMaterial({
    side: T.BackSide,
    depthWrite: false,
    fog: false,
    toneMapped: !env,
    defines: env ? { ENV: 1 } : {},
    uniforms,
    vertexShader: `varying vec3 ray;
void main() {
  ray = position;
  gl_Position = (projectionMatrix * vec4(mat3(modelViewMatrix) * position, 1.)).xyww;
}`,
    fragmentShader: `${hazeGLSL}
varying vec3 ray;
#define PI 3.14159265
uniform sampler2D table, clouds;
uniform vec3 sun, sunColor, skyLight, moon, ground;
uniform float time, night, cover, windSky;
float hash(vec3 p) { p = fract(p * .3183099 + .1); p *= 17.; return fract(p.x * p.y * p.z * (p.x + p.y + p.z)); }
float cloudAt(vec2 p) {
  float a = texture2D(clouds, p * .021 + windSky * .0016).r;
  float b = texture2D(clouds, p * .073 - windSky * .0021).g;
  float c = texture2D(clouds, p * .23 + a * .06).b;
  return a * .58 + b * .29 + c * .13;
}
void main() {
  vec3 d = normalize(ray);
  vec2 flatDir = normalize(d.xz + 1e-5), flatSun = normalize(sun.xz + 1e-5);
  float up = max(0., d.y);
  vec2 at = vec2(acos(clamp(dot(flatDir, flatSun), -1., 1.)) / PI, sqrt(asin(up) / (PI * .5)));
  at = (at * vec2(${W - 1}., ${H - 1}.) + .5) / vec2(${W}., ${H}.);
  vec3 color = texture2D(table, at).rgb;
  float mu = dot(d, sun);
#ifndef ENV
  // Stars turn out of the way of the moon and the haze.
  if (night > .01) {
    vec3 cell = floor(d * 210.), f = fract(d * 210.) - .5;
    float h = hash(cell);
    float star = smoothstep(.9965, 1., h) * smoothstep(.42, .0, length(f)) * (.75 + .25 * sin(time * (2. + 5. * fract(h * 91.)) + h * 400.));
    vec3 hue = mix(vec3(1., .82, .62), vec3(.72, .83, 1.), fract(h * 713.));
    float milky = pow(max(0., 1. - abs(dot(d, normalize(vec3(.5, .35, .8)))) * 2.4), 3.) * (.4 + .9 * texture2D(clouds, d.xz * .6 + d.y).g);
    color += night * smoothstep(.02, .35, d.y) * (hue * star * 1.6 + vec3(.022, .026, .040) * milky);
    float m = dot(d, moon);
    float disc = smoothstep(.99990, .99993, m);
    vec3 side = normalize(cross(moon, vec3(0., 1., 0.)));
    vec2 q = vec2(dot(d, side), dot(d, cross(side, moon))) * 70.;
    float maria = .62 + .5 * texture2D(clouds, q * .22 + .31).r;
    color = mix(color, vec3(1.9, 1.85, 1.7) * maria * night, disc);
    color += night * vec3(.10, .12, .16) * (.35 * pow(max(0., m), 900.) + .12 * pow(max(0., m), 60.));
  }
  color += sunColor * (22. * smoothstep(.999945, .999965, mu) + .22 * pow(max(0., mu), 1400.) + .035 * pow(max(0., mu), 90.));
#endif
  // Broken fair-weather cloud on a high, curving sheet.
  if (d.y > .015) {
    vec2 p = d.xz / (d.y + .11) * 14.;
    float base = cloudAt(p);
    float body = smoothstep(cover, cover + .24, base) * smoothstep(.015, .16, d.y);
    if (body > .001) {
      float toward = cloudAt(p + flatSun * 1.3 / (abs(sun.y) + .45));
      float lit = clamp(.62 + (base - toward) * 4.2, .12, 1.25);
      float silver = pow(max(0., mu), 7.) * (1. - body) * 1.6;
      vec3 c = sunColor * (.17 * lit + .3 * silver) + skyLight * (1.1 - .35 * body);
      color = mix(color, c, body * .82);
    }
  }
  vec3 low = hazeColor(normalize(vec3(d.x, max(d.y, 0.), d.z)));
  color = mix(color, low, exp(-up * 15.) * .92);
#ifdef ENV
  color = mix(color, ground, smoothstep(.02, -.06, d.y));
#else
  color = d.y < 0. ? low : color;
#endif
  gl_FragColor = vec4(color, 1.);
#include <tonemapping_fragment>
#include <colorspace_fragment>
  // A grain of noise keeps the gradient from banding.
  gl_FragColor.rgb += (hash(vec3(gl_FragCoord.xy, 1.)) - .5) / 255.;
}`,
  });
}

const smooth = T.MathUtils.smoothstep;
/** The sun's height for a light mode: 0 dusk, 1 noon, 2 moonlight, 3 a 22-minute day. */
function sunPath(time, mode, out) {
  const minute = (time / 60) % 22;
  const y =
    mode === 0
      ? 0.2
      : mode === 1
        ? 0.95
        : mode === 2
          ? -0.5
          : minute < 14
            ? 0.1 + 0.86 * Math.sin((Math.PI * minute) / 14)
            : minute < 16
              ? 0.1 - 0.25 * (minute - 14)
              : minute < 20
                ? -0.4
                : -0.4 + 0.25 * (minute - 20);
  const x =
    mode === 3
      ? minute < 14
        ? Math.cos((minute * Math.PI) / 14)
        : -Math.cos(((minute - 14) * Math.PI) / 8)
      : -0.68;
  return out.set(x, y, -0.6).normalize();
}

export class Sky {
  constructor(scene) {
    this.scene = scene;
    this.data = new Uint16Array(W * H * 4);
    this.table = new T.DataTexture(
      this.data,
      W,
      H,
      T.RGBAFormat,
      T.HalfFloatType,
    );
    this.table.magFilter = this.table.minFilter = T.LinearFilter;
    const uniforms = {
      atmos: { value: atmos },
      table: { value: this.table },
      clouds: { value: noise },
      sun: { value: new T.Vector3() },
      sunColor: { value: new T.Color() },
      skyLight: { value: new T.Color() },
      ground: { value: new T.Color() },
      moon: { value: new T.Vector3(0.42, 0.5, -0.72).normalize() },
      time: { value: 0 },
      windSky: { value: 0 },
      night: { value: 0 },
      cover: { value: 0.5 },
    };
    this.uniforms = uniforms;
    this.dome = new T.Mesh(quad, dome(uniforms, false));
    this.dome.frustumCulled = false;
    this.dome.renderOrder = 900;
    this.envDome = new T.Mesh(quad, dome(uniforms, true));
    this.envDome.frustumCulled = false;
    this.envScene = new T.Scene();
    this.envScene.add(this.envDome);
    this.sun = new SunLight(0xffffff, 3);
    this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(settings.shadow, settings.shadow);
    this.sun.shadow.camera.near = 0.5;
    this.sun.shadow.camera.far = settings.shadow > 1024 ? 130 : 80;
    this.sun.shadow.bias = -0.00025;
    this.sun.shadow.normalBias = 0.035;
    this.sun.shadow.radius = 1.4;
    scene.add(this.dome, this.sun);
    scene.fog = new T.FogExp2(0xffffff, 0.001);
    // The colour of light bounced off this field's ground.
    this.albedo = new T.Color(0.4, 0.31, 0.21);
    this.dust = 1;
    this.haze = 1;
    this.dir = new T.Vector3(9, 9, 9);
    this.next = new T.Vector3();
    /** Where the light comes from, and how dark it is (0 day, 1 night). */
    this.light = new T.Vector3(0, 1, 0);
    this.night = 0;
    this.stale = true;
    scene.onBeforeRender = (renderer) => this.reflect(renderer);
  }
  update(time, mode) {
    const u = this.uniforms;
    u.time.value = time % 1000;
    u.windSky.value = time;
    sunPath(time, mode, this.next);
    if (this.next.distanceToSquared(this.dir) < 2e-5) return;
    this.dir.copy(this.next);
    this.solve();
  }
  solve() {
    const u = this.uniforms,
      s = this.dir,
      moon = u.moon.value;
    const day = smooth(s.y, -0.02, 0.05),
      night = (this.night = 1 - smooth(s.y, -0.16, 0.0));
    const T0 = transmittance(s.y, this.dust);
    // The table: sunlight's sky, and under it the moon's and the stars'.
    const dir = new T.Vector3(),
      rgb = [0, 0, 0],
      dim = [0, 0, 0];
    const flat = Math.hypot(s.x, s.z) || 1,
      ax = s.x / flat,
      az = s.z / flat;
    const mean = [0, 0, 0];
    let weight = 0;
    for (let j = 0; j < H; j++) {
      const e = (j / (H - 1)) ** 2 * Math.PI * 0.5,
        y = Math.sin(e),
        c = Math.cos(e);
      for (let i = 0; i < W; i++) {
        const a = (i / (W - 1)) * Math.PI;
        const ca = Math.cos(a),
          sa = Math.sin(a);
        dir.set((ax * ca - az * sa) * c, y, (az * ca + ax * sa) * c);
        scatter(dir, s, this.dust, rgb);
        const at = (j * W + i) * 4;
        const glow = 1 + 1.4 * (1 - y) ** 3;
        dim[0] = 0.016 * glow;
        dim[1] = 0.026 * glow;
        dim[2] = 0.05 * glow;
        for (let k = 0; k < 3; k++) {
          const v = rgb[k] * SUN + dim[k] * night;
          this.data[at + k] = T.DataUtils.toHalfFloat(v);
          mean[k] += v * y * c;
        }
        weight += y * c;
        this.data[at + 3] = 15360;
      }
    }
    this.table.needsUpdate = true;
    for (let k = 0; k < 3; k++) mean[k] /= weight;
    u.skyLight.value.setRGB(...mean).multiplyScalar(1.05);
    u.sun.value.copy(s);
    u.night.value = night;
    u.cover.value = T.MathUtils.lerp(0.53, 0.5, night);
    // The light that casts shadows: the sun, and when it is gone the moon.
    const bySun = s.y > -0.03;
    this.light.copy(bySun ? s : moon);
    const lum = Math.max(...T0, 1e-4);
    if (bySun) {
      this.sun.color.setRGB(T0[0] / lum, T0[1] / lum, T0[2] / lum);
      this.sun.intensity = 4.3 * day * Math.min(1, lum * 1.25) + 1e-3;
    } else {
      this.sun.color.setRGB(0.6, 0.76, 1);
      this.sun.intensity = 1.35 * smooth(-s.y, 0.05, 0.2) + 1e-3;
    }
    this.sun.position.copy(this.light);
    if (bySun && s.y < 0.06) this.sun.position.y = Math.max(0.06, s.y);
    this.sun.updateMatrixWorld();
    u.sunColor.value.copy(this.sun.color).multiplyScalar(this.sun.intensity);
    const k = this.sun.intensity * Math.max(0.05, this.light.y) * 0.318 * 0.8;
    u.ground.value.setRGB(
      this.albedo.r * (this.sun.color.r * k + mean[0]),
      this.albedo.g * (this.sun.color.g * k + mean[1]),
      this.albedo.b * (this.sun.color.b * k + mean[2]),
    );
    // Haze: the sky just above the horizon, away from the sun and toward it.
    const read = (a) => {
      dir
        .set(
          ax * Math.cos(a) - az * Math.sin(a),
          0.075,
          az * Math.cos(a) + ax * Math.sin(a),
        )
        .normalize();
      return scatter(dir, s, this.dust).map(
        (v, c) => v * SUN + [0.03, 0.047, 0.083][c] * night,
      );
    };
    const away = read(2.2),
      near = read(0.12);
    const warm = 0.06 * day;
    atmos[0] = this.light.x;
    atmos[1] = this.light.y;
    atmos[2] = this.light.z;
    atmos[3] = 7;
    // Dust carries a little of the ground's colour.
    atmos.set(
      [
        away[0] * (1 + warm),
        away[1],
        away[2] * (1 - warm * 2),
        0.0013 * this.haze * 0.8 * (1 + 0.25 * night),
      ],
      4,
    );
    atmos.set([near[0] * 1.05, near[1], near[2] * 0.96, 0.021], 8);
    atmos.set([this.base ?? 0, 0.97, 0, 0], 12);
    this.scene.environmentIntensity = 1;
    this.stale = true;
  }
  /** Rebuilds the environment map from the dome; runs inside the renderer's own frame. */
  reflect(renderer) {
    if (!this.stale) return;
    this.stale = false;
    this.pmrem ??= new T.PMREMGenerator(renderer);
    const old = this.env;
    this.env = this.pmrem.fromScene(this.envScene, 0, 0.1, 10, { size: 128 });
    this.scene.environment = this.env.texture;
    old?.dispose();
  }
  dispose() {
    this.scene.onBeforeRender = () => {};
    this.scene.environment = null;
    this.env?.dispose();
    this.pmrem?.dispose();
    this.table.dispose();
    this.dome.material.dispose();
    this.envDome.material.dispose();
    this.sun.shadow.dispose();
  }
}
