use serde_json::json;
use std::io::{Cursor, Read, Write};
use velyntora_engine::{codecs, document::Document, openraster};
use zip::{write::FileOptions, CompressionMethod, ZipArchive, ZipWriter};
fn archive(xml: &str, entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut z = ZipWriter::new(Cursor::new(Vec::new()));
    for (n, b) in [
        ("mimetype", b"image/openraster".to_vec()),
        ("stack.xml", xml.as_bytes().to_vec()),
    ]
    .iter()
    .chain(entries.iter())
    {
        z.start_file(
            *n,
            FileOptions::default().compression_method(CompressionMethod::Deflated),
        )
        .unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}
#[test]
fn roundtrip_preserves_all_blends_names_order_visibility_opacity_and_active_layer() {
    let mut d = Document::new(3, 2).unwrap();
    for mode in 0..16 {
        if mode > 0 {
            d.layer_command("add", d.state.active, &json!(null))
                .unwrap();
        }
        let l = &mut d.state.layers[mode];
        l.name = format!("Capa {mode} ñ & <\"\n\t");
        l.mode = mode as u32;
        l.visible = mode % 3 != 0;
        l.opacity = (mode + 1) as f32 / 16.;
        l.pixels.fill(0);
        l.pixels.set(mode % 3, mode % 2, 0x800080ff);
    }
    d.state.active = 7;
    let encoded = openraster::encode(&d).unwrap();
    let r = openraster::decode(&encoded).unwrap();
    assert_eq!(r.state.active, 7);
    assert_eq!(r.state.layers.len(), 16);
    for (a, b) in d.state.layers.iter().zip(&r.state.layers) {
        assert_eq!(a.name, b.name);
        assert_eq!(a.mode, b.mode);
        assert_eq!(a.visible, b.visible);
        assert_eq!(a.opacity, b.opacity);
        for y in 0..2 {
            for x in 0..3 {
                assert_eq!(a.pixels.get(x, y), b.pixels.get(x, y));
            }
        }
    }
    assert_eq!(
        codecs::export(&d, 0).unwrap(),
        codecs::export(&r, 0).unwrap()
    );
    let mut z = ZipArchive::new(Cursor::new(&encoded)).unwrap();
    let first = z.by_index(0).unwrap();
    assert_eq!(first.name(), "mimetype");
    assert_eq!(first.compression(), CompressionMethod::Stored);
    drop(first);
    for path in ["mergedimage.png", "Thumbnails/thumbnail.png"] {
        let mut bytes = Vec::new();
        z.by_name(path).unwrap().read_to_end(&mut bytes).unwrap();
        let image = codecs::decode_image(&bytes, None).unwrap();
        assert_eq!(image.dimensions(), (3, 2));
    }
}
#[test]
fn imports_offsets_and_top_first_order_without_creating_background() {
    let mut d = Document::new(2, 2).unwrap();
    d.state.layers[0].pixels.fill(0xff0080ff);
    let png = codecs::export(&d, 0).unwrap();
    let xml="\u{feff}<image w='3' h='2'><stack><layer name='Arriba' src='a.png' x='-1' y='1' selected='true'/><layer name='Abajo' src='a.png' x='2' y='0' visibility='hidden' opacity='.25'/></stack></image>";
    let d = openraster::decode(&archive(xml, &[("a.png", png)])).unwrap();
    assert_eq!(d.state.active, 1);
    assert_eq!(d.state.layers[0].name, "Abajo");
    assert_eq!(d.state.layers[1].name, "Arriba");
    assert_eq!(d.pixel(0, 1), 0xff0080ff);
    assert_eq!(d.pixel(1, 1), 0);
    assert_eq!(d.pixel(2, 0), 0);
    assert_eq!(d.state.layers[0].pixels.get(2, 0), 0xff0080ff);
}
#[test]
fn rejects_groups_bad_modes_invalid_metadata_duplicate_paths_and_dtd() {
    let png = codecs::export(&Document::new(1, 1).unwrap(), 0).unwrap();
    for layer in [
        "<stack><layer src='a.png'/></stack>",
        "<layer src='a.png' composite-op='svg:unknown'/>",
        "<layer src='a.png' opacity='NaN'/>",
        "<layer src='a.png' opacity='1.1'/>",
        "<layer src='a.png' x='2147483648'/>",
        "<layer src='missing.png'/>",
        "<layer src='a.png' selected='yes'/>",
        "<layer src='a.png' selected='true'/><layer src='a.png' selected='true'/>",
    ] {
        let xml = format!("<image w='1' h='1'><stack>{layer}</stack></image>");
        assert!(
            openraster::decode(&archive(&xml, &[("a.png", png.clone())])).is_err(),
            "{layer}"
        );
    }
    let xml = "<image w='1' h='1'><stack><layer src='a.png'/></stack></image>";
    assert!(openraster::decode(&archive(
        xml,
        &[("a.png", png.clone()), ("a.png", png.clone())]
    ))
    .is_err());
    assert!(openraster::decode(&archive(xml, &[("../a.png", png.clone())])).is_err());
    let xml="<!DOCTYPE image [<!ENTITY x 'x'>]><image w='1' h='1'><stack><layer src='a.png'/></stack></image>";
    assert!(openraster::decode(&archive(xml, &[("a.png", png)])).is_err());
    assert!(openraster::decode(b"PK\x03\x04corrupt").is_err());
}
#[test]
fn rejects_excessive_decoded_layers_before_reading_their_pixels() {
    let xml =
        "<image w='6000' h='6000'><stack><layer src='a.png'/><layer src='b.png'/></stack></image>";
    let err = openraster::decode(&archive(xml, &[])).err().unwrap();
    assert!(err.contains("memoria"));
    let mut d = Document::new(6000, 6000).unwrap();
    d.layer_command("add", 0, &json!(null)).unwrap();
    assert!(openraster::encode(&d).is_err());
}
#[test]
fn ffi_load_detects_ora_without_replacing_an_existing_document() {
    let d = Document::new(2, 3).unwrap();
    let bytes = openraster::encode(&d).unwrap();
    let h = unsafe { velyntora_engine::vly_load(bytes.as_ptr(), bytes.len()) };
    assert_ne!(h, 0);
    let cmd = std::ffi::CString::new(format!("{{\"op\":\"close\",\"handle\":{h}}}")).unwrap();
    unsafe {
        let p = velyntora_engine::vly_call(cmd.as_ptr());
        velyntora_engine::vly_free(p);
    }
}
