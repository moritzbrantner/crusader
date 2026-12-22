// Blood, sparks, splinters, dust and smoke. One ring of particles flies on the GPU from the
// moment it is thrown: an event only writes a few dozen instance records, and every kind
// draws in the same call (premultiplied, so glowing and opaque grains mix).
import * as T from "three";
import { atmos, hazeGLSL } from "./atmosphere.js";

const MAX = 1600,
  STAINS = 72;
const v = new T.Vector3(),
  w = new T.Vector3(),
  side = new T.Vector3(),
  up = new T.Vector3();

/** Eight 128 px cells: puff, billow, drop, streak, splinter, clod, flame, speck. */
function atlas() {
  const S = 128,
    c = document.createElement("canvas");
  c.width = S * 4;
  c.height = S * 2;
  const g = c.getContext("2d");
  let seed = 7;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const soft = (x, y, r, a, shade = 255) => {
    const f = g.createRadialGradient(x, y, 0, x, y, r);
    f.addColorStop(0, `rgba(${shade},${shade},${shade},${a})`);
    f.addColorStop(0.5, `rgba(${shade},${shade},${shade},${a * 0.42})`);
    f.addColorStop(1, `rgba(${shade},${shade},${shade},0)`);
    g.fillStyle = f;
    g.fillRect(x - r, y - r, r * 2, r * 2);
  };
  const cell = (i, draw) => {
    g.save();
    g.beginPath();
    g.rect((i % 4) * S, (i >> 2) * S, S, S);
    g.clip();
    g.translate(((i % 4) + 0.5) * S, ((i >> 2) + 0.5) * S);
    draw();
    g.restore();
  };
  // Puffs are heaps of soft lobes, lit from above.
  for (const [i, n, spread, size] of [
    [0, 30, 27, 24],
    [1, 46, 33, 17],
  ])
    cell(i, () => {
      for (let k = 0; k < n; k++) {
        const a = rnd() * 6.28,
          r = spread * Math.sqrt(rnd()),
          y = Math.sin(a) * r;
        soft(
          Math.cos(a) * r,
          y,
          size * (0.55 + 0.6 * rnd()),
          0.24,
          Math.round(185 - y * 1.7 + rnd() * 20),
        );
      }
    });
  cell(2, () => {
    soft(0, 0, 34, 1);
    g.fillStyle = "#fff";
    g.beginPath();
    g.ellipse(0, 0, 24, 15, 0, 0, 7);
    g.fill();
  });
  cell(3, () => {
    const f = g.createLinearGradient(-60, 0, 60, 0);
    f.addColorStop(0, "rgba(255,255,255,0)");
    f.addColorStop(0.75, "rgba(255,255,255,.9)");
    f.addColorStop(1, "rgba(255,255,255,0)");
    g.fillStyle = f;
    for (let k = 0; k < 7; k++) {
      g.globalAlpha = 0.35;
      g.fillRect(-60, -7 + k, 120, 14 - k * 2);
    }
  });
  cell(4, () => {
    g.fillStyle = "#fff";
    g.beginPath();
    g.moveTo(-56, 3);
    g.lineTo(-20, -9);
    g.lineTo(38, -7);
    g.lineTo(58, -1);
    g.lineTo(24, 8);
    g.lineTo(-32, 9);
    g.fill();
    g.fillStyle = "rgba(90,90,90,.7)";
    g.fillRect(-40, 1, 84, 4);
  });
  cell(5, () => {
    g.fillStyle = "#fff";
    g.beginPath();
    for (let k = 0; k < 9; k++) {
      const a = (k / 9) * 6.28,
        r = 32 + 18 * rnd();
      g.lineTo(Math.cos(a) * r, Math.sin(a) * r);
    }
    g.fill();
    g.fillStyle = "rgba(70,70,70,.6)";
    g.beginPath();
    g.moveTo(-40, 8);
    g.lineTo(44, 2);
    g.lineTo(20, 46);
    g.lineTo(-26, 42);
    g.fill();
  });
  cell(6, () => {
    for (let k = 0; k < 22; k++) {
      const t = k / 22;
      soft(
        (rnd() - 0.5) * 26 * (1 - t),
        44 - t * 88,
        25 * (1 - t * 0.72),
        0.32,
      );
    }
  });
  cell(7, () => soft(0, 0, 30, 1));
  const t = new T.CanvasTexture(c);
  t.flipY = false;
  t.minFilter = T.LinearMipmapLinearFilter;
  return t;
}

