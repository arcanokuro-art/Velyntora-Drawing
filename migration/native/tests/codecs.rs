use image::ImageFormat;
use velyntora_engine::{codecs, document::Document};
fn fixture() -> Document {
    let mut d = Document::new(8, 8).unwrap();
    d.state.layers[0].pixels.fill(0);
    for y in 0..8 {
        for x in 0..8 {
            d.state.layers[0]
                .pixels
                .set(x, y, if x < 4 { 0x80ff0000 } else { 0xff0080ff });
        }
    }
    d
}
#[test]
fn lossless_formats_roundtrip_full_resolution_and_transparency() {
    let d = fixture();
    for (kind, format) in [
        (0, ImageFormat::Png),
        (2, ImageFormat::WebP),
        (3, ImageFormat::Bmp),
        (4, ImageFormat::Tga),
        (7, ImageFormat::Tiff),
    ] {
        let encoded = codecs::export(&d, kind).unwrap();
        let decoded = codecs::decode_image(&encoded, None).unwrap();
        assert_eq!(decoded.dimensions(), (8, 8));
        for y in 0..8 {
            for x in 0..8 {
                let p = d.pixel(x, y);
                assert_eq!(
                    decoded.get_pixel(x as u32, y as u32).0,
                    [(p >> 16) as u8, (p >> 8) as u8, p as u8, (p >> 24) as u8],
                    "format {format:?}, pixel {x},{y}"
                );
            }
        }
        let reopened = codecs::open_image(&encoded, Some(format)).unwrap();
        assert!(reopened.object_info().is_object());
        assert_eq!(reopened.object_source(0).unwrap(), encoded);
        assert_eq!(reopened.pixel(0, 0), d.pixel(0, 0));
    }
}
#[test]
fn jpeg_flattens_transparency_on_white() {
    let mut d = Document::new(16, 16).unwrap();
    d.state.layers[0].pixels.fill(0x80ff0000);
    let encoded = codecs::export(&d, 1).unwrap();
    let decoded = codecs::decode_image(&encoded, None).unwrap();
    let p = decoded.get_pixel(8, 8).0;
    assert_eq!(p[3], 255);
    assert!(p[0] > 250);
    assert!((p[1] as i32 - 127).abs() <= 3);
    assert!((p[2] as i32 - 127).abs() <= 3);
}
#[test]
fn ico_is_bounded_to_256_pixels_without_changing_aspect() {
    let d = Document::new(512, 256).unwrap();
    let encoded = codecs::export(&d, 5).unwrap();
    let icon = codecs::decode_image(&encoded, None).unwrap();
    assert_eq!(icon.dimensions(), (256, 128));
}
#[test]
fn pdf_has_valid_object_offsets_and_uncompressed_page_size() {
    let d = fixture();
    let pdf = codecs::export(&d, 6).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/MediaBox [0 0 8 8]"));
    let table = text.rfind("xref\n0 7\n").unwrap();
    let tail = &text[table..];
    let lines: Vec<_> = tail.lines().collect();
    for (i, line) in lines.iter().skip(3).take(6).enumerate() {
        let at = line[..10].parse::<usize>().unwrap();
        assert!(pdf[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
    }
    assert!(text.contains("/SMask 6 0 R"));
}
#[test]
fn malformed_or_oversized_rasters_are_rejected_before_full_decode() {
    assert!(codecs::decode_image(b"garbage", None).is_err());
    let mut data = codecs::export(&fixture(), 0).unwrap();
    data[16..20].copy_from_slice(&9000u32.to_be_bytes());
    assert!(codecs::decode_image(&data, None).is_err());
}
#[test]
fn print_pdf_fits_the_paper_and_preserves_original_canvas_export() {
    let d = Document::new(200, 100).unwrap();
    let pdf = codecs::export(&d, 11).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.contains("/MediaBox [0 0 595.28 841.89]"));
    let pdf = codecs::export(&d, 6).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("/MediaBox [0 0 200 100]"));
}
