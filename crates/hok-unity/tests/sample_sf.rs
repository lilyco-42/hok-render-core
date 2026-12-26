//! Optional real-file probe. Set `HOK_TEST_SF=/path/to/file.sf` to exercise
//! the SerializedFile, Mesh and Texture2D parsers against captured data.

use hok_unity::{mesh_geometry, parse_mesh, parse_serialized_file, parse_texture2d};

#[test]
fn probe_real_sf() {
    let Ok(path) = std::env::var("HOK_TEST_SF") else {
        return;
    };
    let data = std::fs::read(&path).unwrap();
    let sf = parse_serialized_file(&data).unwrap();
    let mut meshes = 0;
    let mut textures = 0;
    for o in &sf.objects {
        let d = o.data(&data).unwrap();
        if o.class_id == 43 {
            let (m, consumed) = parse_mesh(d).unwrap();
            let geo = mesh_geometry(&m).unwrap();
            assert_eq!(consumed, d.len(), "mesh consumed mismatch for {}", m.name);
            assert!(!geo.positions.is_empty());
            meshes += 1;
        } else if o.class_id == 28 {
            let (t, consumed) = parse_texture2d(d).unwrap();
            assert_eq!(
                consumed,
                d.len(),
                "texture consumed mismatch for {}",
                t.name
            );
            textures += 1;
        }
    }
    println!("{}: meshes={meshes} textures={textures}", sf.unity_version);
}