/** Splashes for the ground: a dark pool and flung drops, four of them. */
function splashes() {
  const S = 128,
    c = document.createElement("canvas");
  c.width = S * 4;
  c.height = S;
  const g = c.getContext("2d");
  let seed = 99;
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  for (let i = 0; i < 4; i++) {
    g.fillStyle = "#fff";
    for (let k = 0; k < 60; k++) {
      const a = rnd() * 6.28,
        q = rnd(),
        d = q * q * 54,
        r = (1 - q) * 9 * rnd() + 1;
      g.beginPath();
      g.ellipse(
        (i + 0.5) * S + Math.cos(a) * d,
        S / 2 + Math.sin(a) * d,
        r * (1 + q),
        r,
        a,
        0,
        7,
      );
      g.fill();
    }
  }
  const t = new T.CanvasTexture(c);
  t.flipY = false;
  return t;
}

const dynamic = (n, size) =>
  new T.InstancedBufferAttribute(new Float32Array(n * size), size).setUsage(
    T.DynamicDrawUsage,
  );

export class Effects {
  constructor(scene) {
    this.scene = scene;
    this.time = 0;
    this.head = 0;
    this.stainHead = 0;
    this.dirty = [MAX, -1];
    /** Set to (x, z) => height so that grains land and blood stains the ground. */
    this.ground = null;
    this.dustColor = new T.Color(0.62, 0.5, 0.35);
    const quad = new T.PlaneGeometry(1, 1);
    const g = (this.geometry = new T.InstancedBufferGeometry());
    g.index = quad.index;
    g.setAttribute("position", quad.attributes.position);
    this.a = {
      born: dynamic(MAX, 4), // position, birth
      flight: dynamic(MAX, 4), // velocity, life
      form: dynamic(MAX, 4), // size at birth, size at death, cell, seed
      tint: dynamic(MAX, 4), // colour, opacity
      way: dynamic(MAX, 4), // gravity, drag, stretch, floor
      glow: dynamic(MAX, 1), // 0 lit, 1 its own light
    };
    // Ranges pile up until the renderer has really sent them.
    this.a.glow.onUpload(() => (this.dirty = [MAX, -1]));
    this.a.born.array.fill(-1e6);
    for (const [k, a] of Object.entries(this.a)) g.setAttribute(k, a);
    g.instanceCount = MAX;
    this.uniforms = {
      now: { value: 0 },
      map: { value: atlas() },
      sun: { value: new T.Color(1, 1, 1) },
      sky: { value: new T.Color(0.4, 0.45, 0.5) },
      breeze: { value: new T.Vector3(0.5, 0, 0.28) },
      atmos: { value: atmos },
    };
    this.material = new T.ShaderMaterial({
      uniforms: this.uniforms,
      transparent: true,
      depthWrite: false,
      premultipliedAlpha: true,
      blending: T.CustomBlending,
      blendSrc: T.OneFactor,
      blendDst: T.OneMinusSrcAlphaFactor,
      vertexShader: `attribute vec4 born, flight, form, tint, way; attribute float glow;
uniform float now; uniform vec3 breeze;
varying vec2 at; varying vec4 color; varying vec3 ray; varying float shine, clear;
void main() {
  float t = now - born.w, k = t / flight.w;
  if (t < 0. || k >= 1.) { gl_Position = vec4(2., 2., 2., 1.); return; }
  float drag = way.y;
  float run = drag > .01 ? (1. - exp(-drag * t)) / drag : t;
  vec3 p = born.xyz + flight.xyz * run;
  vec3 vel = flight.xyz * exp(-drag * t);
  // Light things take the wind; heavy ones fall.
  p.xz += breeze.xz * max(0., 1. - way.x * .5) * t * t / (t + 1.6);
  p.y -= .5 * way.x * t * t; vel.y -= way.x * t;
  float size = mix(form.x, form.y, 1. - pow(1. - k, 2.2));
  bool down = p.y < way.w + .015;
  if (down) { p.y = way.w + .015; vel *= .02; }
  vec4 eye = viewMatrix * vec4(p, 1.);
  vec2 c = position.xy; float turn = form.w * 6.283;
  vec2 axis = vec2(cos(turn), sin(turn));
  float length_ = 1.;
  if (way.z > 0.) {
    vec2 s = (viewMatrix * vec4(vel, 0.)).xy; float speed = length(s);
    if (speed > .05) axis = s / speed;
    length_ = 1. + way.z * speed;
  } else if (form.z > 3.5 && form.z < 5.5) { turn += t * (form.w - .5) * (down ? 0. : 46.); axis = vec2(cos(turn), sin(turn)); }
  else if (form.z < 1.5) { turn += t * (form.w - .5) * .9; axis = vec2(cos(turn), sin(turn)); }
  if (form.z > 5.5 && form.z < 6.5) axis = vec2(1., 0.);
  vec2 q = axis * c.x * length_ + vec2(-axis.y, axis.x) * c.y;
  eye.xy += q * size;
  ray = (vec4(eye.xyz, 0.) * viewMatrix).xyz;
  // Soft where a puff would cut the ground.
  clear = form.z < 1.5 ? smoothstep(-.02, .3 * size, cameraPosition.y + ray.y - way.w) : 1.;
  at = (vec2(mod(form.z, 4.), floor(form.z / 4.)) + .02 + .96 * (vec2(c.x, -c.y) + .5)) / vec2(4., 2.);
  float fade = form.z < 1.5 ? smoothstep(0., .08, k) * pow(1. - k, 1.05) : 1. - smoothstep(.75, 1., k);
  color = vec4(tint.rgb, tint.a * fade); shine = glow;
  if (glow > .5 && form.z < 3.5) color.rgb *= mix(1., .28, k) * vec3(1., 1. - .35 * k, 1. - .6 * k);
  gl_Position = projectionMatrix * eye;
}`,
      fragmentShader: `${hazeGLSL}
uniform sampler2D map; uniform vec3 sun, sky;
varying vec2 at; varying vec4 color; varying vec3 ray; varying float shine, clear;
void main() {
  vec4 s = texture2D(map, at);
  float a = s.a * color.a * clear * smoothstep(.25, .9, length(ray));
  if (a < .003) discard;
  vec3 body = color.rgb * s.rgb / max(s.a, .001) * s.a;
  body = shine > .5 ? color.rgb * s.a : color.rgb * s.rgb;
  vec3 lit = shine > .5 ? body : body * (sky + sun * .24);
  if (shine < .5) lit = haze(lit, ray, cameraPosition.y);
  gl_FragColor = vec4(lit, 1.);
#include <tonemapping_fragment>
#include <colorspace_fragment>
  gl_FragColor = vec4(gl_FragColor.rgb * a, shine > .5 ? 0. : a);
}`,
    });
    this.mesh = new T.Mesh(g, this.material);
    this.mesh.frustumCulled = false;
    this.mesh.renderOrder = 1000;
    scene.add(this.mesh);

    // Blood on the ground.
    const sg = (this.stainGeometry = new T.InstancedBufferGeometry());
    const flat = new T.PlaneGeometry(1, 1).rotateX(-Math.PI / 2);
    sg.index = flat.index;
    sg.setAttribute("position", flat.attributes.position);
    sg.setAttribute("uv", flat.attributes.uv);
    this.s = {
      spot: dynamic(STAINS, 4), // position, birth
      lay: dynamic(STAINS, 4), // slope x, slope z, size, seed
    };
    this.s.spot.array.fill(-1e6);
    for (const [k, a] of Object.entries(this.s)) sg.setAttribute(k, a);
    sg.instanceCount = STAINS;
    this.stainMaterial = new T.ShaderMaterial({
      uniforms: { ...this.uniforms, map: { value: splashes() } },
      transparent: true,
      depthWrite: false,
      polygonOffset: true,
      polygonOffsetFactor: -4,
      polygonOffsetUnits: -4,
      vertexShader: `attribute vec4 spot, lay; uniform float now;
varying vec2 at; varying float age; varying vec3 ray;
void main() {
  age = now - spot.w;
  if (age < 0. || age > 90.) { gl_Position = vec4(2., 2., 2., 1.); return; }
  float t = lay.w * 6.283, s = lay.z * smoothstep(-.1, .5, age);
  vec2 q = mat2(cos(t), sin(t), -sin(t), cos(t)) * position.xz * s;
  vec3 p = spot.xyz + vec3(q.x, dot(q, lay.xy) + .012, q.y);
  vec4 eye = viewMatrix * vec4(p, 1.);
  ray = p - cameraPosition;
  at = vec2((floor(fract(lay.w * 7.) * 4.) + uv.x) * .25, uv.y);
  gl_Position = projectionMatrix * eye;
}`,
      fragmentShader: `${hazeGLSL}
uniform sampler2D map; uniform vec3 sun, sky;
varying vec2 at; varying float age; varying vec3 ray;
void main() {
  float a = texture2D(map, at).a * .78 * (1. - smoothstep(55., 90., age));
  vec3 c = mix(vec3(.20, .012, .008), vec3(.075, .018, .012), smoothstep(0., 25., age)) * (sky + sun * .24);
  gl_FragColor = vec4(haze(c, ray, cameraPosition.y), a);
#include <tonemapping_fragment>
#include <colorspace_fragment>
}`,
    });
    this.stains = new T.Mesh(sg, this.stainMaterial);
    this.stains.frustumCulled = false;
    this.stains.renderOrder = 3;
    scene.add(this.stains);

    // One light for steel on steel. It always exists: adding lights recompiles materials.
    this.flash = new T.PointLight(0xffc27a, 0, 5, 2);
    scene.add(this.flash);
    this.flashAge = 9;
    this.flashPower = 0;
  }

