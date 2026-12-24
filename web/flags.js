// Banners and pennons: the arms painted on them and the wind that moves them.
import * as T from "three";
import { wind } from "./surfaces.js";

/** The arms: gules and argent crosses, a green field with a crescent, undyed linen. */
function heraldry() {
  const W = 256,
    HH = 512,
    c = document.createElement("canvas");
  c.width = W * 4;
  c.height = HH * 2;
  const g = c.getContext("2d");
  const cloth = (x, y, w, h, color) => {
    g.fillStyle = color;
    g.fillRect(x, y, w, h);
  };
  const cross = (x, y, s, w, color) => {
    g.fillStyle = color;
    // Potent arms: a bar across each end.
    g.fillRect(x - w / 2, y - s, w, s * 2);
    g.fillRect(x - s, y - w / 2, s * 2, w);
    for (const [a, b] of [
      [0, -1],
      [0, 1],
      [-1, 0],
      [1, 0],
    ])
      g.fillRect(
        x + a * s - (b ? w * 1.25 : w / 2),
        y + b * s - (a ? w * 1.25 : w / 2),
        b ? w * 2.5 : w,
        a ? w * 2.5 : w,
      );
  };
  const crescent = (x, y, r, color, field) => {
    g.fillStyle = color;
    g.beginPath();
    g.arc(x, y, r, 0, 7);
    g.fill();
    g.fillStyle = field;
    g.beginPath();
    g.arc(x + r * 0.3, y - r * 0.24, r * 0.82, 0, 7);
    g.fill();
  };
  // Crusaders: linen with a red cross potent between crosslets, red chief and hem.
  cloth(0, 0, W, HH, "#c9bb9d");
  cross(W / 2, 215, 78, 27, "#8e2417");
  for (const [a, b] of [
    [-1, -1],
    [1, -1],
    [-1, 1],
    [1, 1],
  ])
    cross(W / 2 + a * 62, 215 + b * 66, 15, 8, "#8e2417");
  cloth(0, 0, W, 44, "#8e2417");
  cloth(0, 380, W, 30, "#8e2417");
  // Saracens: green with a gold crescent, bands of script-like tracery.
  cloth(W, 0, W, HH, "#1d4b3c");
  cloth(W, 0, W, 40, "#b48c43");
  cloth(W, 372, W, 34, "#b48c43");
  crescent(W * 1.5 - 8, 200, 66, "#c9a35a", "#1d4b3c");
  g.strokeStyle = "#1d4b3c";
  g.lineWidth = 5;
  g.lineJoin = "round";
  for (const y of [20, 389]) {
    g.beginPath();
    for (let x = 6; x < W; x += 7)
      g.lineTo(W + x, y + Math.sin(x * 0.9) * 8 * Math.cos(x * 0.31));
    g.stroke();
  }
  // Nobody's: weathered linen with an ochre border.
  cloth(W * 2, 0, W, HH, "#b9a681");
  g.strokeStyle = "#8a6a38";
  g.lineWidth = 12;
  g.strokeRect(W * 2 + 16, 16, W - 32, 400);
  // Pennons, laid along x in the lower half.
  for (const [i, a, b] of [
    [0, "#8e2417", "#c9bb9d"],
    [1, "#1d4b3c", "#c9a35a"],
    [2, "#b9a681", "#8a6a38"],
  ]) {
    cloth(i * W, HH, W, HH, a);
    cloth(i * W, HH + HH * 0.42, W, HH * 0.16, b);
  }
  // Swallow tails and pennon points are cut, not painted.
  g.globalCompositeOperation = "destination-out";
  g.beginPath();
  for (let i = 0; i < 3; i++) {
    g.moveTo(i * W, HH);
    g.lineTo(i * W + W / 2, HH - 88);
    g.lineTo((i + 1) * W, HH);
    g.moveTo((i + 1) * W, HH);
    g.lineTo((i + 1) * W, HH * 2);
    g.lineTo(i * W, HH * 2);
    g.lineTo((i + 1) * W - 6, HH * 1.5);
    g.lineTo(i * W, HH);
  }
  g.fill();
  g.globalCompositeOperation = "source-atop";
  // Sun-faded, stained, seamed.
  for (let i = 0; i < 260; i++) {
    const x = (i * 197) % c.width,
      y = (i * 331) % c.height,
      r = 14 + ((i * 53) % 60);
    const s = g.createRadialGradient(x, y, 0, x, y, r);
    const dark = i % 3;
    s.addColorStop(0, dark ? "rgba(58,40,22,.09)" : "rgba(255,240,205,.08)");
    s.addColorStop(1, "rgba(60,40,20,0)");
    g.fillStyle = s;
    g.fillRect(x - r, y - r, r * 2, r * 2);
  }
  g.fillStyle = "rgba(40,28,16,.20)";
  for (let i = 0; i < 3; i++) g.fillRect(i * W + W * 0.5, 0, 2, HH);
  const t = new T.CanvasTexture(c);
  t.colorSpace = T.SRGBColorSpace;
  t.anisotropy = 4;
  t.flipY = false;
  return t;
}

