use velyntora_engine::{document::Document, pixels::composite, project};
fn put(v: &mut Vec<u8>, n: u32) {
    v.extend(n.to_le_bytes());
}
fn legacy(version: u8) -> Vec<u8> {
    let mut b = b"VLYCORE".to_vec();
    b.push(version);
    for n in [2, 1, 1, 0, 5] {
        put(&mut b, n);
    }
    b.extend(b"Fondo");
    put(&mut b, 1);
    put(&mut b, 1f32.to_bits());
    if version >= 2 {
        put(&mut b, 0);
    }
    put(&mut b, 0xff123456);
    put(&mut b, 0x80808080);
    if version >= 3 {
        put(&mut b, 1);
        for v in [0f32, 0., 2., 1., 1., 1., 2., 1., 0.] {
            put(&mut b, v.to_bits());
        }
        put(&mut b, 3);
        b.extend([1, 2, 3]);
    }
    if version >= 4 {
        put(&mut b, 1);
        put(&mut b, 4);
        b.extend(b"Hola");
        for v in [12, 0xff000000, 0, 0, 100] {
            put(&mut b, v);
        }
    }
    b
}
#[test]
fn reads_java_cpp_v1_through_v4() {
    for v in 1..=4 {
        let b = legacy(v);
        let d = project::decode(&b).unwrap();
        assert_eq!(d.pixel(0, 0), 0xff123456);
        assert_eq!(d.state.layers[0].name, "Fondo");
        if v >= 2 {
            assert_eq!(
                project::encode(&d),
                b,
                "legacy metadata must survive byte for byte"
            );
        }
    }
}
#[test]
fn rejects_truncation_and_untrusted_dimensions() {
    let b = legacy(4);
    for len in 0..b.len() {
        assert!(project::decode(&b[..len]).is_err());
    }
    let mut b = legacy(2);
    b[8..12].copy_from_slice(&6001u32.to_le_bytes());
    assert!(project::decode(&b).is_err());
}
#[test]
fn alpha_matches_source_over_reference() {
    assert_eq!(composite(0x80ff0000, 0xff0000ff, 1., 0), 0xff80007f);
    assert_eq!(composite(0x00000000, 0xff123456, 1., 0), 0xff123456);
}
#[test]
fn tiles_undo_redo_and_cancel_preserve_document() {
    let mut d = Document::new(160, 160).unwrap();
    d.begin();
    d.stroke(10., 10., 130., 130., 8., 0xff000000, 1., false, false)
        .unwrap();
    d.end();
    assert_ne!(d.pixel(90, 90), 0xffffffff);
    d.undo();
    assert_eq!(d.pixel(90, 90), 0xffffffff);
    d.redo();
    assert_ne!(d.pixel(90, 90), 0xffffffff);
    d.begin();
    d.stroke(0., 0., 159., 0., 20., 0xffff0000, 1., false, false)
        .unwrap();
    d.cancel();
    assert_eq!(d.pixel(50, 0), 0xffffffff);
}
#[test]
fn fill_does_not_escape_a_barrier() {
    let mut d = Document::new(12, 8).unwrap();
    d.begin();
    d.stroke(6., 0., 6., 8., 2., 0xff000000, 1., false, true)
        .unwrap();
    d.end();
    d.begin();
    d.bucket(0, 0, 0xffff0000, 0).unwrap();
    d.end();
    assert_eq!(d.pixel(0, 0), 0xffff0000);
    assert_eq!(d.pixel(11, 0), 0xffffffff);
    d.undo();
    assert_eq!(d.pixel(0, 0), 0xffffffff);
}
#[test]
fn raster_edit_drops_only_edited_layer_metadata() {
    let mut d = project::decode(&legacy(4)).unwrap();
    d.begin();
    d.stroke(0., 0., 1., 0., 1., 0xff000000, 1., false, true)
        .unwrap();
    d.end();
    assert!(d.state.layers[0].extras.is_empty());
    let saved = project::encode(&d);
    assert!(project::decode(&saved).is_ok());
    d.undo();
    assert_eq!(project::encode(&d), legacy(4));
}
#[test]
fn sparse_max_size_canvas_is_cheap_and_valid() {
    let d = Document::new(6000, 6000).unwrap();
    assert_eq!(d.pixel(5999, 5999), 0xffffffff);
}

#[test]
fn all_blend_modes_match_original_cpp() {
    for line in include_str!("legacy-blend-reference.txt").lines() {
        let cols: Vec<_> = line.split_whitespace().collect();
        let mode = cols[0].parse().unwrap();
        let src = cols[1].parse().unwrap();
        let dst = cols[2].parse().unwrap();
        let opacity = cols[3].parse().unwrap();
        let expected: u32 = cols[4].parse().unwrap();
        assert_eq!(composite(src, dst, opacity, mode), expected, "{line}");
    }
}

#[test]
fn flutter_output_premultiplies_without_changing_project_pixels() {
    let d = project::decode(&legacy(2)).unwrap();
    let mut rgba = vec![0; 8];
    d.rgba(&mut rgba);
    assert_eq!(&rgba[4..], [64, 64, 64, 128]);
    assert_eq!(project::encode(&d), legacy(2));
    assert_eq!(
        velyntora_engine::pixels::premultiplied_rgba(0x80ff0000),
        [128, 0, 0, 128]
    );
}
