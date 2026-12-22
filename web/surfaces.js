// The scenery's shared resources: texture arrays, the leaf atlas, the Blender kit and the
// two materials that draw all of it. Loaded once, shared by every Field.
import * as T from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { MeshoptDecoder } from "three/addons/libs/meshopt_decoder.module.js";
import "./atmosphere.js";

/** "high", "medium" or "low": integrated and mobile GPUs start low. */
export const quality = (() => {
  const asked = new URLSearchParams(globalThis.location?.search ?? "").get(
    "quality",
  );
  if (["high", "medium", "low"].includes(asked)) return asked;
  try {
    const gl = document.createElement("canvas").getContext("webgl2");
    const info = gl.getExtension("WEBGL_debug_renderer_info");
    const name = gl.getParameter(
      info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER,
    );
    gl.getExtension("WEBGL_lose_context")?.loseContext();
    if (/swiftshader|llvmpipe|mali|adreno|powervr|videocore/i.test(name))
      return "low";
    if (/intel|apple|radeon(\(tm\))? (vega|graphics)/i.test(name))
      return "medium";
  } catch {
    return "low";
  }
  return "high";
})();
export const settings = {
  high: {
    texture: 1024,
    grass: 1,
    shadow: 2048,
    range: 130,
    lod: 1,
    layers: 3,
  },
  medium: {
    texture: 512,
    grass: 0.45,
    shadow: 1536,
    range: 90,
    lod: 0.7,
    layers: 2,
  },
  low: {
    texture: 512,
    grass: 0.16,
    shadow: 1024,
    range: 55,
    lod: 0.45,
    layers: 2,
  },
}[quality];

export const DYE = 64;
/** The shared clock of everything the wind moves. */
export const wind = { value: 0 };

const root = "scenery/";
async function pixels(name, w, h) {
  const blob = await (await fetch(root + name)).blob();
  const bitmap = await createImageBitmap(blob);
  const canvas =
    typeof OffscreenCanvas === "undefined"
      ? Object.assign(document.createElement("canvas"), { width: w, height: h })
      : new OffscreenCanvas(w, h);
  const g = canvas.getContext("2d", { willReadFrequently: true });
  g.imageSmoothingQuality = "high";
  g.drawImage(bitmap, 0, 0, w, h);
  bitmap.close();
  return new Uint32Array(g.getImageData(0, 0, w, h).data.buffer);
}

/** Two arrays: albedo with height in alpha, and normal x, y with height. Rows run upward. */
async function layers(list, size) {
  const area = size * size;
  const color = new Uint32Array(area * list.length),
    detail = new Uint32Array(area * list.length);
  await Promise.all(
    list.map(async ({ name }, k) => {
      const [c, d] = await Promise.all([
        pixels(name + ".webp", size, size),
        pixels(name + "_d.webp", size * 3, size),
      ]);
      for (let y = 0; y < size; y++) {
        const from = (size - 1 - y) * size,
          strip = from * 3;
        let to = k * area + y * size;
        for (let x = 0; x < size; x++, to++) {
          const h = d[strip + 2 * size + x] & 255;
          color[to] = (c[from + x] & 0xffffff) | (h << 24);
          detail[to] =
            (d[strip + x] & 255) |
            ((d[strip + size + x] & 255) << 8) |
            (h << 16) |
            0xff000000;
        }
      }
    }),
  );
  return [color, detail].map((data, i) => {
    const t = new T.DataArrayTexture(
      new Uint8Array(data.buffer),
      size,
      size,
      list.length,
    );
    t.wrapS = t.wrapT = T.RepeatWrapping;
    t.magFilter = T.LinearFilter;
    t.minFilter = T.LinearMipmapLinearFilter;
    t.generateMipmaps = true;
    t.anisotropy = quality === "low" ? 2 : 8;
    if (!i) t.colorSpace = T.SRGBColorSpace;
    t.needsUpdate = true;
    // The GPU has its copy; keep the megabytes off the heap.
    t.onUpdate = () => {
      t.image.data = null;
      t.onUpdate = null;
    };
    return t;
  });
}

