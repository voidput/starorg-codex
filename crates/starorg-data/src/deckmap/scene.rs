//! The deck map's input: every triangle of a GLB with the node it belongs to, and every node
//! (named or not) with its place, in the ship's own frame (glTF's Y-up turned back to
//! CryEngine's Z-up, as the STL writer does). And the light export that makes the GLB: the
//! ship with its interiors and attached items, no materials, no lights.

use crate::assets::{AssetArchive, AssetError, AssetResult, find_record, model, record_short_name};

type Mat = [[f32; 4]; 4];

const IDENTITY: Mat = [
    [1.0, 0.0, 0.0, 0.0],
    [0.0, 1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0, 0.0],
    [0.0, 0.0, 0.0, 1.0],
];

fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut m = [[0f32; 4]; 4];
    for (c, col) in m.iter_mut().enumerate() {
        for (r, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    m
}

/// A point through `m`, then Y-up -> Z-up.
fn apply(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    let x = m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2] + m[3][0];
    let y = m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2] + m[3][1];
    let z = m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2] + m[3][2];
    [x, -z, y]
}

/// One node of the scene.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneNode {
    /// The node's name, else its mesh's (interior placements carry only the mesh name).
    pub name: String,
    pub parent: Option<u32>,
    /// The node's origin.
    pub pos: [f32; 3],
    /// Inside an interior container (`interior_<name>` or below it).
    pub interior: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub triangles: Vec<[[f32; 3]; 3]>,
    /// Per triangle, its node in `nodes`.
    pub tri_node: Vec<u32>,
    pub nodes: Vec<SceneNode>,
}

impl Scene {
    /// The node's path from the root, `/`-joined.
    pub fn path(&self, n: u32) -> String {
        let mut parts = Vec::new();
        let mut at = Some(n);
        while let Some(i) = at {
            let node = &self.nodes[i as usize];
            parts.push(node.name.as_str());
            at = node.parent;
        }
        parts.reverse();
        parts.join("/")
    }
}

/// The scene of a GLB's default scene.
pub fn from_glb(glb: &[u8]) -> AssetResult<Scene> {
    let g = gltf::Gltf::from_slice(glb).map_err(|e| AssetError::invalid(format!("GLB: {e}")))?;
    let blob = g.blob.as_deref();
    let roots: Vec<gltf::Node> = match g.default_scene().or_else(|| g.scenes().next()) {
        Some(s) => s.nodes().collect(),
        None => g.nodes().collect(),
    };
    let mut out = Scene::default();
    let mut stack: Vec<(gltf::Node, Mat, Option<u32>)> = roots
        .into_iter()
        .rev()
        .map(|n| (n, IDENTITY, None))
        .collect();
    while let Some((node, parent, up)) = stack.pop() {
        let world = mul(&parent, &node.transform().matrix());
        let name = node
            .name()
            .or_else(|| node.mesh().and_then(|m| m.name()))
            .map(str::to_string)
            .unwrap_or_default();
        let interior =
            name.starts_with("interior_") || up.is_some_and(|p| out.nodes[p as usize].interior);
        let id = out.nodes.len() as u32;
        out.nodes.push(SceneNode {
            name,
            parent: up,
            pos: apply(&world, [0.0; 3]),
            interior,
        });
        if let Some(mesh) = node.mesh() {
            for prim in mesh.primitives() {
                if prim.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let reader = prim.reader(|b| match b.source() {
                    gltf::buffer::Source::Bin => blob,
                    gltf::buffer::Source::Uri(_) => None,
                });
                let Some(pos) = reader.read_positions() else {
                    continue;
                };
                let pos: Vec<[f32; 3]> = pos.map(|p| apply(&world, p)).collect();
                let idx: Vec<u32> = match reader.read_indices() {
                    Some(i) => i.into_u32().collect(),
                    None => (0..pos.len() as u32).collect(),
                };
                for t in idx.as_chunks::<3>().0 {
                    let get = |i: u32| pos.get(i as usize).copied();
                    if let (Some(a), Some(b), Some(c)) = (get(t[0]), get(t[1]), get(t[2])) {
                        out.triangles.push([a, b, c]);
                        out.tri_node.push(id);
                    }
                }
            }
        }
        let kids: Vec<gltf::Node> = node.children().collect();
        for c in kids.into_iter().rev() {
            stack.push((c, world, Some(id)));
        }
    }
    Ok(out)
}

