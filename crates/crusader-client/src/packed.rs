//! Packed glTF: `EXT_meshopt_compression` buffer views decoded by meshoptimizer's decoder, and
//! `KHR_mesh_quantization` accessors read as floats. Ported from the owner's mmorpg client
//! (`presentation/skinned/packed.rs`), native decoder only.

use serde_json::Value;

const FLOAT: u64 = 5126;

/// The JSON of a binary glTF and its buffers, every compressed view decoded.
pub fn open(glb: &[u8]) -> Result<(Value, Vec<Vec<u8>>), String> {
    let chunk = |at: usize| -> Option<&[u8]> {
        let length = u32::from_le_bytes(glb.get(at..at + 4)?.try_into().ok()?) as usize;
        glb.get(at + 8..at + 8 + length)
    };
    let text = chunk(12).ok_or("not a binary glTF")?;
    let mut json: Value = serde_json::from_slice(text).map_err(|e| e.to_string())?;
    let mut buffers = vec![chunk(20 + text.len()).unwrap_or_default().to_vec()];
    let named = json["buffers"].as_array().map_or(1, Vec::len);
    buffers.resize_with(named.max(1), Vec::new);
    decode_views(&mut json, &mut buffers)?;
    Ok((json, buffers))
}

/// Replaces every compressed view of `json` with a view of its decoded bytes, appended to
/// `buffers` as a buffer of its own.
fn decode_views(json: &mut Value, buffers: &mut Vec<Vec<u8>>) -> Result<(), String> {
    for view in json
        .get_mut("bufferViews")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
    {
        let Some(packed) = view.pointer("/extensions/EXT_meshopt_compression").cloned() else {
            continue;
        };
        let size = |name: &str| packed[name].as_u64().unwrap_or(0) as usize;
        let (offset, length) = (size("byteOffset"), size("byteLength"));
        let source = buffers
            .get(size("buffer"))
            .and_then(|buffer| buffer.get(offset..offset + length))
            .ok_or("a compressed view lies outside its buffer")?;
        let data = decode(
            source,
            packed["mode"].as_str().unwrap_or_default(),
            packed["filter"].as_str().unwrap_or("NONE"),
            size("count"),
            size("byteStride"),
        )?;
        view["buffer"] = buffers.len().into();
        view["byteOffset"] = 0.into();
        view["byteLength"] = data.len().into();
        buffers.push(data);
    }
    Ok(())
}

/// Calls `$body` with `$element` the `[u32; K]` vertex of a `$stride`-byte stride (4 to 128).
macro_rules! by_stride {
    ($stride:expr, $element:ident => $body:expr, $($k:literal)*) => {
        match $stride {
            $(stride if stride == $k * 4 => {
                type $element = [u32; $k];
                $body
            })*
            stride => Err(format!("unsupported compressed vertex stride {stride}")),
        }
    };
}

