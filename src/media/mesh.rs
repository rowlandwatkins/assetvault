//! In-memory 3D mesh: positions, normals, and triangle indices.
//!
//! Parsers for STL (binary + ASCII) and OBJ. 3MF and PLY later.
//! No rendering code here — just the data.

use std::f32;
use std::path::Path;

/// A 3D vertex position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn dot(self, other: Self) -> f32 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn length(self) -> f32 {
        f32::sqrt(self.dot(self))
    }

    pub fn normalized(self) -> Self {
        let len = self.length().max(1e-10);
        Self::new(self.x / len, self.y / len, self.z / len)
    }
}

/// A decoded 3D mesh: triangles defined by indices into `positions`.
#[derive(Debug, Clone, Default)]
pub struct Mesh {
    /// Vertex positions (x, y, z).
    pub positions: Vec<Vec3>,
    /// Triangle indices (three per triangle, counter-clockwise).
    pub indices: Vec<u32>,
    /// Per-vertex normals (optional; computed if missing).
    pub normals: Option<Vec<Vec3>>,
    /// File format that produced this mesh.
    #[allow(dead_code, reason = "retained as mesh metadata for inspection")]
    pub format: String,
}

impl Mesh {
    /// Number of triangles.
    #[allow(dead_code, reason = "retained as a mesh inspection convenience")]
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Compute bounding box (min, max).
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        if self.positions.is_empty() {
            return None;
        }
        let mut min = self.positions[0];
        let mut max = self.positions[0];
        for &p in &self.positions[1..] {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            min.z = min.z.min(p.z);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            max.z = max.z.max(p.z);
        }
        Some((min, max))
    }

    /// Compute per-vertex normals from triangle geometry (flat shading).
    pub fn compute_normals(&mut self) {
        if !self.normals.is_none() {
            return;
        }
        let mut normals = vec![Vec3::new(0.0, 0.0, 0.0); self.positions.len()];
        for tri in self.indices.as_chunks::<3>().0 {
            let [a, b, c] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            let pa = self.positions[a];
            let pb = self.positions[b];
            let pc = self.positions[c];
            let normal = (pb - pa).cross(pc - pa).normalized();
            normals[a] += normal;
            normals[b] += normal;
            normals[c] += normal;
        }
        for n in normals.iter_mut() {
            *n = n.normalized();
        }
        self.normals = Some(normals);
    }

    /// Ensure `normals` is present and has exactly one entry per vertex.
    /// (Some loaders — e.g. OBJ — may supply face-level or missing normals.)
    pub fn ensure_normals(&mut self) {
        let valid = self
            .normals
            .as_ref()
            .is_some_and(|n| n.len() == self.positions.len());
        if !valid {
            self.normals = None;
            self.compute_normals();
        }
    }

    /// Load a mesh from a file (STL or OBJ based on extension).
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
        Self::from_bytes(path, &bytes)
    }

    pub fn from_bytes(path: &Path, bytes: &[u8]) -> Result<Self, String> {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        match ext.as_str() {
            "stl" => Self::from_stl_bytes(bytes),
            "obj" => Self::from_obj_bytes(bytes),
            "3mf" => Self::from_3mf_bytes(bytes),
            other => Err(format!("unsupported 3D format: .{other}")),
        }
    }

    /// Parse a binary STL file.
    pub fn from_stl_bytes(data: &[u8]) -> Result<Self, String> {
        // Binary STL: 80-byte header + 4-byte triangle count + 50 bytes per triangle
        if data.len() < 84 {
            // Too small for binary; try ASCII
            return Self::from_stl_ascii(data);
        }

        // Check if it looks like ASCII STL
        let header = &data[..80.min(data.len())];
        let header_str = String::from_utf8_lossy(header);
        if header_str
            .trim_start()
            .to_ascii_lowercase()
            .starts_with("solid")
            && data.windows(5).any(|w| w == b"facet")
        {
            return Self::from_stl_ascii(data);
        }

        let tri_count = u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize;
        let expected_len = 84 + tri_count * 50;
        if data.len() < expected_len {
            return Err(format!(
                "binary STL: expected {expected_len} bytes, got {}",
                data.len()
            ));
        }

        let mut positions = Vec::with_capacity(tri_count * 3);
        let mut indices = Vec::with_capacity(tri_count * 3);

        for i in 0..tri_count {
            let offset = 84 + i * 50;
            // Normal (12 bytes) — we'll recompute normals later
            // Vertex 1 (12 bytes)
            let v1 = read_f32x3(&data[offset + 12..offset + 24]);
            // Vertex 2 (12 bytes)
            let v2 = read_f32x3(&data[offset + 24..offset + 36]);
            // Vertex 3 (12 bytes)
            let v3 = read_f32x3(&data[offset + 36..offset + 48]);
            // Attribute byte count (2 bytes) — ignored

            let base = positions.len() as u32;
            positions.push(v1);
            positions.push(v2);
            positions.push(v3);
            indices.extend_from_slice(&[base, base + 1, base + 2]);
        }

        let mut mesh = Mesh {
            positions,
            indices,
            normals: None,
            format: "STL (binary)".to_string(),
        };
        mesh.compute_normals();
        Ok(mesh)
    }

    /// Parse an ASCII STL file.
    pub fn from_stl_ascii(data: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(data).map_err(|_| "ASCII STL is not valid UTF-8")?;
        let mut positions = Vec::new();
        let mut indices = Vec::new();

        for line in text.lines() {
            let trimmed = line.trim();
            if let Some(vertex) = trimmed.strip_prefix("vertex ") {
                let parts: Vec<&str> = vertex.split_whitespace().collect();
                if parts.len() >= 3 {
                    let x: f32 = parts[0].parse().map_err(|_| "bad vertex x")?;
                    let y: f32 = parts[1].parse().map_err(|_| "bad vertex y")?;
                    let z: f32 = parts[2].parse().map_err(|_| "bad vertex z")?;
                    positions.push(Vec3::new(x, y, z));
                    if positions.len() % 3 == 0 {
                        let base = (positions.len() - 3) as u32;
                        indices.extend_from_slice(&[base, base + 1, base + 2]);
                    }
                }
            }
        }

        if positions.is_empty() {
            return Err("no vertices found in ASCII STL".to_string());
        }

        let mut mesh = Mesh {
            positions,
            indices,
            normals: None,
            format: "STL (ASCII)".to_string(),
        };
        mesh.compute_normals();
        Ok(mesh)
    }

    /// Parse a Wavefront OBJ file.
    /// Parse a 3MF file (a ZIP containing an XML `.model` part).
    pub fn from_3mf_bytes(data: &[u8]) -> Result<Self, String> {
        let xml = read_3mf_model_part(data)?;
        let text = String::from_utf8_lossy(&xml);
        let mut mesh = parse_3mf_xml(&text)?;
        mesh.compute_normals();
        Ok(mesh)
    }

    pub fn from_obj_bytes(data: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(data).map_err(|_| "OBJ is not valid UTF-8")?;
        let mut positions: Vec<Vec3> = Vec::new();
        let mut normals: Vec<Vec3> = Vec::new();
        // Faces as triangles of (position index, optional normal index).
        let mut tris: Vec<[(usize, Option<usize>); 3]> = Vec::new();

        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('#') || trimmed.is_empty() {
                continue;
            }

            let parts: Vec<&str> = trimmed.split_whitespace().collect();
            match parts[0] {
                "v" => {
                    if parts.len() >= 4 {
                        let x: f32 = parts[1].parse().map_err(|_| "bad v x")?;
                        let y: f32 = parts[2].parse().map_err(|_| "bad v y")?;
                        let z: f32 = parts[3].parse().map_err(|_| "bad v z")?;
                        positions.push(Vec3::new(x, y, z));
                    }
                }
                "vn" => {
                    if parts.len() >= 4 {
                        let x: f32 = parts[1].parse().map_err(|_| "bad vn x")?;
                        let y: f32 = parts[2].parse().map_err(|_| "bad vn y")?;
                        let z: f32 = parts[3].parse().map_err(|_| "bad vn z")?;
                        normals.push(Vec3::new(x, y, z));
                    }
                }
                "f" => {
                    // Face: f v1 v2 v3 ...  or  f v1/vt1/vn1 ...  (1-based, may
                    // have more than 3 vertices — fan triangulate).
                    let mut verts: Vec<(usize, Option<usize>)> = Vec::new();
                    for vert in &parts[1..] {
                        let idx_parts: Vec<&str> = vert.split('/').collect();
                        let pos_idx: i64 = idx_parts[0].parse().map_err(|_| "bad face index")?;
                        let pos_idx = if pos_idx > 0 {
                            (pos_idx - 1) as usize
                        } else {
                            positions.len().wrapping_sub((-pos_idx) as usize)
                        };
                        let n_idx = if idx_parts.len() >= 3 && !idx_parts[2].is_empty() {
                            let n: i64 = idx_parts[2].parse().map_err(|_| "bad normal index")?;
                            Some(if n > 0 {
                                (n - 1) as usize
                            } else {
                                normals.len().wrapping_sub((-n) as usize)
                            })
                        } else {
                            None
                        };
                        if pos_idx < positions.len() {
                            verts.push((pos_idx, n_idx));
                        }
                    }
                    if verts.len() >= 3 {
                        for k in 1..verts.len() - 1 {
                            tris.push([verts[0], verts[k], verts[k + 1]]);
                        }
                    }
                }
                _ => {} // ignore vt, usemtl, etc.
            }
        }

        if positions.is_empty() {
            return Err("no vertices found in OBJ".to_string());
        }

        // Use the file's normals only when every face vertex references a valid
        // one; expand vertices per unique (position, normal) pair so that
        // `normals.len() == positions.len()` (the renderer's invariant).
        let all_normals_valid = !normals.is_empty()
            && !tris.is_empty()
            && tris
                .iter()
                .flatten()
                .all(|(_, n)| n.is_some_and(|i| i < normals.len()));

        let (positions, normals, indices) = if all_normals_valid {
            let mut out_positions = Vec::new();
            let mut out_normals = Vec::new();
            let mut out_indices = Vec::with_capacity(tris.len() * 3);
            let mut lookup: std::collections::HashMap<(usize, usize), u32> =
                std::collections::HashMap::new();
            for tri in &tris {
                for &(pos_idx, n_idx) in tri {
                    let n_idx = n_idx.unwrap_or(0);
                    let key = (pos_idx, n_idx);
                    let idx = *lookup.entry(key).or_insert_with(|| {
                        let idx = out_positions.len() as u32;
                        out_positions.push(positions[pos_idx]);
                        out_normals.push(normals[n_idx]);
                        idx
                    });
                    out_indices.push(idx);
                }
            }
            (out_positions, Some(out_normals), out_indices)
        } else {
            let mut indices = Vec::with_capacity(tris.len() * 3);
            for tri in &tris {
                for &(pos_idx, _) in tri {
                    indices.push(pos_idx as u32);
                }
            }
            (positions, None, indices)
        };

        let mut mesh = Mesh {
            positions,
            indices,
            normals,
            format: "OBJ".to_string(),
        };
        mesh.ensure_normals();
        Ok(mesh)
    }
}

