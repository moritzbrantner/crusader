//! Skinned models out of packed glTF: their primitives in model space, the skeleton at rest and
//! its clips, sampled on the CPU into joint matrices.

use std::collections::HashMap;

use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use render_engine::mesh::MeshData;
use serde_json::Value;

use crate::packed;

fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

fn index(v: &Value) -> Option<usize> {
    v.as_u64().map(|i| i as usize)
}

fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let v = v.as_array()?;
    Some(std::array::from_fn(|k| {
        v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32
    }))
}

/// A joint's place in its parent.
#[derive(Clone, Copy, Debug)]
pub struct Trs {
    pub t: Vec3,
    pub r: Quat,
    pub s: Vec3,
}

impl Trs {
    pub fn read(node: &Value) -> Self {
        Self {
            t: floats(&node["translation"]).map_or(Vec3::ZERO, Vec3::from_array),
            r: floats(&node["rotation"]).map_or(Quat::IDENTITY, Quat::from_array),
            s: floats(&node["scale"]).map_or(Vec3::ONE, Vec3::from_array),
        }
    }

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
    parent: Vec<Option<usize>>,
    pub rest: Vec<Trs>,
    /// What stands above the root joint.
    base: Mat4,
    from_rest: Vec<Mat4>,
}

impl Rig {
    pub fn joint(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    /// Each joint's frame in the model, for `pose`.
    pub fn frames(&self, pose: &[Trs]) -> Vec<Mat4> {
        let mut out: Vec<Mat4> = Vec::with_capacity(pose.len());
        for (local, parent) in pose.iter().zip(&self.parent) {
            out.push(parent.map_or(self.base, |p| out[p]) * local.matrix());
        }
        out
    }

    /// Those frames as the matrices that move the model's vertices from rest.
    pub fn palette(&self, frames: &[Mat4]) -> Vec<Mat4> {
        frames
            .iter()
            .zip(&self.from_rest)
            .map(|(f, r)| *f * *r)
            .collect()
    }
}

/// One material's share of a model.
pub struct Primitive {
    /// The node it hangs from (`lod0`, `Tack`, ...) and its material's name.
    pub node: String,
    pub material: String,
    pub base_color: Vec4,
    pub roughness: f32,
    pub metallic: f32,
    pub mesh: MeshData,
}

#[derive(Clone, Copy)]
enum Path {
    Translation,
    Rotation,
    Scale,
}

struct Track {
    joint: usize,
    path: Path,
    times: Vec<f32>,
    values: Vec<Vec4>,
}

pub struct Clip {
    pub duration: f32,
    tracks: Vec<Track>,
}

impl Clip {
    /// Writes the joints the clip moves at `t` seconds into `pose`.
    pub fn sample(&self, t: f32, pose: &mut [Trs]) {
        for k in &self.tracks {
            let next = k.times.partition_point(|&x| x <= t);
            let (a, b) = (next.saturating_sub(1), next.min(k.times.len() - 1));
            let span = k.times[b] - k.times[a];
            let u = if span > 1e-6 {
                ((t - k.times[a]) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (a, b) = (k.values[a], k.values[b]);
            let joint = &mut pose[k.joint];
            match k.path {
                Path::Translation => joint.t = a.lerp(b, u).truncate(),
                Path::Scale => joint.s = a.lerp(b, u).truncate(),
                Path::Rotation => {
                    joint.r = Quat::from_vec4(a).slerp(Quat::from_vec4(b), u).normalize();
                }
            }
        }
    }
}

pub struct Model {
    pub rig: Rig,
    pub primitives: Vec<Primitive>,
    pub clips: HashMap<String, Clip>,
}

impl Model {
    /// Reads a binary glTF whose skinned meshes share one skeleton.
    pub fn read(glb: &[u8]) -> Result<Self, String> {
        Self::of(packed::open(glb)?)
    }

    /// Reads a glTF of JSON whose buffers `beside` finds by the names it gives them.
    pub fn read_with(
        gltf: &[u8],
        beside: impl Fn(&str) -> Result<Vec<u8>, String>,
    ) -> Result<Self, String> {
        let json: Value = serde_json::from_slice(gltf).map_err(|e| e.to_string())?;
        let buffers = list(&json["buffers"])
            .iter()
            .map(|b| beside(b["uri"].as_str().unwrap_or_default()))
            .collect::<Result<_, _>>()?;
        Self::of((json, buffers))
    }

    fn of((json, buffers): (Value, Vec<Vec<u8>>)) -> Result<Self, String> {
        let numbers = |accessor: &Value| {
            let accessor = index(accessor).ok_or("a missing accessor")?;
            packed::numbers(&json, &buffers, accessor)
        };

        let nodes = list(&json["nodes"]);
        let mut above = vec![None; nodes.len()];
        for (k, node) in nodes.iter().enumerate() {
            for child in list(&node["children"]).iter().filter_map(index) {
                above[child] = Some(k);
            }
        }
        let place = |mut node: Option<usize>| {
            let mut m = Mat4::IDENTITY;
            while let Some(k) = node {
                m = Trs::read(&nodes[k]).matrix() * m;
                node = above[k];
            }
            m
        };
        let joints: Vec<usize> = list(&json["skins"][0]["joints"])
            .iter()
            .filter_map(index)
            .collect();
        let parent: Vec<Option<usize>> = joints
            .iter()
            .map(|&j| above[j].and_then(|p| joints.iter().position(|&x| x == p)))
            .collect();
        if joints.is_empty() || parent.iter().enumerate().any(|(k, p)| *p >= Some(k)) {
            return Err("the skeleton's joints are not listed from the root out".into());
        }
        let mut rig = Rig {
            names: joints
                .iter()
                .map(|&j| nodes[j]["name"].as_str().unwrap_or_default().to_string())
                .collect(),
            base: place(above[joints[0]]),
            from_rest: Vec::new(),
            rest: joints.iter().map(|&j| Trs::read(&nodes[j])).collect(),
            parent,
        };
        let frames = rig.frames(&rig.rest);
        rig.from_rest = frames.iter().map(Mat4::inverse).collect();

        let mut primitives = Vec::new();
        for node in nodes {
            let (Some(mesh), Some(skin)) = (index(&node["mesh"]), index(&node["skin"])) else {
                continue;
            };
            let skin = &json["skins"][skin];
            if skin["joints"] != json["skins"][0]["joints"] {
                return Err("the skins do not share one skeleton".into());
            }
            // Stored positions are quantized; the way back is folded into the inverse binds.
            let bind = numbers(&skin["inverseBindMatrices"])?;
            let whole =
                frames[0] * Mat4::from_cols_slice(bind.get(..16).ok_or("no inverse binds")?);
            let turn = whole.inverse().transpose();
            for primitive in list(&json["meshes"][mesh]["primitives"]) {
                let read = |name: &str| match primitive["attributes"].get(name) {
                    Some(accessor) => numbers(accessor),
                    None => Ok(Vec::new()),
                };
                let material = &json["materials"][index(&primitive["material"]).unwrap_or(0)];
                let pbr = &material["pbrMetallicRoughness"];
                let factor = |name: &str| pbr[name].as_f64().unwrap_or(1.0) as f32;
                primitives.push(Primitive {
                    node: node["name"].as_str().unwrap_or_default().to_string(),
                    material: material["name"].as_str().unwrap_or_default().to_string(),
                    base_color: floats(&pbr["baseColorFactor"]).map_or(Vec4::ONE, Vec4::from_array),
                    roughness: factor("roughnessFactor"),
                    metallic: factor("metallicFactor"),
                    mesh: MeshData {
                        positions: read("POSITION")?
                            .as_chunks::<3>()
                            .0
                            .iter()
                            .map(|v| whole.transform_point3(Vec3::from_array(*v)))
                            .collect(),
                        normals: read("NORMAL")?
                            .as_chunks::<3>()
                            .0
                            .iter()
                            .map(|v| turn.transform_vector3(Vec3::from_array(*v)))
                            .map(|n| n.normalize_or(Vec3::Y))
                            .collect(),
                        uvs: read("TEXCOORD_0")?
                            .as_chunks::<2>()
                            .0
                            .iter()
                            .map(|v| Vec2::from_array(*v))
                            .collect(),
                        colors: read("COLOR_0")?
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|v| Vec4::from_array(*v))
                            .collect(),
                        joints: read("JOINTS_0")?
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|v| std::array::from_fn(|k| v[k] as u16))
                            .collect(),
                        weights: read("WEIGHTS_0")?
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .map(|v| Vec4::from_array(*v))
                            .collect(),
                        indices: numbers(&primitive["indices"])?
                            .into_iter()
                            .map(|i| i as u32)
                            .collect(),
                        ..MeshData::default()
                    },
                });
            }
        }

        let mut clips = HashMap::new();
        for animation in list(&json["animations"]) {
            let mut clip = Clip {
                duration: 0.0,
                tracks: Vec::new(),
            };
            for channel in list(&animation["channels"]) {
                let target = &channel["target"];
                let Some(joint) =
                    index(&target["node"]).and_then(|n| joints.iter().position(|&j| j == n))
                else {
                    continue;
                };
                let (path, width) = match target["path"].as_str() {
                    Some("translation") => (Path::Translation, 3),
                    Some("rotation") => (Path::Rotation, 4),
                    Some("scale") => (Path::Scale, 3),
                    _ => continue,
                };
                let sampler = &animation["samplers"][index(&channel["sampler"]).unwrap_or(0)];
                let times = numbers(&sampler["input"])?;
                let values: Vec<Vec4> = numbers(&sampler["output"])?
                    .chunks_exact(width)
                    .map(|v| Vec4::new(v[0], v[1], v[2], v.get(3).copied().unwrap_or(0.0)))
                    .collect();
                if times.is_empty() || values.len() != times.len() {
                    return Err("a clip is not keyed linearly".into());
                }
                clip.duration = clip.duration.max(times[times.len() - 1]);
                clip.tracks.push(Track {
                    joint,
                    path,
                    times,
                    values,
                });
            }
            let name = animation["name"].as_str().unwrap_or_default();
            clips.insert(name.to_string(), clip);
        }
        Ok(Self {
            rig,
            primitives,
            clips,
        })
    }
}

/// `mesh` with only the triangles whose three corners `keep` keeps.
pub fn cut(mesh: &MeshData, keep: impl Fn(usize) -> bool) -> MeshData {
    let indices = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|t| t.iter().all(|&i| keep(i as usize)))
        .flatten()
        .copied()
        .collect();
    gather(mesh, indices)
}