/** Every banner and pennon in one draw: the wind and the owner's arms live in the shader. */
export class Flags {
  constructor(scene, list) {
    this.map = heraldry();
    const g = new T.PlaneGeometry(1, 1, 10, 18);
    const n = Math.max(1, list.length);
    this.look = new T.InstancedBufferAttribute(new Float32Array(n * 3), 3);
    g.setAttribute("look", this.look);
    this.material = new T.MeshStandardMaterial({
      map: this.map,
      side: T.DoubleSide,
      shadowSide: T.DoubleSide,
      alphaTest: 0.5,
      alphaToCoverage: true,
      roughness: 0.92,
    });
    const move = `
 float free, u01 = uv.x, v01 = 1. - uv.y;
 vec3 seat = instanceMatrix[3].xyz;
 float gust = .55 + .45 * sin(windTime * .6 - dot(seat.xz, vec2(.05, .037)));
 float phase = windTime * 3.1 + dot(seat.xz, vec2(1.7, 2.3));
 if (look.y < .5) {
   // A banner hangs from its yard: still at the top, lifting and rippling toward the hem.
   free = v01 * v01;
   float wave = sin(v01 * 5.5 - phase + u01 * 1.8) * .55 + sin(v01 * 11. - phase * 1.7 - u01 * 2.6) * .22;
   transformed = vec3((u01 - .5) * 1.12 * (1. - .05 * v01), -v01 * 2.35 * (1. - .06 * gust * v01), free * (.10 + .34 * gust) + v01 * wave * (.08 + .11 * gust) + .045 * sin(u01 * 15.7 + v01 * 2.) * (.35 + .65 * v01));
 } else {
   // A pennon streams from its pole.
   free = u01;
   float wave = sin(u01 * 7. - phase * 1.9) * .5 + sin(u01 * 13. - phase * 2.7 + v01 * 2.) * .2;
   transformed = vec3(.03 + u01 * 1.05, (.5 - v01) * .42 - free * free * (.42 - .34 * gust), free * wave * .15);
 }`;
    const patch = (s) => {
      s.uniforms.windTime = wind;
      s.vertexShader = s.vertexShader
        .replace(
          "#include <common>",
          "#include <common>\nattribute vec3 look; uniform float windTime; varying vec3 vCloth;",
        )
        .replace(
          "#include <uv_vertex>",
          `#include <uv_vertex>
 vMapUv = vec2((look.x + clamp(uv.x, .01, .99)) * .25, (look.y + clamp(1. - uv.y, .005, .995)) * .5);`,
        )
        .replace("#include <begin_vertex>", "#include <begin_vertex>\n" + move)
        .replace(
          "#include <project_vertex>",
          "#include <project_vertex>\n vCloth = (modelViewMatrix * instanceMatrix * vec4(transformed, 1.)).xyz;",
        );
    };
    this.material.onBeforeCompile = (s) => {
      patch(s);
      s.fragmentShader = s.fragmentShader
        .replace("#include <common>", "#include <common>\nvarying vec3 vCloth;")
        .replace(
          "#include <normal_fragment_begin>",
          `float faceDirection = gl_FrontFacing ? 1. : -1.;
 // The cloth's own folds light it.
 vec3 normal = normalize(cross(dFdx(vCloth), dFdy(vCloth)));
 vec3 nonPerturbedNormal = normal;`,
        )
        .replace(
          "#include <lights_fragment_end>",
          `#include <lights_fragment_end>
#if NUM_SUN_LIGHTS > 0
 reflectedLight.directDiffuse += diffuseColor.rgb * sunLights[0].color * max(0., -dot(normal, sunLights[0].direction)) * .13;
#endif`,
        );
    };
    this.depth = new T.MeshDepthMaterial({
      map: this.map,
      alphaTest: 0.5,
      side: T.DoubleSide,
    });
    this.depth.onBeforeCompile = (s) => patch(s);
    this.mesh = new T.InstancedMesh(g, this.material, n);
    this.mesh.customDepthMaterial = this.depth;
    this.mesh.count = list.length;
    this.mesh.castShadow = this.mesh.receiveShadow = true;
    this.mesh.frustumCulled = false;
    const o = new T.Object3D();
    list.forEach((f, i) => {
      o.position.set(f.x, f.y, f.z);
      o.rotation.set(0, f.yaw, 0);
      if (f.kind === "pennon") {
        // Pennons fly down the wind whatever they are pitched on.
        o.rotation.y = 0.5 + Math.sin(f.x + f.z) * 0.25;
      } else
        o.position.add(
          new T.Vector3(Math.sin(f.yaw), 0, Math.cos(f.yaw)).multiplyScalar(
            0.07 * f.size,
          ),
        );
      o.scale.setScalar(f.size);
      o.updateMatrix();
      this.mesh.setMatrixAt(i, o.matrix);
      this.look.setXYZ(i, f.team, f.kind === "pennon" ? 1 : 0, 0);
    });
    scene.add(this.mesh);
  }
  setTeam(i, team) {
    if (this.look.getX(i) === team) return;
    this.look.setX(i, team);
    this.look.needsUpdate = true;
  }
  dispose() {
    this.mesh.geometry.dispose();
    this.mesh.dispose();
    this.material.dispose();
    this.depth.dispose();
    this.map.dispose();
  }
}
