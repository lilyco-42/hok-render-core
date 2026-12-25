use hok_unity::{mesh_geometry, parse_mesh, parse_serialized_file, parse_texture2d};

#[test]
fn probe_real_sf() {
    let Ok(path) = std::env::var("HOK_TEST_SF") else {
        return;
    };
    let data = std::fs::read(&path).unwrap();
    let sf = parse_serialized_file(&data).unwrap();
    println!(
        "unity={} types={:?} objects={}",
        sf.unity_version,
        sf.types
            .iter()
            .map(|t| (t.class_id, t.type_dependencies.len()))
            .collect::<Vec<_>>(),
        sf.objects.len()
    );
    println!(
        "data_offset={} objects={:?}",
        sf.data_offset,
        sf.objects
            .iter()
            .map(|o| (o.path_id, o.byte_offset, o.byte_size, o.class_id))
            .collect::<Vec<_>>()
    );
    let mut meshes = 0;
    let mut textures = 0;
    for o in &sf.objects {
        let d = o.data(&data).unwrap();
        if o.class_id == 43 {
            match parse_mesh(d) {
                Ok((m, n)) => {
                    meshes += 1;
                    let geo = mesh_geometry(&m).unwrap();
                    println!(
                        "MESH {} consumed={}/{} v={} n={} uv={} tri={} name={}",
                        m.name,
                        n,
                        d.len(),
                        geo.positions.len(),
                        geo.normals.len(),
                        geo.uvs.len(),
                        geo.indices.len() / 3,
                        m.stream_data.path
                    );
                    if m.name == "Plane001" {
                        println!(
                            "  p0={:?} p10={:?} uv0={:?} uv10={:?} n0={:?} idx0={:?}",
                            geo.positions[0],
                            geo.positions[10],
                            geo.uvs[0],
                            geo.uvs[10],
                            geo.normals.get(0),
                            &geo.indices[..12.min(geo.indices.len())]
                        );
                    }
                    assert_eq!(n, d.len(), "mesh consumed mismatch for {}", m.name);
                }
                Err(e) => println!("MESH ERR {e}"),
            }
        } else if o.class_id == 28 {
            match parse_texture2d(d) {
                Ok((t, n)) => {
                    textures += 1;
                    println!(
                        "TEX {} consumed={}/{} {}x{} fmt={} path={} off={} size={}",
                        t.name,
                        n,
                        d.len(),
                        t.width,
                        t.height,
                        t.format,
                        t.stream.path,
                        t.stream.offset,
                        t.stream.size
                    );
                    assert_eq!(n, d.len(), "texture consumed mismatch for {}", t.name);
                }
                Err(e) => println!("TEX ERR {e}"),
            }
        }
    }
    println!("meshes={meshes} textures={textures}");
}