/// `mesh` simplified toward `share` of its triangles, straying at most `error` of its size.
pub fn coarser(mesh: &MeshData, share: f32, error: f32) -> MeshData {
    let positions: Vec<[f32; 3]> = mesh.positions.iter().map(|p| p.to_array()).collect();
    let indices = meshopt::simplify_decoder(
        &mesh.indices,
        &positions,
        (mesh.indices.len() as f32 * share) as usize / 3 * 3,
        error,
        meshopt::SimplifyOptions::RegularizeLight,
        None,
    );
    gather(mesh, indices)
}

/// `mesh` drawn by `indices`, keeping only the vertices they name.
fn gather(mesh: &MeshData, mut indices: Vec<u32>) -> MeshData {
    let mut place = vec![u32::MAX; mesh.positions.len()];
    let mut used = Vec::new();
    for i in &mut indices {
        let old = *i as usize;
        if place[old] == u32::MAX {
            place[old] = used.len() as u32;
            used.push(old);
        }
        *i = place[old];
    }
    fn pick<T: Copy>(stream: &[T], used: &[usize]) -> Vec<T> {
        if stream.is_empty() {
            return Vec::new();
        }
        used.iter().map(|&i| stream[i]).collect()
    }
    MeshData {
        positions: pick(&mesh.positions, &used),
        normals: pick(&mesh.normals, &used),
        uvs: pick(&mesh.uvs, &used),
        colors: pick(&mesh.colors, &used),
        tangents: pick(&mesh.tangents, &used),
        joints: pick(&mesh.joints, &used),
        weights: pick(&mesh.weights, &used),
        indices,
        ..MeshData::default()
    }
}

/// Everything as one untextured mesh, to cast shadows with.
pub fn merged<'a>(meshes: impl IntoIterator<Item = &'a MeshData>) -> MeshData {
    let mut all = MeshData::default();
    for m in meshes {
        let from = all.positions.len() as u32;
        all.positions.extend_from_slice(&m.positions);
        all.normals.extend_from_slice(&m.normals);
        all.joints.extend_from_slice(&m.joints);
        all.weights.extend_from_slice(&m.weights);
        all.indices.extend(m.indices.iter().map(|i| i + from));
    }
    all
}
