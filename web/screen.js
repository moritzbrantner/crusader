// Puts a picture on the page: drawn antialiased into a buffer of our own, then copied.
//
// Not into the canvas's own antialiased buffer: there Chromium on NVIDIA's OpenGL now and then
// loses the colour of a large draw and keeps its depth, and the whole ground is black for a frame.
import * as T from "three";

const SAMPLES = 4;

/** For a renderer made with `antialias: false`: this does it instead. */
export class Screen {
  constructor(renderer) {
    this.renderer = renderer;
    this.size = new T.Vector2();
    // Finished pixels, as the canvas would hold them: toned and in sRGB, stored as they come.
    this.target = new T.WebGLRenderTarget(1, 1, {
      samples: SAMPLES,
      colorSpace: T.SRGBColorSpace,
      internalFormat: "RGBA8",
      minFilter: T.NearestFilter,
      magFilter: T.NearestFilter,
    });
    // How three tells a target that stands in for the canvas from one read by more shaders.
    this.target.isXRRenderTarget = true;
    this.copy = new T.Mesh(
      new T.PlaneGeometry(2, 2),
      new T.RawShaderMaterial({
        glslVersion: T.GLSL3,
        depthTest: false,
        depthWrite: false,
        toneMapped: false,
        uniforms: { picture: { value: this.target.texture } },
        vertexShader:
          "in vec3 position; void main() { gl_Position = vec4(position.xy, 0., 1.); }",
        fragmentShader: `precision highp float;
uniform sampler2D picture; out vec4 color;
void main() { color = vec4(texelFetch(picture, ivec2(gl_FragCoord.xy), 0).rgb, 1.); }`,
      }),
    );
    this.copy.frustumCulled = false;
    this.flat = new T.Camera();
  }
  /**
   * `views` splits the picture: x, y, width and height of each, 0 to 1 from the top left.
   * `aim(k)` readies the scene and the camera for view `k`.
   */
  render(scene, camera, views = [[0, 0, 1, 1]], aim = () => {}) {
    const { renderer, target, size } = this;
    renderer.getDrawingBufferSize(size);
    target.setSize(size.x, size.y);
    const shadows = renderer.shadowMap.autoUpdate;
    views.forEach(([x, y, w, h], k) => {
      aim(k);
      const at = [x * size.x, (1 - y - h) * size.y, w * size.x, h * size.y];
      target.viewport.set(...at.map(Math.round));
      target.scissor.copy(target.viewport);
      target.scissorTest = views.length > 1;
      renderer.setRenderTarget(target);
      renderer.render(scene, camera);
      // The sun sees the same in every view.
      renderer.shadowMap.autoUpdate = false;
    });
    renderer.shadowMap.autoUpdate = shadows;
    renderer.setRenderTarget(null);
    renderer.render(this.copy, this.flat);
  }
}
