// The Levant mounts (kits/levant-mounts.md): the build itself stops at a sliding foot, a wrong speed or an open loop, so what is
// asked here is what a rider needs. The build runs with ASSET_TOOLING_BLENDER only.
import test from "node:test";
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { verifyAssetBundleTar } from "asset-tooling/asset-bundle-pack.ts";
import { GLTF_RESOURCES_BUNDLE_PROFILE, verifyAssetBundle } from "asset-tooling/asset-bundle.ts";
import { denseClip, rigOf, worldOf } from "asset-tooling/skeletal-clip.ts";
import { BUDGET, buildLevantMounts, createDromedarySpec, DROMEDARY_KEY } from "../levant-mounts.ts";
import { kitBudget, kitBudgetViolations, kitCost } from "asset-tooling/game-kit.ts";

test("the dromedary's spec takes the animal kit's modules as declared inputs", () => {
  const input = (file: string) => ({ path: file, sha256: "a".repeat(64) });
  const spec = createDromedarySpec({ script: input("levant_dromedary.py"), tack: input("levant_tack.py"), gaits: input("animal-gaits.json") }, "5.3.0");
  assert.deepEqual(Object.keys(spec.inputs).sort(), ["gaits", "script", "tack"]);
});

test("the recipe builds a verified kit whose dromedary can be ridden", {
  skip: process.env.ASSET_TOOLING_BLENDER ? false : "set ASSET_TOOLING_BLENDER to a Blender (snap Blender: TMPDIR under $HOME)", timeout: 1_000_000,
}, async () => {
  const outDir = await mkdtemp(path.join(os.tmpdir(), "levant-mounts-"));
  try {
    const built = await buildLevantMounts({ outDir });
    await verifyAssetBundleTar(await readFile(built.tar), { sha256: built.tarSha256, ref: built.exportRef });
    const { manifest } = await verifyAssetBundle(built.bundleDir, built.exportRef, { profile: GLTF_RESOURCES_BUNDLE_PROFILE });
    assert.deepEqual(manifest.assets.map((entry) => entry.key), [DROMEDARY_KEY]);
    assert.deepEqual(kitBudgetViolations(await kitCost(built.bundleDir), kitBudget(BUDGET)), []);

    const document = built.document, root = document.getRoot(), rig = rigOf(document, "Body"), mount = built.descriptor.mounts[0]!;
    assert.deepEqual(root.listNodes().filter((node) => node.getMesh()).map((node) => node.getName()).sort(), ["dromedary", "tack"]);
    assert.equal(new Set(root.listNodes().flatMap((node) => node.getSkin() ?? [])).size, 1, "the tack moves with the animal's own skeleton");
    for (const [name, socket] of Object.entries(mount.sockets)) assert.ok(socket.joint && rig.index.has(socket.joint), `${name} rides on a joint`);

    // An archer shoots over the head: at every gait it stays under the line from a seated archer's shoulder.
    const muzzle = rig.index.get("Head")!, chest = rig.index.get("Chest")!, seat = mount.sockets.seat!.at[1]!;
    for (const { name } of mount.gaits) {
      const clip = denseClip(rig, root.listAnimations().find((animation) => animation.getName() === name)!);
      const worlds = clip.poses.map((pose) => worldOf(rig, pose));
      const head = Math.max(...worlds.map((world) => world.p[muzzle]![1]));
      assert.ok(head < seat + 0.45, `${name}: the head comes to ${head} m, the seat is at ${seat} m`);
      const heights = worlds.map((world) => world.p[chest]![1]), travel = Math.max(...heights) - Math.min(...heights);
      assert.ok(travel < 0.35, `${name}: the saddle rises and falls ${travel} m`);
    }
  } finally {
    await rm(outDir, { recursive: true, force: true });
  }
});
