# Checking live cloth on a moving figure

The desktop and browser use the same cuts in `crusader_cues::figures::garment`.
The shell under the belt follows three joints on each of eight falls. A sewn yoke
holds the panels together above the slits. Below it only uncut edges share length
constraints and midpoint contacts. The three cloak falls use a separate open strip.
The sergeant's tabard opens at the sides and his lower layers open in front and
behind. They share joints, so their combined openings are an approximation.

Use `Seams::Closed` for an intact ring, `Front` at 0°, `Riding` at 0° and 180°,
`Sides` at 90° and 270° or `Four` for all four cuts. Check the actual openings in
`art/figures/outfits.py` and the azimuth order in `body.py` before assigning a new
outfit. A different joint layout needs a new binding. Do not layer live motion over
animated skirt joints. The current inputs contain only static rest folds.

Nearby actors use four rounds. At crowd distance two rounds retain the silhouette
and the skin blend reaches the static fitted garment by 55 metres. Riders keep
two rounds for saddle support. A cut change, a mount change, a teleport or a long
gap discards stale swing. A paused or hidden figure can use `Detail::Skin`.

## Reproduce the comparison

Use the repository root. Start with the art cache used by the figure build and a
NeDO environment with the 2026-12-08 checkpoint. Set BLENDER, NEDO_PYTHON,
NEDO_CHECKOUT and ASSET_TOOLING to the corresponding local programs and checkouts.
The adapter operates only on disposable copies. Every output stays in target/fabric.

Save the trace from a known good build before changing the solver. To compare a
revision before this example existed, use the same trace writer with its garment
configuration removed and the default cloth. Keep the same body, joint ordering
and input frame count. A copy of the current trace can serve as a repeatability
control only.

```sh
mkdir -p target/fabric
cargo build --locked --release -p crusader-melee --example fabric
for motion in stop reverse crouch; do
  target/release/examples/fabric "$motion" riding > "target/fabric/$motion.base"
done
heavy --gpu "$BLENDER" -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/figures/reference.py
python3 art/figures/fabric.py stop reverse crouch
heavy --gpu "$NEDO_PYTHON" art/figures/record_fabric.py "$ASSET_TOOLING/adapters/python/nedo_simulate.py" "$NEDO_CHECKOUT" closed-stop riding-stop
heavy --gpu "$NEDO_PYTHON" art/figures/record_fabric.py "$ASSET_TOOLING/adapters/python/nedo_simulate.py" "$NEDO_CHECKOUT" closed-reverse riding-reverse closed-crouch riding-crouch
```

Rebuild after a solver change. Reuse the original inputs and references.

```sh
cargo build --locked --release -p crusader-melee --example fabric
for motion in stop reverse crouch; do
  for cut in closed riding; do
    target/release/examples/fabric "$motion" "$cut" > "target/fabric/$cut-$motion.live"
  done
done
python3 art/figures/compare_fabric.py stop reverse crouch
heavy --gpu "$BLENDER" -b --factory-startup --disable-autoexec --python-exit-code 1 --python art/figures/clearance.py -- closed-stop riding-stop closed-reverse riding-reverse closed-crouch riding-crouch
```

Use the braking sequence for calibration. Keep reversal and crouch separate.
The stages have 30 pre-roll frames and 120 review frames at 60 Hz. Coordinates
are metres, Y up, forward along negative Z. The adapter receives Blender axes
(x, −z, y). The recorder rejects incomplete results, non-finite cloth or changes
to the prescribed collider trajectory. It saves the actual body before cleanup.

Each case reports median, 95th percentile and maximum hem error, peak travel
relative to the pelvis, its frame, edge stretch, final step and knee proxy depth.
The separate clearance file gives the count and maximum depth in millimetres
per frame. It checks vertices inside the closed moving suit using nearby normals
and three-ray confirmation. It can miss triangle crossings and contacts outside
that suit. The offline fit is a least-squares translation per weighted joint and
frame. The closed control starts from the cut and the split garment uses the
cached rest drape. Compare methods within each cut. Neither the control nor the
fitted translations are shipped assets.

## Weapon and movement checks

Run `cargo test --release -p crusader-cues --test replay -- --nocapture` to see
the prior and current simulated lines, drawn line and target capsules on the
worst sampled tick. Each replay compares encoded snapshots including events at
60, 30 and 20 displayed frames per second. The on-foot adjustment uses the arm's
joint limits and leaves room for the second grip. Applying it on horseback led
to a lance hitting the horse's neck during recoil. Keep the mounted drill intact
until the whole return stroke passes `cargo run --release -p crusader-cues --example clear`.

## Motion and binding checks

For each baseline motion, capture both cuts before changing the solver. Save
the traces as target/fabric/closed-MOTION.baseline and riding-MOTION.baseline.
Keep the common MOTION.base for staging. The example also accepts swerve,
mirror, sit, step and saddle. Stage these in the same way as stop. Use the
same cut and motion names for the candidate. A matching .substeps file adds
a separate trial to both reports. Remove unused trials before recomputing.

The Blender reference export exercises missing controls and a weight shared
across a slit. An incomplete rig uses the fitted surface instead of live
columns. The comparison rejects incomplete chains, loose pins and crossed
panels before recording. Verify the low section and split angles for a new
pattern. The .75 m check is specific to these two cuts.

In the report, peak lag is the difference in frames between maximum
horizontal hem travel and the reference peak. Settling requires the 95th
percentile of pelvis-relative hem steps to stay within two millimetres
through the last twelve or more samples. Null means the recording ended
too soon. Side and rear measurements compare horizontal hem extents.

For a separate contact check, compare bench against sit. Both use the same
body. Only bench supplies a rounded 45 cm cushion through Cloth::update_seated.
A moving capsule samples up to twelve intervals before the normal constraint
pass. Losing the cushion resets the panel history. This does not model a seat
back, a full saddle mesh or guarantee clearance between the weighted columns.
The offline moving suit has no furniture or horse. Inspect the final vertices
against those proxies separately before adopting a seated outfit.

Use Puppet::dress_for_view for visible camera changes. It limits a full
change of the live share to 150 ms, so a cut does not drop the entire
swing at once. The rider keeps full support even at crowd distance.
Puppet::dress is still immediate for a hidden actor or an explicit reset.
At the next visible sample start from the current body. A new pattern
never inherits the old coat's blend or velocity.