/// Read three f32 values from a byte slice (little-endian).
fn read_f32x3(data: &[u8]) -> Vec3 {
    fn read_f32(d: &[u8]) -> f32 {
        f32::from_le_bytes([d[0], d[1], d[2], d[3]])
    }
    Vec3::new(
        read_f32(&data[0..4]),
        read_f32(&data[4..8]),
        read_f32(&data[8..12]),
    )
}

/// Subtraction for Vec3.
impl std::ops::Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, rhs: Vec3) -> Vec3 {
        Vec3::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

/// Addition for Vec3.
impl std::ops::Add for Vec3 {
    type Output = Vec3;
    fn add(self, rhs: Vec3) -> Vec3 {
        Vec3::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

/// In-place addition for Vec3.
impl std::ops::AddAssign for Vec3 {
    fn add_assign(&mut self, rhs: Vec3) {
        self.x += rhs.x;
        self.y += rhs.y;
        self.z += rhs.z;
    }
}

// ─── 3MF helpers ────────────────────────────────────────────────────────────

/// Extract the `.model` XML part from a 3MF (ZIP) archive.
fn read_3mf_model_part(data: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(data))
        .map_err(|e| format!("3MF: cannot read zip: {e}"))?;
    // Prefer the conventional part name, else the first *.model entry.
    let mut chosen = None;
    for i in 0..archive.len() {
        let entry = archive.by_index_data(i).map_err(|e| e.to_string())?;
        let name = entry
            .name()
            .map_err(|e| format!("3MF: invalid part name: {e}"))?;
        if name == "3D/3dmodel.model" {
            chosen = Some(i);
            break;
        }
        if chosen.is_none() && name.to_ascii_lowercase().ends_with(".model") {
            chosen = Some(i);
        }
    }
    let index = chosen.ok_or_else(|| "3MF: no .model part found".to_string())?;
    let mut out = Vec::new();
    archive
        .by_index(index)
        .map_err(|e| format!("3MF: cannot open model part: {e}"))?
        .read_to_end(&mut out)
        .map_err(|e| format!("3MF: cannot read model part: {e}"))?;
    Ok(out)
}

fn read_3mf_xml_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let start = tag.find(&key)? + key.len();
    let rest = &tag[start..];
    let end = rest.find('"')?;
    Some(&rest[..end])
}

fn read_3mf_xml_attr_f32(tag: &str, name: &str) -> Option<f32> {
    read_3mf_xml_attr(tag, name)?.trim().parse().ok()
}

fn read_3mf_xml_attr_u32(tag: &str, name: &str) -> Option<u32> {
    read_3mf_xml_attr(tag, name)?.trim().parse().ok()
}

/// Parse 3MF `.model` XML into a mesh (all objects merged).
fn parse_3mf_xml(xml: &str) -> Result<Mesh, String> {
    // Unit scale to millimetres.
    let scale = xml
        .find("<model")
        .and_then(|i| {
            let rest = &xml[i..];
            let end = rest.find('>')?;
            read_3mf_xml_attr(&rest[..end], "unit").map(|u| match u {
                "micron" => 0.001,
                "centimeter" => 10.0,
                "inch" => 25.4,
                "foot" => 304.8,
                "meter" => 1000.0,
                _ => 1.0, // millimeter / default
            })
        })
        .unwrap_or(1.0);

    let mut positions: Vec<Vec3> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();

    // Each <object> has its own vertex index space.
    let mut rest = xml;
    while let Some(obj_start) = rest.find("<object") {
        let after = &rest[obj_start..];
        let obj_end = match after.find("</object>") {
            Some(e) => e,
            None => break,
        };
        let block = &after[..obj_end];

        let mut local_positions: Vec<Vec3> = Vec::new();
        for chunk in block.split("<vertex ").skip(1) {
            let tag_end = chunk.find('>').ok_or("3MF: malformed <vertex>")?;
            let tag = &chunk[..tag_end];
            let x = read_3mf_xml_attr_f32(tag, "x").ok_or("3MF: vertex missing x")?;
            let y = read_3mf_xml_attr_f32(tag, "y").ok_or("3MF: vertex missing y")?;
            let z = read_3mf_xml_attr_f32(tag, "z").ok_or("3MF: vertex missing z")?;
            local_positions.push(Vec3::new(x * scale, y * scale, z * scale));
        }

        let mut local_indices: Vec<u32> = Vec::new();
        for chunk in block.split("<triangle ").skip(1) {
            let tag_end = chunk.find('>').ok_or("3MF: malformed <triangle>")?;
            let tag = &chunk[..tag_end];
            let v1 = read_3mf_xml_attr_u32(tag, "v1").ok_or("3MF: triangle missing v1")?;
            let v2 = read_3mf_xml_attr_u32(tag, "v2").ok_or("3MF: triangle missing v2")?;
            let v3 = read_3mf_xml_attr_u32(tag, "v3").ok_or("3MF: triangle missing v3")?;
            local_indices.extend([v1, v2, v3]);
        }

        let base = positions.len() as u32;
        positions.extend(local_positions);
        indices.extend(local_indices.into_iter().map(|i| i + base));

        rest = &after[obj_end + "</object>".len()..];
    }

    if positions.is_empty() || indices.is_empty() {
        return Err("3MF: no mesh geometry found".to_string());
    }

    Ok(Mesh {
        positions,
        indices,
        normals: None,
        format: "3MF".to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zipped_3mf_loads_conventional_part_and_fallback_from_memory() {
        use std::io::{Cursor, Write};
        use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
        let model = br#"<model unit="centimeter"><resources><object id="1"><mesh>
            <vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/>
            <vertex x="0" y="1" z="0"/></vertices>
            <triangles><triangle v1="0" v2="1" v3="2"/></triangles>
            </mesh></object></resources></model>"#;
        for (method, name) in [
            (CompressionMethod::Deflated, "3D/3dmodel.model"),
            (CompressionMethod::Stored, "parts/triangle.MODEL"),
        ] {
            let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
            let options = SimpleFileOptions::default().compression_method(method);
            if name == "3D/3dmodel.model" {
                zip.start_file("other.model", options).unwrap();
                zip.write_all(b"ignored").unwrap();
            }
            zip.start_file(name, options).unwrap();
            zip.write_all(model).unwrap();
            let data = zip.finish().unwrap().into_inner();
            let mesh = Mesh::from_bytes(Path::new("triangle.3mf"), &data).unwrap();
            assert_eq!(mesh.indices, [0, 1, 2]);
            assert_eq!(mesh.positions[1].x, 10.0);
            assert_eq!(mesh.normals.unwrap().len(), 3);
            assert!(Mesh::from_3mf_bytes(&data[..8]).is_err());
        }
    }

    #[test]
    fn binary_stl_single_triangle() {
        // Build a minimal binary STL: 1 triangle
        let mut data = vec![0u8; 84]; // 80-byte header + 4-byte tri count
        data[80..84].copy_from_slice(&1u32.to_le_bytes()); // 1 triangle
        // Normal (ignored)
        data.extend_from_slice(&[0u8; 12]);
        // Triangle 1
        data.extend_from_slice(&1.0f32.to_le_bytes()); // v1.x
        data.extend_from_slice(&0.0f32.to_le_bytes()); // v1.y
        data.extend_from_slice(&0.0f32.to_le_bytes()); // v1.z
        data.extend_from_slice(&0.0f32.to_le_bytes()); // v2.x
        data.extend_from_slice(&1.0f32.to_le_bytes()); // v2.y
        data.extend_from_slice(&0.0f32.to_le_bytes()); // v2.z
        data.extend_from_slice(&0.0f32.to_le_bytes()); // v3.x
        data.extend_from_slice(&0.0f32.to_le_bytes()); // v3.y
        data.extend_from_slice(&1.0f32.to_le_bytes()); // v3.z
        data.extend_from_slice(&0u16.to_le_bytes()); // attribute byte count

        let mesh = Mesh::from_stl_bytes(&data).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices.len(), 3);
        assert_eq!(mesh.triangle_count(), 1);
        assert!(mesh.normals.is_some());

        let (min, max) = mesh.bounds().unwrap();
        assert_eq!(min, Vec3::new(0.0, 0.0, 0.0));
        assert_eq!(max, Vec3::new(1.0, 1.0, 1.0));
    }

    #[test]
    fn ascii_stl_single_triangle() {
        let stl = b"solid test
  facet normal 0 0 1
    outer loop
      vertex 0 0 0
      vertex 1 0 0
      vertex 0 1 0
    endloop
  endfacet
endsolid test";

        let mesh = Mesh::from_stl_ascii(stl).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices.len(), 3);
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn obj_simple_triangle() {
        let obj = b"v 0 0 0
v 1 0 0
v 0 1 0
f 1 2 3";

        let mesh = Mesh::from_obj_bytes(obj).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.indices.len(), 3);
        assert_eq!(mesh.triangle_count(), 1);
        assert!(mesh.normals.is_some()); // computed
    }

    #[test]
    fn obj_with_normals() {
        let obj = b"v 0 0 0
v 1 0 0
v 0 1 0
vn 0 0 1
f 1//1 2//1 3//1";

        let mesh = Mesh::from_obj_bytes(obj).unwrap();
        assert_eq!(mesh.positions.len(), 3);
        assert_eq!(mesh.triangle_count(), 1);
        assert!(mesh.normals.is_some());
        // Normals are expanded per vertex: len == positions.len().
        assert_eq!(mesh.normals.as_ref().unwrap().len(), mesh.positions.len());
    }

    #[test]
    fn obj_quad_with_face_normals_triangulates() {
        // A cube with quads and one normal per face (like a typical export).
        let obj = b"v -1 -1 -1
v 1 -1 -1
v 1 1 -1
v -1 1 -1
v -1 -1 1
v 1 -1 1
v 1 1 1
v -1 1 1
vn 0 0 -1
vn 0 0 1
vn 0 -1 0
vn 0 1 0
vn -1 0 0
vn 1 0 0
f 1//1 4//1 3//1 2//1
f 5//2 6//2 7//2 8//2
f 1//3 2//3 6//3 5//3
f 3//4 4//4 8//4 7//4
f 1//5 5//5 8//5 4//5
f 2//6 3//6 7//6 6//6";

        let mesh = Mesh::from_obj_bytes(obj).unwrap();
        assert_eq!(mesh.triangle_count(), 12);
        // Every vertex has a normal (renderer invariant).
        assert_eq!(mesh.normals.as_ref().unwrap().len(), mesh.positions.len());
        // Rendering must not panic.
        let mut renderer = crate::media::render3d::Renderer::new(64, 64);
        renderer.load_mesh(mesh);
        assert!(renderer.render().is_some());
    }

    #[test]
    fn obj_without_normals_gets_computed_normals() {
        let obj = b"v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
f 1 2 3 4";
        let mesh = Mesh::from_obj_bytes(obj).unwrap();
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(mesh.normals.as_ref().unwrap().len(), mesh.positions.len());
    }

    #[test]
    fn obj_uv_face() {
        let obj = b"v 0 0 0
v 1 0 0
v 0 1 0
vt 0 0
vt 1 0
vt 0 1
f 1/1 2/2 3/3";

        let mesh = Mesh::from_obj_bytes(obj).unwrap();
        assert_eq!(mesh.triangle_count(), 1);
    }

    #[test]
    fn empty_stl_fails() {
        let result = Mesh::from_stl_ascii(b"solid test\nendsolid test");
        assert!(result.is_err());
    }

    #[test]
    fn empty_obj_fails() {
        let result = Mesh::from_obj_bytes(b"# just a comment\n");
        assert!(result.is_err());
    }

    #[test]
    fn vec3_math() {
        let a = Vec3::new(1.0, 0.0, 0.0);
        let b = Vec3::new(0.0, 1.0, 0.0);
        let c = a.cross(b);
        assert_eq!(c, Vec3::new(0.0, 0.0, 1.0));
        assert!((a.dot(b) - 0.0).abs() < 1e-6);
        assert!((a.length() - 1.0).abs() < 1e-6);
        let n = Vec3::new(3.0, 4.0, 0.0).normalized();
        assert!((n.length() - 1.0).abs() < 1e-6);
    }
}