  /** Writes one particle. */
  throw(
    p,
    velocity,
    life,
    size0,
    size1,
    cell,
    color,
    alpha,
    gravity,
    drag,
    stretch,
    glow = 0,
    floor = null,
  ) {
    const i = this.head;
    this.head = (i + 1) % MAX;
    const { born, flight, form, tint, way } = this.a;
    born.setXYZW(i, p.x, p.y, p.z, this.time);
    flight.setXYZW(i, velocity.x, velocity.y, velocity.z, life);
    form.setXYZW(i, size0, size1, cell, Math.random());
    tint.setXYZW(i, color.r, color.g, color.b, alpha);
    way.setXYZW(i, gravity, drag, stretch, floor ?? this.floor);
    this.a.glow.setX(i, glow);
    this.dirty[0] = Math.min(this.dirty[0], i);
    this.dirty[1] = Math.max(this.dirty[1], i);
  }
  stain(x, z, size) {
    if (!this.ground) return;
    const i = this.stainHead;
    this.stainHead = (i + 1) % STAINS;
    const y = this.ground(x, z),
      e = 0.3;
    this.s.spot.setXYZW(i, x, y, z, this.time + 0.25);
    this.s.lay.setXYZW(
      i,
      (this.ground(x + e, z) - y) / e,
      (this.ground(x, z + e) - y) / e,
      size,
      Math.random(),
    );
    this.s.spot.needsUpdate = this.s.lay.needsUpdate = true;
  }