/// What [`export_glb`] made.
pub struct Exported {
    pub glb: Vec<u8>,
    pub name: String,
    pub record: String,
    pub lod: u32,
}

/// StarBreaker's options for the deck map: geometry only, with the interior containers and
/// the attached items (seats, beds, doors fitted by the loadout), no lights.
pub fn export_options(lod: u32) -> starbreaker_3d::ExportOptions {
    starbreaker_3d::ExportOptions {
        material_mode: starbreaker_3d::MaterialMode::None,
        include_interior: true,
        include_attachments: true,
        include_lights: false,
        lod_level: lod.min(model::MAX_LOD),
        ..starbreaker_3d::ExportOptions::default()
    }
}

/// The ship `what` as a GLB in memory ([`export_options`]).
pub fn export_glb(
    a: &AssetArchive,
    what: &str,
    lod: u32,
    progress: &(dyn Fn(f32, &str) -> bool + Sync),
) -> AssetResult<Exported> {
    let db = a.db()?;
    let r = find_record(db, what)?;
    if Some(r.struct_id()) != db.struct_id("EntityClassDefinition") {
        return Err(AssetError::invalid(format!(
            "{} is not an entity (EntityClassDefinition); only entities have models",
            db.resolve_string2(r.name_offset)
        )));
    }
    let lods = model::root_lods(db, a.p4k(), r);
    let lod = model::effective_lod(lod, &lods);
    let opts = export_options(lod);
    let glb = crate::extract::guarded("deck map export", || {
        let idx = starbreaker_datacore::loadout::EntityIndex::new(db);
        let tree = starbreaker_datacore::loadout::resolve_loadout_indexed(&idx, r);
        let p = starbreaker_common::Progress::with_callback(progress);
        starbreaker_3d::assemble_glb_with_loadout_with_progress(
            db,
            a.p4k(),
            r,
            &tree,
            &opts,
            Some(&p),
            None,
            None,
            None,
        )
        .map(|x| x.glb)
        .map_err(|e| crate::extract::ExtractError::Output(e.to_string()))
    })
    .map_err(|e| AssetError::internal(e.to_string()))?;
    if glb.is_empty() {
        return Err(AssetError::internal("the export returned no GLB"));
    }
    Ok(Exported {
        glb,
        name: record_short_name(db, r),
        record: r.id.to_string(),
        lod,
    })
}

#[cfg(test)]
mod tests {
    use super::super::fixture::{TestNode, glb};
    use super::*;

    #[test]
    fn nodes_keep_names_parents_places_and_the_interior_flag() {
        let g = glb(&[
            TestNode {
                name: "interior_room",
                parent: None,
                at: [0.0, 2.0, 0.0],
                tris: vec![],
            },
            TestNode {
                name: "door_a",
                parent: Some(0),
                at: [1.0, 0.0, -3.0],
                tris: vec![[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]]],
            },
            TestNode {
                name: "hull",
                parent: None,
                at: [0.0; 3],
                tris: vec![],
            },
        ]);
        let s = from_glb(&g).unwrap();
        assert_eq!(s.nodes.len(), 3);
        let door = s.nodes.iter().position(|n| n.name == "door_a").unwrap() as u32;
        assert_eq!(s.path(door), "interior_room/door_a");
        // glTF (1, 2, -3) -> Z-up (1, 3, 2).
        assert_eq!(s.nodes[door as usize].pos, [1.0, 3.0, 2.0]);
        assert!(s.nodes[door as usize].interior);
        assert!(!s.nodes.iter().find(|n| n.name == "hull").unwrap().interior);
        assert_eq!(s.triangles.len(), 1);
        assert_eq!(s.tri_node, [door]);
        assert_eq!(s.triangles[0][1], [2.0, 3.0, 2.0]);
        assert!(from_glb(b"nope").is_err());
    }

    #[test]
    fn the_export_reads_interiors_and_items_but_no_materials_or_lights() {
        let o = export_options(9);
        assert!(o.include_interior && o.include_attachments && !o.include_lights);
        assert_eq!(o.material_mode, starbreaker_3d::MaterialMode::None);
        assert_eq!(o.lod_level, model::MAX_LOD);
    }
}