/** Tiling value noise in four channels, for clouds, macro variation and wind. */
export const noise = (() => {
  const n = 256,
    data = new Uint8Array(n * n * 4);
  let seed = 1187;
  const random = () => {
    seed = (seed * 1664525 + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  for (let c = 0; c < 4; c++) {
    const sum = new Float32Array(n * n);
    for (let o = 0; o < 5; o++) {
      const cells = [4, 7, 5, 9][c] * 2 ** o,
        grid = Float32Array.from({ length: cells * cells }, random),
        amp = 0.52 ** o;
      const at = (x, y) => grid[(y % cells) * cells + (x % cells)];
      for (let y = 0; y < n; y++) {
        const fy = (y * cells) / n,
          j = Math.floor(fy),
          v = (fy - j) ** 2 * (3 - 2 * (fy - j));
        for (let x = 0; x < n; x++) {
          const fx = (x * cells) / n,
            i = Math.floor(fx),
            u = (fx - i) ** 2 * (3 - 2 * (fx - i));
          sum[y * n + x] +=
            amp *
            ((at(i, j) * (1 - u) + at(i + 1, j) * u) * (1 - v) +
              (at(i, j + 1) * (1 - u) + at(i + 1, j + 1) * u) * v);
        }
      }
    }
    let lo = 9,
      hi = 0;
    for (const v of sum) {
      lo = Math.min(lo, v);
      hi = Math.max(hi, v);
    }
    for (let i = 0; i < n * n; i++)
      data[i * 4 + c] = (255 * (sum[i] - lo)) / (hi - lo);
  }
  const t = new T.DataTexture(data, n, n);
  t.wrapS = t.wrapT = T.RepeatWrapping;
  t.magFilter = T.LinearFilter;
  t.minFilter = T.LinearMipmapLinearFilter;
  t.generateMipmaps = true;
  t.needsUpdate = true;
  return t;
})();

// Roughness and metalness per surface layer, in kit order.
const finish = {
  ashlar: [0.9, 0],
  smallstone: [0.9, 0],
  basalt: [0.82, 0],
  rubble: [0.93, 0],
  plaster: [0.94, 0],
  mudbrick: [0.96, 0],
  planks: [0.86, 0],
  timber: [0.84, 0],
  canvas: [0.93, 0],
  straw: [0.88, 0],
  iron: [0.5, 0.8],
  rock: [0.92, 0],
  clay: [0.74, 0],
  roof: [0.97, 0],
  bark: [0.95, 0],
  palmbark: [0.94, 0],
};

const solidVertex = `
#ifdef USE_INSTANCING
  mat4 kitWorld = modelMatrix * instanceMatrix;
#else
  mat4 kitWorld = modelMatrix;
#endif
  vKitWorld = (kitWorld * vec4(transformed, 1.)).xyz;`;

/** Kit pieces and masonry: one material, its layer and dye chosen per vertex. */
function solidMaterial(lib) {
  const mat = new T.MeshStandardMaterial({
    vertexColors: true,
    side: T.DoubleSide,
    shadowSide: T.DoubleSide,
    roughness: 1,
    metalness: 1,
  });
  mat.name = "scenery.solid";
  const n = lib.manifest.surfaces.length;
  const scale = lib.manifest.surfaces.map((s) => (1 / s.metres).toFixed(4));
  const rough = lib.manifest.surfaces.map((s) => finish[s.name]);
  mat.onBeforeCompile = (s) => {
    Object.assign(s.uniforms, {
      kitColor: { value: lib.surfaces[0] },
      kitDetail: { value: lib.surfaces[1] },
      kitNoise: { value: noise },
    });
    s.vertexShader = s.vertexShader
      .replace(
        "#include <common>",
        `#include <common>
flat varying float vLayer; varying vec2 vKit; varying vec3 vKitWorld;`,
      )
      .replace(
        "#include <color_vertex>",
        `float tag = floor(color.a * 255. + .5);
 float dyed = step(${DYE}., tag);
 vLayer = tag - dyed * ${DYE}.;
 vKit = (uv - .5) * 64.;
 vColor = vec4(color.rgb * 1.25, 1.);
#ifdef USE_INSTANCING_COLOR
 // Dyed cloth takes the side's colour; everything else a touch of its own weathering.
 vColor.rgb = mix(vColor.rgb * mix(1., .82 + .36 * fract(instanceMatrix[3].x * 3.17 + instanceMatrix[3].z * 5.3), .7), dot(color.rgb, vec3(.41)) * instanceColor, dyed);
#endif`,
      )
      .replace(
        "#include <project_vertex>",
        solidVertex + "\n#include <project_vertex>",
      );
    s.fragmentShader = s.fragmentShader
      .replace(
        "#include <common>",
        `#include <common>
flat varying float vLayer; varying vec2 vKit; varying vec3 vKitWorld;
uniform mediump sampler2DArray kitColor, kitDetail; uniform sampler2D kitNoise;
const float kitScale[${n}] = float[${n}](${scale});
const vec2 kitFinish[${n}] = vec2[${n}](${rough.map(([a, b]) => `vec2(${a.toFixed(3)},${b.toFixed(3)})`)});
vec4 kitNormal; float kitMetal, kitCloth;`,
      )
      .replace(
        "#include <map_fragment>",
        `int layer = int(vLayer + .5);
 vec3 kitAt = vec3(vKit * kitScale[layer], vLayer);
 vec4 kitTexel = texture(kitColor, kitAt);
 kitNormal = texture(kitDetail, kitAt);
 kitMetal = kitFinish[layer].y;
 kitCloth = float(layer == 8);
 diffuseColor.rgb *= kitTexel.rgb;
 // Weather at two scales, so no two walls are the same stone.
 float broad = texture(kitNoise, vKitWorld.xz * .021 + vKitWorld.y * .013).r;
 float streak = texture(kitNoise, vec2(dot(vKitWorld.xz, vec2(.23, .19)), vKitWorld.y * .035)).g;
 diffuseColor.rgb *= mix(vec3(1.), mix(vec3(.80, .77, .73), vec3(1.13, 1.11, 1.07), .5 * broad + .5 * streak), kitMetal > .5 ? .3 : .85);`,
      )
      .replace(
        "#include <roughnessmap_fragment>",
        `float roughnessFactor = clamp(kitFinish[layer].x + (.5 - kitNormal.z) * .16, .05, 1.);`,
      )
      .replace(
        "#include <metalnessmap_fragment>",
        "float metalnessFactor = kitMetal;",
      )
      .replace(
        "#include <normal_fragment_maps>",
        `{
  vec3 q0 = dFdx(-vViewPosition), q1 = dFdy(-vViewPosition);
  vec2 s0 = dFdx(vKit), s1 = dFdy(vKit);
  vec3 q1p = cross(q1, nonPerturbedNormal), q0p = cross(nonPerturbedNormal, q0);
  vec3 t = q1p * s0.x + q0p * s1.x, b = q1p * s0.y + q0p * s1.y;
  float m = max(dot(t, t), dot(b, b));
  float k = m == 0. ? 0. : inversesqrt(m);
  vec2 d = kitNormal.xy * 2. - 1.;
  float strength = 1.15 * (1. - smoothstep(20., 90., length(vViewPosition)));
  normal = normalize(normal + (t * d.x + b * d.y) * k * strength);
 }`,
      )
      .replace(
        "#include <lights_fragment_end>",
        `#include <lights_fragment_end>
#if NUM_SUN_LIGHTS > 0
  // Sun through canvas.
  reflectedLight.directDiffuse += kitCloth * diffuseColor.rgb * sunLights[0].color * max(0., -dot(normal, sunLights[0].direction)) * .1;
#endif`,
      );
  };
  return mat;
}

const sway = `
 vec3 kitOrigin = vec3(modelMatrix[3].xyz);
#ifdef USE_INSTANCING
 kitOrigin += instanceMatrix[3].xyz;
#endif
 float gust = .5 + .5 * sin(windTime * .7 - dot(kitOrigin.xz, vec2(.05, .037)));
 float flutter = sin(windTime * 2.3 + dot(kitOrigin.xz, vec2(.7, .4)) + position.y * .8) + .45 * sin(windTime * 5.7 + position.x * 3.1 + position.z * 2.3);
 transformed.xz += color.a * (.035 + .05 * gust) * flutter * vec2(.9, .55);
 transformed.y += color.a * .02 * sin(windTime * 3.9 + position.x * 2. + position.z);`;

/** Leaf cards: alpha to coverage, light through the leaves, wind. */
function leafMaterial(lib) {
  const mat = new T.MeshStandardMaterial({
    map: lib.foliage,
    vertexColors: true,
    side: T.DoubleSide,
    shadowSide: T.DoubleSide,
    alphaTest: 0.4,
    alphaToCoverage: true,
    roughness: 0.82,
  });
  mat.name = "scenery.leaf";
  mat.onBeforeCompile = (s) => {
    s.uniforms.windTime = wind;
    s.vertexShader = s.vertexShader
      .replace(
        "#include <common>",
        "#include <common>\nuniform float windTime;",
      )
      .replace(
        "#include <color_vertex>",
        "vColor = vec4(color.rgb * 1.25, 1.);",
      )
      .replace(
        "#include <project_vertex>",
        sway + "\n#include <project_vertex>",
      );
    s.fragmentShader = s.fragmentShader
      .replace(
        "#include <map_fragment>",
        `#include <map_fragment>
 // Mip levels thin the leaves; give the coverage back.
 vec2 texel = vMapUv * vec2(textureSize(map, 0));
 float lod = max(0., .5 * log2(max(dot(dFdx(texel), dFdx(texel)), dot(dFdy(texel), dFdy(texel)))));
 // Boughs part for a camera that pushes into them.
 diffuseColor.a = min(1., sampledDiffuseColor.a * (1. + lod * .28)) * smoothstep(.3, 1.1, length(vViewPosition));`,
      )
      .replace(
        "#include <normal_fragment_begin>",
        `float faceDirection = 1.;
 vec3 normal = normalize(vNormal), nonPerturbedNormal = normal;`,
      )
      .replace(
        "#include <lights_fragment_end>",
        `#include <lights_fragment_end>
#if NUM_SUN_LIGHTS > 0
  float through = pow(max(0., -dot(geometryViewDir, sunLights[0].direction)), 3.) * .5 + .16 * max(0., -dot(normal, sunLights[0].direction));
  float shade = 1.;
 #if NUM_SUN_LIGHT_SHADOWS > 0
  shade = receiveShadow ? getSunShadow(sunShadowMap[0], sunLightShadows[0], 0) : 1.;
 #endif
  reflectedLight.directDiffuse += diffuseColor.rgb * vec3(1.05, 1.1, .6) * sunLights[0].color * through * shade * .15;
#endif`,
      );
  };
  return mat;
}

/** What draws a leaf's shadow: its cut-out, moved by the same wind. */
function leafDepth(lib) {
  const mat = new T.MeshDepthMaterial({
    map: lib.foliage,
    alphaTest: 0.35,
    side: T.DoubleSide,
  });
  mat.onBeforeCompile = (s) => {
    s.uniforms.windTime = wind;
    s.vertexShader = s.vertexShader
      .replace(
        "#include <common>",
        "#include <common>\nuniform float windTime;\nattribute vec4 color;",
      )
      .replace(
        "#include <project_vertex>",
        sway + "\n#include <project_vertex>",
      );
  };
  return mat;
}

async function load() {
  const manifest = await (await fetch(root + "manifest.json")).json();
  const lib = { manifest, kit: new Map() };
  lib.layer = Object.fromEntries(manifest.surfaces.map((s, i) => [s.name, i]));
  const gltf = new GLTFLoader().setMeshoptDecoder(MeshoptDecoder);
  await Promise.all([
    layers(manifest.ground, settings.texture).then((t) => (lib.ground = t)),
    layers(manifest.surfaces, settings.texture).then((t) => (lib.surfaces = t)),
    new T.TextureLoader().loadAsync(root + "foliage.webp").then((t) => {
      t.colorSpace = T.SRGBColorSpace;
      t.anisotropy = 4;
      t.flipY = false;
      lib.foliage = t;
    }),
    gltf.loadAsync(root + "kit.glb").then(({ scene }) => {
      scene.updateMatrixWorld(true);
      const store = (node, m) => {
        const g = m.geometry;
        // Quantised positions come with a node transform; the client wants metres.
        if (!m.matrixWorld.equals(new T.Matrix4())) {
          const p = g.attributes.position,
            q = new T.Float32BufferAttribute(p.count * 3, 3),
            v = new T.Vector3();
          for (let i = 0; i < p.count; i++)
            v.fromBufferAttribute(p, i)
              .applyMatrix4(m.matrixWorld)
              .toArray(q.array, i * 3);
          g.setAttribute("position", q);
        }
        g.computeBoundingSphere();
        g.computeBoundingBox();
        const [, name, lod] = /^(.*?)\.?(\d)$/.exec(node.name);
        const piece = lib.kit.get(name) ?? lib.kit.set(name, []).get(name);
        piece[lod] ??= {};
        piece[lod][m.material.name] = g;
      };
      for (const node of scene.children)
        node.traverse((m) => m.isMesh && store(node, m));
    }),
  ]);
  lib.solid = solidMaterial(lib);
  lib.leaf = leafMaterial(lib);
  lib.leafDepth = leafDepth(lib);
  return lib;
}
export let library = null;
/** Resolves once the scenery's assets are in memory. Field builds as soon as it does. */
export const ready = globalThis.document
  ? load().then((lib) => (library = lib))
  : Promise.resolve(null);