  /**
   * kind: "blood" | "sparks" | "splinters" | "dust" | "impact" | "smoke" | "flame".
   * position and direction are [x, y, z]; the direction is where the grains fly (the blow's
   * own direction for blood), null for all round. strength 1 is an ordinary event.
   */
  emit(kind, position, direction = null, strength = 1) {
    const p = v.fromArray(position);
    this.floor = this.ground ? this.ground(p.x, p.z) : -1e3;
    const r = Math.random;
    const d = direction ? w.fromArray(direction).normalize() : null;
    if (d) {
      side.set(-d.z, 0, d.x);
      if (side.lengthSq() < 1e-4) side.set(1, 0, 0);
      side.normalize();
      up.crossVectors(d, side);
    }
    const s = strength;
    const vel = new T.Vector3();
    /** A velocity in a cone about the direction, or over the upper half. */
    const cone = (speed, wide) => {
      if (!d) {
        const a = r() * 6.283,
          y = r();
        return vel
          .set(Math.cos(a) * (1 - y * 0.5), y, Math.sin(a) * (1 - y * 0.5))
          .multiplyScalar(speed);
      }
      const a = r() * 6.283,
        q = Math.sqrt(r()) * wide;
      return vel
        .copy(d)
        .addScaledVector(side, Math.cos(a) * q)
        .addScaledVector(up, Math.sin(a) * q)
        .normalize()
        .multiplyScalar(speed);
    };
    const at = new T.Vector3();
    const near = (q) =>
      at.set(
        p.x + (r() - 0.5) * q,
        p.y + (r() - 0.5) * q,
        p.z + (r() - 0.5) * q,
      );
    if (kind === "blood") {
      const c = new T.Color();
      for (let i = Math.round(15 * s); i > 0; i--) {
        c.setRGB(0.2 + r() * 0.08, 0.012, 0.01);
        this.throw(
          near(0.07),
          cone(1 + r() * 3.4 * Math.sqrt(s), 0.65),
          0.55 + r() * 0.5,
          0.014 + r() * 0.026,
          0.01,
          2,
          c,
          0.95,
          9.8,
          0.5,
          0.5,
        );
      }
      c.setRGB(0.15, 0.012, 0.01);
      for (let i = Math.round(4 * s); i > 0; i--)
        this.throw(
          near(0.06),
          cone(0.5 + r() * 0.9, 0.8),
          0.28 + r() * 0.2,
          0.09,
          0.32 + r() * 0.14,
          0,
          c,
          0.34,
          1.6,
          3,
          0,
        );
      const reach = 0.35 + r() * 0.75;
      this.stain(
        p.x + (d ? d.x : r() - 0.5) * reach,
        p.z + (d ? d.z : r() - 0.5) * reach,
        (0.38 + r() * 0.4) * Math.sqrt(s),
      );
      if (s > 1.4)
        this.stain(p.x + (r() - 0.5) * 0.7, p.z + (r() - 0.5) * 0.7, 0.9);
    } else if (kind === "sparks") {
      const c = new T.Color();
      for (let i = Math.round(20 * s); i > 0; i--) {
        c.setRGB(3.4, 2 + r() * 0.7, 0.75 + r() * 0.5);
        this.throw(
          near(0.03),
          cone(2 + r() * 5.5, 0.9),
          0.12 + r() * r() * 0.5,
          0.011 + r() * 0.009,
          0.005,
          3,
          c,
          1,
          8,
          1.4,
          1.1,
          1,
        );
      }
      c.setRGB(1.9, 1.5, 1);
      this.throw(p, vel.set(0, 0, 0), 0.07, 0.22, 0.3, 7, c, 0.85, 0, 0, 0, 1);
      this.flash.position.copy(p);
      if (d) this.flash.position.addScaledVector(d, 0.12);
      this.flashAge = 0;
      this.flashPower = 3.2 * s;
    } else if (kind === "splinters") {
      const c = new T.Color();
      for (let i = Math.round(15 * s); i > 0; i--) {
        const k = 0.7 + r() * 0.5;
        c.setRGB(0.52 * k, 0.37 * k, 0.21 * k);
        this.throw(
          near(0.09),
          cone(1.3 + r() * 3.6, 0.9),
          0.7 + r() * 0.8,
          0.02 + r() * 0.05,
          0.02 + r() * 0.04,
          4,
          c,
          1,
          9.8,
          0.9,
          0,
        );
      }
      c.setRGB(0.5, 0.4, 0.28);
      for (let i = 0; i < 3; i++)
        this.throw(
          near(0.1),
          cone(0.5 + r() * 0.7, 1),
          0.45 + r() * 0.3,
          0.1,
          0.42,
          0,
          c,
          0.2,
          0.4,
          2.5,
          0,
        );
    } else if (kind === "dust") {
      for (let i = Math.max(1, Math.round(5 * s)); i > 0; i--) {
        near(0.3 * Math.sqrt(s)).y = this.ground
          ? this.floor + 0.05 + r() * 0.08
          : p.y;
        const a = r() * 6.283,
          q = (0.25 + r() * 0.55) * Math.sqrt(s);
        vel.set(Math.cos(a) * q, 0.14 + r() * 0.34 * s, Math.sin(a) * q);
        if (d) vel.addScaledVector(d, 0.5 * s);
        this.throw(
          at,
          vel,
          0.8 + r() * 1.1 * Math.sqrt(s),
          0.2,
          (0.8 + r() * 0.7) * Math.sqrt(s),
          r() < 0.5 ? 0 : 1,
          this.dustColor,
          Math.min(0.6, 0.3 + 0.08 * s),
          -0.03,
          1.7,
          0,
        );
      }
    } else if (kind === "impact") {
      const c = this.dustColor;
      const dark = new T.Color(c.r * 0.55, c.g * 0.52, c.b * 0.48);
      // The splash of earth, the skirt that runs out along the ground, and the hanging cloud.
      for (let i = Math.round(20 * s); i > 0; i--) {
        const a = r() * 6.283,
          q = 1 + r() * 2.6;
        vel.set(Math.cos(a) * q, 5 + r() * 6.5, Math.sin(a) * q);
        this.throw(
          near(0.6),
          vel,
          1.2 + r() * 1.3,
          0.8,
          3.2 + r() * 2,
          1,
          dark,
          0.85,
          4.2,
          1.7,
          0,
        );
      }
      for (let i = Math.round(24 * s); i > 0; i--) {
        const a = r() * 6.283,
          q = 4 + r() * 5.5;
        vel.set(Math.cos(a) * q, 0.4 + r() * 0.9, Math.sin(a) * q);
        near(0.8).y = this.floor + 0.25;
        this.throw(
          at,
          vel,
          2.2 + r() * 2.4,
          0.9,
          3.8 + r() * 2.2,
          r() < 0.4 ? 0 : 1,
          c,
          0.7,
          -0.02,
          2.1,
          0,
        );
      }
      for (let i = Math.round(9 * s); i > 0; i--) {
        vel.set((r() - 0.5) * 1.6, 0.8 + r() * 1.7, (r() - 0.5) * 1.6);
        this.throw(
          near(1.6),
          vel,
          4 + r() * 4,
          1.2,
          4.8 + r() * 2.6,
          1,
          c,
          0.5,
          -0.04,
          0.8,
          0,
        );
      }
      const stone = new T.Color();
      for (let i = Math.round(34 * s); i > 0; i--) {
        const a = r() * 6.283,
          q = 1.5 + r() * 6;
        const k = 0.6 + r() * 0.5;
        stone.setRGB(0.42 * k, 0.35 * k, 0.27 * k);
        vel.set(Math.cos(a) * q, 3 + r() * 8.5, Math.sin(a) * q);
        this.throw(
          near(0.6),
          vel,
          1.6 + r() * 1.6,
          0.05 + r() * r() * 0.24,
          0.05 + r() * 0.12,
          5,
          stone,
          1,
          9.8,
          0.12,
          0,
        );
      }
    } else if (kind === "smoke") {
      const c = new T.Color();
      for (let i = Math.max(1, Math.round(2 * s)); i > 0; i--) {
        const k = 0.16 + r() * 0.12;
        c.setRGB(k, k * 0.97, k * 0.93);
        vel.set((r() - 0.5) * 0.22, 0.75 + r() * 0.5, (r() - 0.5) * 0.22);
        this.throw(
          near(0.16),
          vel,
          4 + r() * 3.5,
          0.18,
          1.5 + r() * 0.9,
          1,
          c,
          0.2,
          -0.03,
          0.35,
          0,
        );
      }
    } else if (kind === "flame") {
      const c = new T.Color(2.6, 1.05 + r() * 0.3, 0.26);
      vel.set((r() - 0.5) * 0.18, 0.55 + r() * 0.5, (r() - 0.5) * 0.18);
      this.throw(
        near(0.2),
        vel,
        0.4 + r() * 0.35,
        (0.2 + r() * 0.12) * s,
        0.07 * s,
        6,
        c,
        0.55,
        -0.6,
        0.4,
        0,
        1,
      );
    }
  }

