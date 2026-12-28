//! Synthetic GLBs for the deck map tests (unit tests here, `dev deckmap --glb` in the CLI's).
//! Test builds only (`synthetic-dcb`).

/// A GLB of `meshes` (each a node with a name, an optional parent node and a translation,
/// and its triangles in glTF Y-up), for the deck map tests.
pub struct TestNode<'a> {
    pub name: &'a str,
    pub parent: Option<usize>,
    pub at: [f32; 3],
    pub tris: Vec<[[f32; 3]; 3]>,
}

pub fn glb(nodes: &[TestNode]) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut meshes = Vec::new();
    let mut views = Vec::new();
    let mut accessors = Vec::new();
    let mut json_nodes = Vec::new();
    for n in nodes {
        let mut node = serde_json::json!({ "name": n.name, "translation": n.at });
        if !n.tris.is_empty() {
            let off = bin.len();
            for t in &n.tris {
                for v in t {
                    for c in v {
                        bin.extend_from_slice(&c.to_le_bytes());
                    }
                }
            }
            views.push(
                serde_json::json!({"buffer": 0, "byteOffset": off, "byteLength": bin.len() - off}),
            );
            let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for v in n.tris.iter().flatten() {
                for k in 0..3 {
                    lo[k] = lo[k].min(v[k]);
                    hi[k] = hi[k].max(v[k]);
                }
            }
            accessors.push(serde_json::json!({
                "bufferView": views.len() - 1, "componentType": 5126,
                "count": n.tris.len() * 3, "type": "VEC3", "min": lo, "max": hi
            }));
            meshes.push(serde_json::json!({"primitives": [{"attributes": {"POSITION": accessors.len() - 1}}]}));
            node["mesh"] = (meshes.len() - 1).into();
        }
        json_nodes.push(node);
    }
    for (i, n) in nodes.iter().enumerate() {
        if let Some(p) = n.parent {
            let kids = json_nodes[p]
                .as_object_mut()
                .unwrap()
                .entry("children")
                .or_insert_with(|| serde_json::json!([]));
            kids.as_array_mut().unwrap().push(i.into());
        }
    }
    let roots: Vec<usize> = (0..nodes.len())
        .filter(|i| nodes[*i].parent.is_none())
        .collect();
    let json = serde_json::json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": roots}],
        "nodes": json_nodes,
        "meshes": meshes,
        "buffers": [{"byteLength": bin.len()}],
        "bufferViews": views,
        "accessors": accessors,
    });
    let mut j = serde_json::to_vec(&json).unwrap();
    while !j.len().is_multiple_of(4) {
        j.push(b' ');
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let total = 12 + 8 + j.len() + 8 + bin.len();
    let mut g = Vec::new();
    g.extend_from_slice(b"glTF");
    g.extend_from_slice(&2u32.to_le_bytes());
    g.extend_from_slice(&(total as u32).to_le_bytes());
    g.extend_from_slice(&(j.len() as u32).to_le_bytes());
    g.extend_from_slice(b"JSON");
    g.extend_from_slice(&j);
    g.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    g.extend_from_slice(b"BIN\0");
    g.extend_from_slice(&bin);
    g
}

/// A small two-deck ship (Y-up GLB, as StarBreaker writes): a 20 x 8 m lower deck, a 20 x 8 m
/// upper deck 3.5 m up, both in one interior container, with a door, a bed and a power plant
/// port.
pub fn two_deck_ship() -> Vec<u8> {
    // Z-up floor at height h -> glTF Y-up (x, h, -y), facing +Y.
    let floor = |h: f32| -> Vec<[[f32; 3]; 3]> {
        let p = |x: f32, y: f32| [x, h, -y];
        vec![
            [p(0.0, 0.0), p(20.0, 0.0), p(20.0, 8.0)],
            [p(0.0, 0.0), p(20.0, 8.0), p(0.0, 8.0)],
        ]
    };
    glb(&[
        TestNode {
            name: "interior_test_ship",
            parent: None,
            at: [0.0; 3],
            tris: vec![],
        },
        TestNode {
            name: "floor_lower",
            parent: Some(0),
            at: [0.0; 3],
            tris: floor(0.0),
        },
        TestNode {
            name: "floor_upper",
            parent: Some(0),
            at: [0.0; 3],
            tris: floor(3.5),
        },
        TestNode {
            name: "Door_Airlock",
            parent: Some(0),
            at: [2.0, 1.0, -2.0],
            tris: vec![],
        },
        TestNode {
            name: "Bed_Captain",
            parent: Some(0),
            at: [5.0, 4.0, -5.0],
            tris: vec![],
        },
        TestNode {
            name: "hardpoint_power_plant",
            parent: None,
            at: [10.0, 0.5, -4.0],
            tris: vec![],
        },
    ])
}
