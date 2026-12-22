// Aerial perspective for every built-in material, soldiers included: haze that thins with
// height and glows toward the sun, applied to linear light before tone mapping. Importing
// this module patches three's fog chunks, so import it before any material compiles.
import * as T from "three";

/**
 * Shared by reference with every material (three clones uniform vectors, not typed arrays).
 * 0 sun direction, forward-scatter exponent; 1 haze colour away from the sun, density;
 * 2 haze colour toward the sun, falloff per metre; 3 base height, ceiling on opacity.
 */
export const atmos = new Float32Array(16);
atmos.set([0, 1, 0, 6, 0.6, 0.65, 0.7, 0, 1, 0.9, 0.7, 0.03, 0, 0.98, 0, 0]);

export const hazeGLSL = `
uniform vec4 atmos[4];
vec3 hazeColor(vec3 dir) {
  float toward = max(0., dot(dir, atmos[0].xyz));
  return mix(atmos[1].rgb, atmos[2].rgb, .28 * toward + .72 * pow(toward, atmos[0].w));
}
vec3 haze(vec3 color, vec3 ray, float eye) {
  float d = length(ray);
  float drop = atmos[2].w * ray.y;
  float thin = abs(drop) < 1e-3 ? 1. : (1. - exp(-drop)) / drop;
  float depth = atmos[1].w * d * thin * exp(-atmos[2].w * max(0., eye - atmos[3].x));
  return mix(color, hazeColor(ray / max(d, 1e-3)), min(atmos[3].y, 1. - exp(-depth)));
}`;

const C = T.ShaderChunk;
C.fog_pars_vertex = `
#ifdef USE_FOG
  varying vec3 vFogRay;
#endif`;
C.fog_vertex = `
#ifdef USE_FOG
  vFogRay = (vec4(mvPosition.xyz, 0.) * viewMatrix).xyz;
#endif`;
C.fog_pars_fragment = `
#ifdef USE_FOG
  varying vec3 vFogRay;
  uniform vec3 fogColor;
  #ifdef FOG_EXP2
    uniform float fogDensity;
  #else
    uniform float fogNear, fogFar;
  #endif
  ${hazeGLSL}
#endif`;
C.opaque_fragment += `
#ifdef USE_FOG
  gl_FragColor.rgb = haze(gl_FragColor.rgb, vFogRay, cameraPosition.y);
#endif`;
C.fog_fragment = "";

T.UniformsLib.fog.atmos = { value: atmos };
for (const lib of Object.values(T.ShaderLib))
  if (lib.uniforms.fogColor) lib.uniforms.atmos = { value: atmos };