/// One compressed view's `count` elements of `stride` bytes, decoded and filtered.
fn decode(
    source: &[u8],
    mode: &str,
    filter: &str,
    count: usize,
    stride: usize,
) -> Result<Vec<u8>, String> {
    let failed = |error: meshopt::Error| format!("meshopt {mode} decode failed: {error}");
    match (mode, filter, stride) {
        ("TRIANGLES", "NONE", 2) => meshopt::decode_index_buffer::<u16>(source, count)
            .map(|data| bytemuck::cast_slice(&data).to_vec())
            .map_err(failed),
        ("TRIANGLES", "NONE", 4) => meshopt::decode_index_buffer::<u32>(source, count)
            .map(|data| bytemuck::cast_slice(&data).to_vec())
            .map_err(failed),
        ("INDICES", "NONE", 2) => meshopt::decode_index_sequence::<u16>(source, count)
            .map(|data| bytemuck::cast_slice(&data).to_vec())
            .map_err(failed),
        ("INDICES", "NONE", 4) => meshopt::decode_index_sequence::<u32>(source, count)
            .map(|data| bytemuck::cast_slice(&data).to_vec())
            .map_err(failed),
        ("ATTRIBUTES", "OCTAHEDRAL", 4) => {
            let mut data =
                meshopt::decode_vertex_buffer::<[i8; 4]>(source, count).map_err(failed)?;
            meshopt::decode_filter_oct(&mut data);
            Ok(bytemuck::cast_slice(&data).to_vec())
        }
        ("ATTRIBUTES", "OCTAHEDRAL", 8) => {
            let mut data =
                meshopt::decode_vertex_buffer::<[i16; 4]>(source, count).map_err(failed)?;
            meshopt::decode_filter_oct(&mut data);
            Ok(bytemuck::cast_slice(&data).to_vec())
        }
        ("ATTRIBUTES", "QUATERNION", 8) => {
            let mut data =
                meshopt::decode_vertex_buffer::<[i16; 4]>(source, count).map_err(failed)?;
            meshopt::decode_filter_quat(&mut data);
            Ok(bytemuck::cast_slice(&data).to_vec())
        }
        ("ATTRIBUTES", "NONE" | "EXPONENTIAL", stride) => by_stride!(stride, Vertex => {
            let mut data = meshopt::decode_vertex_buffer::<Vertex>(source, count).map_err(failed)?;
            if filter == "EXPONENTIAL" {
                meshopt::decode_filter_exp(&mut data);
            }
            Ok(bytemuck::cast_slice(&data).to_vec())
        }, 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32),
        _ => Err(format!(
            "unsupported compressed view: mode {mode}, filter {filter}, stride {stride}"
        )),
    }
}

/// Accessor `index` of `json` as floats, component after component: normalized integers per the
/// glTF specification, other values as they are.
pub fn numbers(json: &Value, buffers: &[Vec<u8>], index: usize) -> Result<Vec<f32>, String> {
    let accessor = &json["accessors"][index];
    let number = |v: &Value| v.as_u64().unwrap_or(0) as usize;
    let per_element = match accessor["type"].as_str().unwrap_or("SCALAR") {
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" | "MAT2" => 4,
        "MAT3" => 9,
        "MAT4" => 16,
        _ => 1,
    };
    if accessor.get("sparse").is_some() {
        return Err(format!("accessor {index} is sparse"));
    }
    let view = accessor["bufferView"]
        .as_u64()
        .ok_or_else(|| format!("accessor {index} has no view"))?;
    let view = &json["bufferViews"][view as usize];
    let buffer = buffers
        .get(number(&view["buffer"]))
        .ok_or_else(|| format!("accessor {index} names no buffer"))?;
    let component = accessor["componentType"].as_u64().unwrap_or(FLOAT);
    let normalized = accessor["normalized"].as_bool().unwrap_or(false);
    let size = match component {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        _ => 4,
    };
    let stride = match number(&view["byteStride"]) {
        0 => size * per_element,
        stride => stride,
    };
    let start = number(&view["byteOffset"]) + number(&accessor["byteOffset"]);
    let count = number(&accessor["count"]);
    let mut out = Vec::with_capacity(count * per_element);
    for element in 0..count {
        for k in 0..per_element {
            let at = start + element * stride + k * size;
            let b = buffer
                .get(at..at + size)
                .ok_or_else(|| format!("accessor {index} lies outside its buffer"))?;
            let (value, most) = match component {
                5120 => (f32::from(b[0] as i8), 127.0),
                5121 => (f32::from(b[0]), 255.0),
                5122 => (f32::from(i16::from_le_bytes([b[0], b[1]])), 32767.0),
                5123 => (f32::from(u16::from_le_bytes([b[0], b[1]])), 65535.0),
                5125 => (u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32, 1.0),
                _ => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1.0),
            };
            out.push(if normalized {
                (value / most).max(-1.0)
            } else {
                value
            });
        }
    }
    Ok(out)
}
