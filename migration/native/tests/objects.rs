use serde_json::json;
use velyntora_engine::{
    document::Document,
    objects::{ObjectRequest, TextElement},
    project,
};
fn request(new_layer: bool) -> ObjectRequest {
    ObjectRequest {
        transform: [0., 0., 2., 2., 3., 3., 2., 2., 0.],
        source_width: 2,
        source_height: 2,
        new_layer,
        name: Some("Imagen".into()),
        text: None,
    }
}
fn rgba() -> Vec<u8> {
    vec![
        255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
    ]
}
#[test]
fn placement_flip_crop_and_rotation_use_original_source() {
    let mut d = Document::new(6, 6).unwrap();
    d.apply_object(request(true), b"encoded-source", &rgba())
        .unwrap();
    assert_eq!(d.pixel(2, 2), 0xffff0000);
    assert_eq!(d.pixel(3, 3), 0xffffff00);
    let mut r = request(false);
    r.transform[8] = 90.;
    d.apply_object(r, b"encoded-source", &rgba()).unwrap();
    assert_eq!(d.pixel(3, 2), 0xffff0000);
    assert_eq!(d.pixel(2, 2), 0xff0000ff);
    let mut r = request(false);
    r.transform[6] = -2.;
    d.apply_object(r, b"encoded-source", &rgba()).unwrap();
    assert_eq!(d.pixel(3, 2), 0xffff0000);
    assert_eq!(d.pixel(2, 2), 0xff00ff00);
    let mut r = request(false);
    r.transform = [1., 0., 2., 2., 3.5, 3., 1., 2., 0.];
    d.apply_object(r, b"encoded-source", &rgba()).unwrap();
    assert_eq!(d.pixel(3, 2), 0xff00ff00);
    assert_eq!(d.pixel(3, 3), 0xffffff00);
    d.apply_object(request(false), b"encoded-source", &rgba())
        .unwrap();
    assert_eq!(d.pixel(2, 2), 0xffff0000);
    assert_eq!(d.pixel(3, 3), 0xffffff00);
}
#[test]
fn resampling_is_premultiplied_and_has_no_transparent_colour_halo() {
    let mut r = request(true);
    r.source_height = 1;
    r.transform = [0., 0., 2., 1., 2., 0.5, 4., 1., 0.];
    let mut d = Document::new(4, 1).unwrap();
    d.state.layers[0].pixels.fill(0);
    d.apply_object(r, b"source", &[255, 0, 0, 255, 0, 0, 255, 0])
        .unwrap();
    let p = d.pixel(1, 0);
    assert!(p >> 24 > 0 && p >> 24 < 255);
    assert_eq!(p & 0xffffff, 0xff0000);
}
#[test]
fn text_is_retained_across_project_roundtrip_editing_duplicate_and_undo() {
    let text = TextElement {
        content: "México 日本語 مرحبا\nReynosa".into(),
        style: [32, 0xff804020u32 as i32, 1, 3, 200],
    };
    let mut r = request(true);
    r.text = Some(text.clone());
    let mut d = Document::new(6, 6).unwrap();
    d.apply_object(r, b"glyph-cache", &rgba()).unwrap();
    assert_eq!(d.project_version, 4);
    assert_eq!(d.state.layers.len(), 2);
    let mut copy = project::decode(&project::encode(&d)).unwrap();
    assert_eq!(copy.object_info()["text"], json!(text));
    assert_eq!(copy.object_source(1).unwrap(), b"glyph-cache");
    assert_eq!(copy.pixel(2, 2), 0xffff0000);
    copy.layer_command("duplicate", 1, &json!(null)).unwrap();
    assert_eq!(copy.object_info()["text"]["content"], text.content);
    copy.begin();
    copy.stroke(2., 2., 2., 2., 1., 0xff000000, 1., false, true)
        .unwrap();
    copy.end();
    assert!(copy.object_info().is_null());
    copy.undo();
    assert_eq!(copy.object_info()["text"], json!(text));
    copy.rasterize_object();
    assert!(copy.object_info().is_null());
    copy.undo();
    assert_eq!(copy.object_info()["text"], json!(text));
    d.undo();
    assert_eq!(d.state.layers.len(), 1);
    assert!(project::decode(&project::encode(&d)).is_ok());
    d.redo();
    assert_eq!(d.object_info()["text"], json!(text));
}
#[test]
fn v3_snapshots_remain_serializable_after_a_text_layer_upgrades_the_file() {
    let mut d = Document::new(6, 6).unwrap();
    d.apply_object(request(true), b"photo", &rgba()).unwrap();
    assert_eq!(d.project_version, 3);
    let mut r = request(true);
    r.text = Some(TextElement {
        content: "Hola".into(),
        style: [20, -1, 0, 0, 100],
    });
    d.apply_object(r, b"glyphs", &rgba()).unwrap();
    d.undo();
    let loaded = project::decode(&project::encode(&d)).unwrap();
    assert_eq!(loaded.object_source(1).unwrap(), b"photo");
    assert!(loaded.object_info()["text"].is_null());
    d.undo();
    assert!(project::decode(&project::encode(&d)).is_ok());
}
#[test]
fn invalid_packets_and_transforms_leave_document_unchanged() {
    let mut d = Document::new(6, 6).unwrap();
    let before = project::encode(&d);
    let mut r = request(true);
    r.transform[2] = 9.;
    assert!(d.apply_object(r, b"s", &rgba()).is_err());
    assert_eq!(project::encode(&d), before);
    assert!(d
        .apply_object_packet(b"VLYOBJ\x01\0\xff\xff\xff\x7f")
        .is_err());
    assert_eq!(project::encode(&d), before);
    let mut r = request(true);
    r.text = Some(TextElement {
        content: "bad\0text".into(),
        style: [20, -1, 0, 0, 100],
    });
    assert!(d.apply_object(r, b"s", &rgba()).is_err());
    assert_eq!(project::encode(&d), before);
    let metadata=serde_json::to_vec(&json!({"transform":[0,0,2,2,3,3,2,2,0],"source_width":2,"source_height":2,"new_layer":true})).unwrap();
    let mut packet = b"VLYOBJ\x01\0".to_vec();
    packet.extend_from_slice(&(metadata.len() as u32).to_le_bytes());
    packet.extend_from_slice(&metadata);
    packet.extend_from_slice(&1u32.to_le_bytes());
    packet.push(1);
    packet.extend_from_slice(&16u32.to_le_bytes());
    packet.extend_from_slice(&rgba());
    for n in [0, 7, 12, packet.len() - 1] {
        assert!(d.apply_object_packet(&packet[..n]).is_err());
        assert_eq!(project::encode(&d), before);
    }
    d.apply_object_packet(&packet).unwrap();
    assert_eq!(d.state.layers.len(), 2);
    d.undo();
    assert_eq!(d.state.layers.len(), 1);
}
