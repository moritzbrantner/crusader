// The siege engines at work: the kit's moving pieces, set each frame where the simulation's
// cues put them.
import * as T from "three";
import { library, settings } from "./surfaces.js";

const ROW = 17;

export class Engines {
  constructor(scene, game) {
    this.game = game;
    // The combat greybox has no engines, nor have the lists.
    this.pieces = game.constructor.engine_pieces?.() ?? [];
    this.group = new T.Group();
    this.meshes = [];
    this.at = new T.Matrix4();
    this.spot = new T.Vector3();
    scene.add(this.group);
  }
  update(camera) {
    if (!this.pieces.length) return;
    const rows = this.game.engines(),
      count = rows.length / ROW;
    while (this.meshes.length < count) {
      const mesh = new T.Mesh(undefined, library.solid);
      mesh.matrixAutoUpdate = false;
      mesh.castShadow = mesh.receiveShadow = true;
      this.group.add(mesh);
      this.meshes.push(mesh);
    }
    this.meshes.forEach((mesh, i) => {
      mesh.visible = i < count;
      if (!mesh.visible) return;
      const row = rows.subarray(i * ROW, (i + 1) * ROW),
        levels = library.kit.get(this.pieces[row[0]]);
      mesh.matrix.fromArray(row, 1);
      mesh.matrixWorldNeedsUpdate = true;
      this.spot.setFromMatrixPosition(mesh.matrix);
      const far = this.spot.distanceTo(camera.position) > 30 * settings.lod;
      mesh.geometry = levels[Math.min(far ? 1 : 0, levels.length - 1)].solid;
    });
  }
  dispose() {
    this.group.removeFromParent();
    this.game = null;
    this.pieces = [];
  }
}