  /** Sunlight and sky for lit grains; Field calls it when the light changes. */
  light(sunColor, skyColor) {
    this.uniforms.sun.value.copy(sunColor);
    this.uniforms.sky.value.copy(skyColor);
  }
  update(dt, camera) {
    this.camera = camera;
    this.time += dt;
    this.uniforms.now.value = this.time;
    this.flashAge += dt;
    this.flash.intensity =
      this.flashAge < 0.11 ? this.flashPower * (1 - this.flashAge / 0.11) : 0;
    const [from, to] = this.dirty;
    if (to >= 0) {
      for (const a of Object.values(this.a)) {
        a.clearUpdateRanges();
        a.addUpdateRange(from * a.itemSize, (to - from + 1) * a.itemSize);
        a.needsUpdate = true;
      }
    }
  }
  dispose() {
    this.mesh.removeFromParent();
    this.stains.removeFromParent();
    this.flash.removeFromParent();
    this.flash.dispose();
    this.geometry.dispose();
    this.stainGeometry.dispose();
    this.material.dispose();
    this.stainMaterial.dispose();
    this.uniforms.map.value.dispose();
    this.stainMaterial.uniforms.map.value.dispose();
  }
}

/** Motes that hang in the sunlight round the camera; they wrap, so they never run out. */
export class Motes {
  constructor(scene, count = 420) {
    const g = new T.BufferGeometry(),
      p = new Float32Array(count * 3);
    for (let i = 0; i < p.length; i++) p[i] = Math.random() * 18;
    g.setAttribute("position", new T.BufferAttribute(p, 3));
    this.uniforms = {
      now: { value: 0 },
      color: { value: new T.Color() },
      atmos: { value: atmos },
      scale: { value: 1 },
    };
    this.points = new T.Points(
      g,
      new T.ShaderMaterial({
        uniforms: this.uniforms,
        transparent: true,
        depthWrite: false,
        vertexShader: `uniform float now, scale; uniform vec4 atmos[4]; varying float a;
void main() {
  vec3 drift = vec3(.34, -.03, .19) * now + .35 * vec3(sin(now * .31 + position.y * 2.), sin(now * .23 + position.x * 3.), cos(now * .27 + position.z * 2.));
  vec3 p = mod(position + drift - cameraPosition, 18.) - 9.;
  float d = length(p);
  vec4 eye = viewMatrix * vec4(p + cameraPosition, 1.);
  gl_Position = projectionMatrix * eye;
  float toward = max(0., dot(p / d, atmos[0].xyz));
  a = smoothstep(9., 5., d) * smoothstep(.5, 1.6, d) * (.05 + .55 * pow(toward, 5.));
  gl_PointSize = clamp(scale * (.5 + fract(position.x * 7.3)) / d, 1., 4.);
}`,
        fragmentShader: `uniform vec3 color; varying float a;
void main() {
  float r = length(gl_PointCoord - .5);
  gl_FragColor = vec4(color, a * smoothstep(.5, .1, r));
#include <tonemapping_fragment>
#include <colorspace_fragment>
}`,
      }),
    );
    this.points.frustumCulled = false;
    this.points.renderOrder = 1001;
    scene.add(this.points);
  }
  update(dt, sunColor, height) {
    this.uniforms.now.value += dt;
    this.uniforms.color.value.copy(sunColor).multiplyScalar(0.3);
    this.uniforms.scale.value = height / 130;
  }
  dispose() {
    this.points.removeFromParent();
    this.points.geometry.dispose();
    this.points.material.dispose();
  }
}
