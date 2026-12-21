//! asset-tooling's humanoid as the soldiers: the male Ranger figure's rig (65 joints), its
//! knight, soldier and monk outfits as GPU-skinned meshes, its clip families sampled on the CPU
//! into joint palettes, its sockets, and the humanoid-equipment arms held in them.
//!
//! The published files are packed (meshopt and quantized, `crate::packed` decodes them) and each
//! skinned mesh folds its dequantization into its inverse bind matrices; the loader folds it into
//! the mesh's vertices instead, so one palette per soldier poses every part of the figure, as
//! the owner's mmorpg client does.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::material::{AlphaMode, Sampler, StandardMaterial};
use render_engine::mesh::MeshData;
use render_engine::world::{MaterialId, MeshId, World};
use serde_json::Value;

use crate::packed;

pub struct Doc {
    pub json: Value,
    pub doc: gltf::Document,
    pub buffers: Vec<Vec<u8>>,
    pub dir: PathBuf,
}

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

impl Doc {
    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        let (mut json, mut buffers) = if bytes.starts_with(b"glTF") {
            let chunk = |at: usize| {
                let length = u32::from_le_bytes(bytes[at..at + 4].try_into().expect("chunk length"))
                    as usize;
                &bytes[at + 8..at + 8 + length]
            };
            let text = chunk(12);
            let json: Value = serde_json::from_slice(text).map_err(|e| e.to_string())?;
            let bin = (20 + text.len() < bytes.len()).then(|| chunk(20 + text.len()).to_vec());
            let buffers = list(&json["buffers"])
                .iter()
                .enumerate()
                .map(|(k, b)| match (&bin, b.get("uri")) {
                    (Some(bin), None) if k == 0 => bin.clone(),
                    _ => Vec::new(),
                })
                .collect();
            (json, buffers)
        } else {
            let json: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            let buffers = list(&json["buffers"])
                .iter()
                .map(|b| {
                    b["uri"]
                        .as_str()
                        .and_then(|uri| std::fs::read(dir.join(uri)).ok())
                        .unwrap_or_default()
                })
                .collect();
            (json, buffers)
        };
        packed::decode_views(&mut json, &mut buffers)?;
        packed::dequantize(&mut json, &mut buffers)?;
        for key in ["extensionsUsed", "extensionsRequired"] {
            if let Some(names) = json.get_mut(key).and_then(Value::as_array_mut) {
                names.clear();
            }
        }
        // The `gltf` reader resolves buffers itself; give every buffer a byte length that
        // matches what we hold and no uri.
        if let Some(bs) = json.get_mut("buffers").and_then(Value::as_array_mut) {
            for (k, b) in bs.iter_mut().enumerate() {
                if let Some(o) = b.as_object_mut() {
                    o.remove("uri");
                    o.remove("extensions");
                    o.insert(
                        "byteLength".into(),
                        buffers.get(k).map_or(0, Vec::len).into(),
                    );
                }
            }
        }
        while json["buffers"].as_array().map_or(0, Vec::len) < buffers.len() {
            let n = json["buffers"].as_array().map_or(0, Vec::len);
            let len = buffers[n].len();
            json["buffers"]
                .as_array_mut()
                .expect("buffers")
                .push(serde_json::json!({ "byteLength": len }));
        }
        // Textures name their KTX2 image in KHR_texture_basisu; give them a core source.
        if let Some(ts) = json.get_mut("textures").and_then(Value::as_array_mut) {
            for t in ts {
                if t.get("source").is_none()
                    && let Some(src) = t.pointer("/extensions/KHR_texture_basisu/source").cloned()
                {
                    t["source"] = src;
                }
                if let Some(o) = t.as_object_mut() {
                    o.remove("extensions");
                }
            }
        }
        let root: gltf::json::Root =
            serde_json::from_value(json.clone()).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc = gltf::Document::from_json_without_validation(root);
        Ok(Self {
            json,
            doc,
            buffers,
            dir,
        })
    }

    /// Global transforms of every node.
    pub fn globals(&self) -> Vec<Mat4> {
        let n = self.doc.nodes().count();
        let mut parent = vec![None; n];
        for node in self.doc.nodes() {
            for c in node.children() {
                parent[c.index()] = Some(node.index());
            }
        }
        let locals: Vec<Mat4> = self
            .doc
            .nodes()
            .map(|node| Mat4::from_cols_array_2d(&node.transform().matrix()))
            .collect();
        (0..n)
            .map(|mut i| {
                let mut m = locals[i];
                while let Some(p) = parent[i] {
                    m = locals[p] * m;
                    i = p;
                }
                m
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Trs {
    pub t: Vec3,
    pub r: Quat,
    pub s: Vec3,
}

impl Trs {
    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.s, self.r, self.t)
    }
    pub fn lerp(&self, o: &Trs, k: f32) -> Trs {
        Trs {
            t: self.t.lerp(o.t, k),
            r: self.r.slerp(o.r, k),
            s: self.s.lerp(o.s, k),
        }
    }
}

pub struct Rig {
    pub names: Vec<String>,
    pub index: HashMap<String, usize>,
    pub parent: Vec<Option<usize>>,
    pub rest: Vec<Trs>,
    pub inv_bind: Vec<Mat4>,
    /// The transform above the root joint (the Armature node).
    pub base: Mat4,
    /// Joints at or below `spine_01`: the upper body an action layer drives.
    pub upper: Vec<bool>,
}

impl Rig {
    pub fn from_doc(d: &Doc) -> Result<Self, String> {
        let skin = d.doc.skins().next().ok_or("the figure has no skin")?;
        let nodes: Vec<usize> = skin.joints().map(|j| j.index()).collect();
        let n_all = d.doc.nodes().count();
        let mut node_parent = vec![None; n_all];
        for node in d.doc.nodes() {
            for c in node.children() {
                node_parent[c.index()] = Some(node.index());
            }
        }
        let globals = d.globals();
        let mut names = Vec::new();
        let mut index = HashMap::new();
        let mut rest = Vec::new();
        for (k, &ni) in nodes.iter().enumerate() {
            let node = d.doc.nodes().nth(ni).expect("joint node");
            let name = node.name().unwrap_or("").to_string();
            index.insert(name.clone(), k);
            names.push(name);
            let (t, r, s) = node.transform().decomposed();
            rest.push(Trs {
                t: Vec3::from(t),
                r: Quat::from_array(r),
                s: Vec3::from(s),
            });
        }
        let parent: Vec<Option<usize>> = nodes
            .iter()
            .map(|&ni| node_parent[ni].and_then(|p| nodes.iter().position(|&x| x == p)))
            .collect();
        let root_node = nodes[parent.iter().position(Option::is_none).unwrap_or(0)];
        let base = node_parent[root_node]
            .map(|p| globals[p])
            .unwrap_or(Mat4::IDENTITY);
        let inv_bind: Vec<Mat4> = nodes.iter().map(|&ni| globals[ni].inverse()).collect();
        let mut upper = vec![false; names.len()];
        let spine = index.get("spine_01").copied();
        for j in 0..names.len() {
            let mut k = Some(j);
            while let Some(x) = k {
                if Some(x) == spine {
                    upper[j] = true;
                    break;
                }
                k = parent[x];
            }
        }
        Ok(Self {
            names,
            index,
            parent,
            rest,
            inv_bind,
            base,
            upper,
        })
    }

    pub fn joint(&self, name: &str) -> Option<usize> {
        self.index.get(name).copied()
    }

    /// Globals (figure space) from local transforms.
    pub fn globals(&self, local: &[Trs], out: &mut Vec<Mat4>) {
        out.clear();
        for j in 0..local.len() {
            let m = local[j].matrix();
            let g = match self.parent[j] {
                Some(p) => out[p] * m,
                None => self.base * m,
            };
            out.push(g);
        }
    }
}

/// One drawn part of a figure.
#[derive(Clone)]
pub struct Part {
    pub mesh: MeshId,
    pub far_mesh: MeshId,
    pub material: MaterialId,
    /// The outfit's `faction` (or `habit`, `gambeson`) cloth: tinted by side and look.
    pub tintable: bool,
    #[allow(dead_code)]
    pub name: String,
    /// Its glTF material's name (a shield's `paint` takes the painted arms).
    pub surface: String,
}

/// Simplify in bind space once, preserving the original skin and surface attributes.
/// Tiny parts and meshes that cannot be simplified enough reuse their full-detail handle.
fn distant_mesh(data: &MeshData) -> Option<MeshData> {
    if data.indices.len() < 1200 {
        return None;
    }
    let positions: Vec<_> = data.positions.iter().map(|p| p.to_array()).collect();
    let mut indices = meshopt::simplify_decoder(
        &data.indices,
        &positions,
        data.indices.len() / 12 * 3,
        0.015,
        meshopt::SimplifyOptions::RegularizeLight,
        None,
    );
    if indices.is_empty() || indices.len() * 4 > data.indices.len() * 3 {
        return None;
    }
    // Gather only referenced vertices, using the same ordering for every stream.
    let mut remap = vec![u32::MAX; positions.len()];
    let mut used = Vec::new();
    for index in &mut indices {
        let old = *index as usize;
        if remap[old] == u32::MAX {
            remap[old] = used.len() as u32;
            used.push(old);
        }
        *index = remap[old];
    }
    fn gather<T: Copy>(stream: &[T], used: &[usize]) -> Vec<T> {
        if stream.is_empty() {
            return Vec::new();
        }
        used.iter().map(|&i| stream[i]).collect()
    }
    Some(MeshData {
        positions: gather(&data.positions, &used),
        normals: gather(&data.normals, &used),
        uvs: gather(&data.uvs, &used),
        colors: gather(&data.colors, &used),
        tangents: gather(&data.tangents, &used),
        joints: gather(&data.joints, &used),
        weights: gather(&data.weights, &used),
        indices,
        ..MeshData::default()
    })
}

pub struct Textures {
    weave: render_engine::world::TextureId,
    cache: [HashMap<PathBuf, render_engine::world::TextureId>; 2],
}

impl Textures {
    pub fn new(weave: render_engine::world::TextureId) -> Self {
        Self {
            weave,
            cache: Default::default(),
        }
    }

    fn get(
        &mut self,
        world: &mut World,
        path: &Path,
        srgb: bool,
    ) -> Option<render_engine::world::TextureId> {
        let cache = &mut self.cache[usize::from(srgb)];
        if let Some(t) = cache.get(path) {
            return Some(*t);
        }
        let bytes = std::fs::read(path).ok()?;
        let data = render_engine_kits::texture::decode(
            &bytes,
            srgb,
            Sampler::default(),
            render_engine_kits::texture::Encoding::Rgba8,
        )
        .ok()?;
        let id = world.add_texture(&data);
        cache.insert(path.to_path_buf(), id);
        Some(id)
    }
}

fn image_path(d: &Doc, texture: usize) -> Option<PathBuf> {
    let src = d.json["textures"][texture]["source"].as_u64()?;
    let uri = d.json["images"][src as usize]["uri"].as_str()?;
    Some(d.dir.join(uri))
}

// glTF defaults both multipliers to one, even without a texture.
fn pbr_factor(pbr: Option<&Value>, key: &str) -> f32 {
    pbr.and_then(|p| p[key].as_f64()).unwrap_or(1.0) as f32
}

fn material(
    world: &mut World,
    d: &Doc,
    textures: &mut Textures,
    index: Option<usize>,
    mesh: &mut MeshData,
    cache: &mut HashMap<(Option<usize>, bool, bool), (MaterialId, bool)>,
) -> (MaterialId, bool) {
    let m = index.map(|i| &d.json["materials"][i]);
    let normal = m.and_then(|m| m["normalTexture"]["index"].as_u64());
    let tangents = normal.is_some() && mesh.generate_tangents().is_ok();
    let name = m.and_then(|m| m["name"].as_str()).unwrap_or("");
    let cloth = matches!(name, "faction" | "habit" | "gambeson")
        && mesh.uvs.is_empty()
        && !mesh.joints.is_empty();
    if cloth {
        crate::textile::dress(mesh);
    }
    let key = (index, tangents, cloth);
    if let Some(m) = cache.get(&key) {
        return *m;
    }
    let pbr = m.map(|m| &m["pbrMetallicRoughness"]);
    let factor = pbr
        .and_then(|p| p["baseColorFactor"].as_array())
        .map(|a| {
            Vec4::new(
                a[0].as_f64().unwrap_or(1.0) as f32,
                a[1].as_f64().unwrap_or(1.0) as f32,
                a[2].as_f64().unwrap_or(1.0) as f32,
                a[3].as_f64().unwrap_or(1.0) as f32,
            )
        })
        .unwrap_or(Vec4::ONE);
    let mut texture = |index: Option<u64>, srgb| {
        index
            .and_then(|t| image_path(d, t as usize))
            .and_then(|path| textures.get(world, &path, srgb))
    };
    let tex = texture(
        pbr.and_then(|p| p["baseColorTexture"]["index"].as_u64()),
        true,
    );
    let metallic_roughness_texture = texture(
        pbr.and_then(|p| p["metallicRoughnessTexture"]["index"].as_u64()),
        false,
    );
    let normal_map_texture = if tangents {
        texture(normal, false)
    } else {
        None
    };
    let blend = m.and_then(|m| m["alphaMode"].as_str());
    let cutoff = m.and_then(|m| m["alphaCutoff"].as_f64()).unwrap_or(0.5) as f32;
    let tintable = matches!(
        name,
        "faction" | "habit" | "gambeson" | "class" | "paint" | "Greyhaven_Tack_Blanket"
    );
    let mat = StandardMaterial {
        base_color: if tintable {
            Vec4::new(0.85, 0.85, 0.85, 1.0)
        } else {
            factor
        },
        base_color_texture: tex.or_else(|| cloth.then_some(textures.weave)),
        perceptual_roughness: pbr_factor(pbr, "roughnessFactor").max(0.35),
        metallic: pbr_factor(pbr, "metallicFactor"),
        metallic_roughness_texture,
        normal_map_texture,
        alpha_mode: match blend {
            Some("MASK") => AlphaMode::Mask(cutoff),
            Some("BLEND") => AlphaMode::Mask(0.5),
            _ => AlphaMode::Opaque,
        },
        double_sided: m.and_then(|m| m["doubleSided"].as_bool()).unwrap_or(false) || tintable,
        ..StandardMaterial::default()
    };
    let id = world.add_material(&mat);
    cache.insert(key, (id, tintable));
    (id, tintable)
}

/// Loads every skinned mesh of an outfit file as parts posed by `rig`'s palette.
pub fn load_outfit(
    world: &mut World,
    rig: &Rig,
    path: &Path,
    textures: &mut Textures,
) -> Result<Vec<Part>, String> {
    let d = Doc::open(path)?;
    let globals = d.globals();
    let mut parts = Vec::new();
    let mut materials = HashMap::new();
    for node in d.doc.nodes() {
        let (Some(mesh), Some(skin)) = (node.mesh(), node.skin()) else {
            continue;
        };
        // This skin's joints in the rig, and its dequantization Q = bind global × its IBM.
        let joints: Vec<Option<usize>> = skin
            .joints()
            .map(|j| j.name().and_then(|n| rig.joint(n)))
            .collect();
        let reader = skin.reader(|b| d.buffers.get(b.index()).map(Vec::as_slice));
        let ibms: Vec<Mat4> = reader
            .read_inverse_bind_matrices()
            .map(|it| it.map(|m| Mat4::from_cols_array_2d(&m)).collect())
            .unwrap_or_default();
        let q = joints
            .iter()
            .enumerate()
            .find_map(|(k, j)| {
                j.map(|j| {
                    rig.inv_bind[j].inverse() * ibms.get(k).copied().unwrap_or(Mat4::IDENTITY)
                })
            })
            .unwrap_or(Mat4::IDENTITY);
        let _ = &globals;
        let nq = q.inverse().transpose();
        for prim in mesh.primitives() {
            let r = prim.reader(|b| d.buffers.get(b.index()).map(Vec::as_slice));
            let Some(pos) = r.read_positions() else {
                continue;
            };
            let positions: Vec<Vec3> = pos.map(|p| q.transform_point3(Vec3::from(p))).collect();
            let normals: Vec<Vec3> = r
                .read_normals()
                .map(|it| {
                    it.map(|n| nq.transform_vector3(Vec3::from(n)).normalize_or(Vec3::Y))
                        .collect()
                })
                .unwrap_or_else(|| vec![Vec3::Y; positions.len()]);
            let uvs: Vec<Vec2> = r
                .read_tex_coords(0)
                .map(|t| t.into_f32().map(Vec2::from).collect())
                .unwrap_or_default();
            let colors: Vec<Vec4> = r
                .read_colors(0)
                .map(|c| c.into_rgba_f32().map(Vec4::from).collect())
                .unwrap_or_default();
            let jts: Vec<[u16; 4]> = r
                .read_joints(0)
                .map(|j| {
                    j.into_u16()
                        .map(|js| {
                            js.map(|x| {
                                joints.get(x as usize).copied().flatten().unwrap_or(0) as u16
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let wts: Vec<Vec4> = r
                .read_weights(0)
                .map(|w| w.into_f32().map(Vec4::from).collect())
                .unwrap_or_default();
            let indices: Vec<u32> = r
                .read_indices()
                .map(|i| i.into_u32().collect())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());
            if jts.len() != positions.len() || wts.len() != positions.len() {
                continue;
            }
            let mut data = MeshData {
                positions,
                normals,
                uvs,
                colors,
                joints: jts,
                weights: wts,
                indices,
                ..MeshData::default()
            };
            let (mat, tintable) = material(
                world,
                &d,
                textures,
                prim.material().index(),
                &mut data,
                &mut materials,
            );
            let mesh = world.add_mesh(&data);
            let far_mesh = distant_mesh(&data).map_or(mesh, |lod| world.add_mesh(&lod));
            parts.push(Part {
                mesh,
                far_mesh,
                material: mat,
                tintable,
                name: node.name().unwrap_or("").to_string(),
                surface: prim.material().name().unwrap_or("").to_string(),
            });
        }
    }
    Ok(parts)
}

/// A rigid model (an equipment item) with its node transforms applied.
pub fn load_rigid(
    world: &mut World,
    path: &Path,
    textures: &mut Textures,
) -> Result<Vec<Part>, String> {
    let d = Doc::open(path)?;
    let globals = d.globals();
    let mut parts = Vec::new();
    let mut materials = HashMap::new();
    for node in d.doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let m = globals[node.index()];
        let nm = m.inverse().transpose();
        for prim in mesh.primitives() {
            let r = prim.reader(|b| d.buffers.get(b.index()).map(Vec::as_slice));
            let Some(pos) = r.read_positions() else {
                continue;
            };
            let positions: Vec<Vec3> = pos.map(|p| m.transform_point3(Vec3::from(p))).collect();
            let normals: Vec<Vec3> = r
                .read_normals()
                .map(|it| {
                    it.map(|n| nm.transform_vector3(Vec3::from(n)).normalize_or(Vec3::Y))
                        .collect()
                })
                .unwrap_or_else(|| vec![Vec3::Y; positions.len()]);
            let mut uvs: Vec<Vec2> = r
                .read_tex_coords(0)
                .map(|t| t.into_f32().map(Vec2::from).collect())
                .unwrap_or_default();
            if uvs.is_empty() && !positions.is_empty() {
                // Without UVs, project the primitive's face (x right, y up) onto the unit
                // square, top-left at (0, 0): a shield's paint takes a painted device so.
                let (lo, hi) = positions.iter().fold(
                    (Vec2::splat(f32::MAX), Vec2::splat(f32::MIN)),
                    |(lo, hi), p| (lo.min(p.truncate()), hi.max(p.truncate())),
                );
                let span = (hi - lo).max(Vec2::splat(1e-5));
                uvs = positions
                    .iter()
                    .map(|p| Vec2::new((p.x - lo.x) / span.x, (hi.y - p.y) / span.y))
                    .collect();
            }
            let colors: Vec<Vec4> = r
                .read_colors(0)
                .map(|c| c.into_rgba_f32().map(Vec4::from).collect())
                .unwrap_or_default();
            let indices: Vec<u32> = r
                .read_indices()
                .map(|i| i.into_u32().collect())
                .unwrap_or_else(|| (0..positions.len() as u32).collect());
            let mut data = MeshData {
                positions,
                normals,
                uvs,
                colors,
                indices,
                ..MeshData::default()
            };
            let (mat, tintable) = material(
                world,
                &d,
                textures,
                prim.material().index(),
                &mut data,
                &mut materials,
            );
            let mesh = world.add_mesh(&data);
            let far_mesh = distant_mesh(&data).map_or(mesh, |lod| world.add_mesh(&lod));
            parts.push(Part {
                mesh,
                far_mesh,
                material: mat,
                tintable,
                name: node.name().unwrap_or("").to_string(),
                surface: prim.material().name().unwrap_or("").to_string(),
            });
        }
    }
    Ok(parts)
}

struct Keys<T> {
    times: Vec<f32>,
    values: Vec<T>,
    step: bool,
}

impl<T: Copy> Keys<T> {
    fn at(&self, t: f32, mix: impl Fn(T, T, f32) -> T) -> T {
        let n = self.times.len();
        if n == 1 || t <= self.times[0] {
            return self.values[0];
        }
        if t >= self.times[n - 1] {
            return self.values[n - 1];
        }
        let k = self.times.partition_point(|&x| x <= t).max(1) - 1;
        if self.step {
            return self.values[k];
        }
        let (t0, t1) = (self.times[k], self.times[k + 1]);
        let f = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
        mix(self.values[k], self.values[k + 1], f)
    }
}

#[derive(Default)]
struct Track {
    t: Option<Keys<Vec3>>,
    r: Option<Keys<Quat>>,
    s: Option<Keys<Vec3>>,
}

pub struct Clip {
    #[allow(dead_code)]
    pub name: String,
    pub duration: f32,
    tracks: Vec<Track>,
}

impl Clip {
    /// Layer keyed channels over the previous pose, preserving locomotion and unkeyed joints.
    pub fn sample(&self, t: f32, out: &mut [Trs], mask: impl Fn(usize) -> bool) {
        for (j, tr) in self.tracks.iter().enumerate() {
            if !mask(j) || (tr.t.is_none() && tr.r.is_none() && tr.s.is_none()) {
                continue;
            }
            let prior = out[j];
            out[j] = Trs {
                t: tr
                    .t
                    .as_ref()
                    .map(|k| k.at(t, |a, b, f| a.lerp(b, f)))
                    .unwrap_or(prior.t),
                r: tr
                    .r
                    .as_ref()
                    .map(|k| k.at(t, |a, b, f| a.slerp(b, f)))
                    .unwrap_or(prior.r),
                s: tr
                    .s
                    .as_ref()
                    .map(|k| k.at(t, |a, b, f| a.lerp(b, f)))
                    .unwrap_or(prior.s),
            };
        }
    }
}

pub fn load_clips(rig: &Rig, path: &Path, out: &mut HashMap<String, Clip>) -> Result<(), String> {
    let d = Doc::open(path)?;
    for anim in d.doc.animations() {
        let name = anim.name().unwrap_or("").to_string();
        let mut tracks: Vec<Track> = (0..rig.names.len()).map(|_| Track::default()).collect();
        let mut duration = 0.0f32;
        for ch in anim.channels() {
            let Some(j) = ch.target().node().name().and_then(|n| rig.joint(n)) else {
                continue;
            };
            let r = ch.reader(|b| d.buffers.get(b.index()).map(Vec::as_slice));
            let Some(times) = r.read_inputs().map(|i| i.collect::<Vec<f32>>()) else {
                continue;
            };
            duration = duration.max(times.last().copied().unwrap_or(0.0));
            let interp = ch.sampler().interpolation();
            let step = interp == gltf::animation::Interpolation::Step;
            let cubic = interp == gltf::animation::Interpolation::CubicSpline;
            let pick =
                |len: usize, k: usize| if cubic { k * 3 + 1 } else { k }.min(len.saturating_sub(1));
            match r.read_outputs() {
                Some(gltf::animation::util::ReadOutputs::Translations(v)) => {
                    let v: Vec<Vec3> = v.map(Vec3::from).collect();
                    let values = (0..times.len()).map(|k| v[pick(v.len(), k)]).collect();
                    tracks[j].t = Some(Keys {
                        times,
                        values,
                        step,
                    });
                }
                Some(gltf::animation::util::ReadOutputs::Rotations(v)) => {
                    let v: Vec<Quat> = v
                        .into_f32()
                        .map(|q| Quat::from_array(q).normalize())
                        .collect();
                    let values = (0..times.len()).map(|k| v[pick(v.len(), k)]).collect();
                    tracks[j].r = Some(Keys {
                        times,
                        values,
                        step,
                    });
                }
                Some(gltf::animation::util::ReadOutputs::Scales(v)) => {
                    let v: Vec<Vec3> = v.map(Vec3::from).collect();
                    let values = (0..times.len()).map(|k| v[pick(v.len(), k)]).collect();
                    tracks[j].s = Some(Keys {
                        times,
                        values,
                        step,
                    });
                }
                _ => {}
            }
        }
        out.insert(
            name.clone(),
            Clip {
                name,
                duration: duration.max(0.01),
                tracks,
            },
        );
    }
    Ok(())
}

#[derive(Clone, Copy, Debug)]
pub struct Socket {
    pub joint: usize,
    pub offset: Mat4,
}

pub fn load_sockets(rig: &Rig, path: &Path) -> HashMap<String, Socket> {
    let mut out = HashMap::new();
    let Ok(bytes) = std::fs::read(path) else {
        return out;
    };
    let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
        return out;
    };
    for s in list(&json["sockets"]) {
        let (Some(id), Some(joint)) = (
            s["id"].as_str(),
            s["joint"].as_str().and_then(|j| rig.joint(j)),
        ) else {
            continue;
        };
        let v = |key: &str, n: usize| -> Vec<f32> {
            list(&s[key])
                .iter()
                .map(|x| x.as_f64().unwrap_or(0.0) as f32)
                .take(n)
                .collect()
        };
        let t = v("translation", 3);
        let r = v("rotation", 4);
        let offset = Mat4::from_rotation_translation(
            if r.len() == 4 {
                Quat::from_xyzw(r[0], r[1], r[2], r[3]).normalize()
            } else {
                Quat::IDENTITY
            },
            if t.len() == 3 {
                Vec3::new(t[0], t[1], t[2])
            } else {
                Vec3::ZERO
            },
        );
        out.insert(id.to_string(), Socket { joint, offset });
    }
    out
}

/// The grip frame of an equipment item (its `humanoid-item.json`): where the hand holds it.
pub fn load_grip(path: &Path) -> Mat4 {
    let Ok(bytes) = std::fs::read(path) else {
        return Mat4::IDENTITY;
    };
    let Ok(json) = serde_json::from_slice::<Value>(&bytes) else {
        return Mat4::IDENTITY;
    };
    for f in list(&json["frames"]) {
        if f["name"].as_str() == Some("grip") {
            let v = |key: &str| -> Vec<f32> {
                list(&f[key])
                    .iter()
                    .map(|x| x.as_f64().unwrap_or(0.0) as f32)
                    .collect()
            };
            let t = v("translation");
            let r = v("rotation");
            if t.len() == 3 && r.len() == 4 {
                return Mat4::from_rotation_translation(
                    Quat::from_xyzw(r[0], r[1], r[2], r[3]).normalize(),
                    Vec3::new(t[0], t[1], t[2]),
                );
            }
        }
    }
    Mat4::IDENTITY
}

#[test]
fn distant_models_keep_skinning_attached_to_the_source_vertices() {
    use render_engine::mesh::Shape;
    let mut data = MeshData::shape(Shape::Sphere {
        radius: 1.0,
        sectors: 48,
        stacks: 24,
    });
    assert!(distant_mesh(&MeshData::default()).is_none());
    data.joints = (0..data.positions.len())
        .map(|i| [i as u16, 0, 0, 0])
        .collect();
    data.weights = vec![Vec4::X; data.positions.len()];
    let far = distant_mesh(&data).unwrap();
    assert!(far.indices.len() < data.indices.len() / 2);
    assert!(far.positions.len() < data.positions.len());
    for i in far.indices {
        let k = i as usize;
        let old = far.joints[k][0] as usize;
        assert_eq!(far.positions[k], data.positions[old]);
        assert_eq!(far.weights[k], data.weights[old]);
        assert_eq!(far.normals[k], data.normals[old]);
    }
}

#[test]
fn sparse_grip_changes_only_the_keyed_finger_rotation() {
    let original = Trs {
        t: Vec3::Y,
        r: Quat::from_rotation_x(0.4),
        s: Vec3::ONE,
    };
    let curl = Quat::from_rotation_z(1.);
    let clip = Clip {
        name: "grip".into(),
        duration: 1.,
        tracks: vec![
            Track::default(),
            Track {
                r: Some(Keys {
                    times: vec![0.],
                    values: vec![curl],
                    step: false,
                }),
                ..Default::default()
            },
        ],
    };
    let mut pose = [original; 2];
    clip.sample(0., &mut pose, |_| true);
    assert_eq!(pose[0].matrix(), original.matrix());
    assert_eq!(pose[1].r, curl);
    assert_eq!(pose[1].t, original.t);
    assert_eq!(pose[1].s, original.s);
}

#[test]
fn omitted_material_factors_preserve_steel_and_explicit_zero_preserves_cloth() {
    let steel = serde_json::json!({"roughnessFactor": 0.32});
    let cloth = serde_json::json!({"metallicFactor": 0.0});
    assert_eq!(pbr_factor(Some(&steel), "metallicFactor"), 1.0);
    assert_eq!(pbr_factor(Some(&cloth), "metallicFactor"), 0.0);
    assert_eq!(pbr_factor(Some(&cloth), "roughnessFactor"), 1.0);
}
