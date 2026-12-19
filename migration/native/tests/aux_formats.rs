use image::RgbaImage;
use velyntora_engine::{codecs, document::Document};
fn decode(b: &[u8]) -> Result<RgbaImage, String> {
    codecs::decode_image(b, None)
}
fn rgba(i: &RgbaImage) -> Vec<[u8; 4]> {
    i.pixels().map(|p| p.0).collect()
}
fn pcx(bits: u8, planes: u8, data: &[u8]) -> Vec<u8> {
    let mut b = vec![0; 128];
    b[0] = 10;
    b[1] = 5;
    b[2] = 1;
    b[3] = bits;
    b[8] = 1;
    b[65] = planes;
    b[66] = 2;
    b[19] = 255;
    b.extend_from_slice(data);
    b
}
#[test]
fn pcx_rgb_indexed_planar_and_corrupt_rle() {
    assert_eq!(
        rgba(&decode(&pcx(8, 3, &[0xc1, 255, 0, 0, 0xc1, 255, 0, 0])).unwrap()),
        [[255, 0, 0, 255], [0, 255, 0, 255]]
    );
    assert_eq!(
        rgba(&decode(&pcx(1, 1, &[0x40, 0])).unwrap()),
        [[0, 0, 0, 255], [255, 0, 0, 255]]
    );
    assert_eq!(
        rgba(&decode(&pcx(1, 4, &[0x80, 0, 0, 0, 0, 0, 0, 0])).unwrap()),
        [[255, 0, 0, 255], [0, 0, 0, 255]]
    );
    let mut indexed = pcx(8, 1, &[1, 0]);
    indexed.push(12);
    let mut palette = vec![0; 768];
    palette[3] = 255;
    indexed.extend(palette);
    assert_eq!(
        rgba(&decode(&indexed).unwrap()),
        [[255, 0, 0, 255], [0, 0, 0, 255]]
    );
    for b in [
        pcx(8, 1, &[1, 0]),
        pcx(8, 3, &[0xc0, 0]),
        pcx(8, 3, &[0xc7, 0]),
        pcx(1, 1, &[0]),
    ] {
        assert!(decode(&b).is_err());
    }
}
#[test]
fn xbm_x10_x11_and_xpm_named_colors_transparency_escapes() {
    for (kind, data) in [("char", "0x01,0x01"), ("short", "0x0101")] {
        let b = format!(
            "#define a_width 9\n#define a_height 1\nstatic unsigned {kind} a_bits[]={{ {data} }};"
        );
        let i = decode(b.as_bytes()).unwrap();
        assert_eq!(i.dimensions(), (9, 1));
        assert_eq!(i.get_pixel(0, 0).0, [0, 0, 0, 255]);
        assert_eq!(i.get_pixel(8, 0).0, [0, 0, 0, 255]);
        assert_eq!(i.get_pixel(1, 0).0, [255; 4]);
    }
    let b=b"/* XPM */\nstatic char *x[]={\"3 1 3 1\",\"a c #f00\",\"b c ghost white\",\"  c None\",\"ab \"};";
    assert_eq!(
        rgba(&decode(b).unwrap()),
        [[255, 0, 0, 255], [248, 248, 255, 255], [0; 4]]
    );
    for b in [
        b"/* XPM */ static char*x[]={\"1 1 1 1\",\"a c #12345\",\"a\"};".as_slice(),
        b"#define a_width 9\n#define a_height 1\nstatic char a_bits[]={0};",
        b"/* XPM */ static char*x[]={\"1 1 1 1\",\"a c red\",\"z\"};",
    ] {
        assert!(decode(b).is_err());
    }
}
#[test]
fn pnm_all_six_variants_16_bit_and_ppm_export_on_white() {
    for (b, want) in [
        (b"P1 2 1 0 1".as_slice(), vec![[255; 4], [0, 0, 0, 255]]),
        (b"P2 2 1 15 0 15", vec![[0, 0, 0, 255], [255; 4]]),
        (
            b"P3 2 1 15 15 0 0 0 15 0",
            vec![[255, 0, 0, 255], [0, 255, 0, 255]],
        ),
        (b"P4\n2 1\n\x80", vec![[0, 0, 0, 255], [255; 4]]),
        (b"P5\n2 1\n255\n\x00\xff", vec![[0, 0, 0, 255], [255; 4]]),
        (
            b"P6\n2 1\n255\n\xff\x00\x00\x00\xff\x00",
            vec![[255, 0, 0, 255], [0, 255, 0, 255]],
        ),
    ] {
        assert_eq!(rgba(&decode(b).unwrap()), want);
    }
    assert_eq!(
        rgba(&decode(b"P6\n1 1\n65535\n\xff\xff\x80\x00\x00\x00").unwrap()),
        [[255, 128, 0, 255]]
    );
    let mut d = Document::new(1, 1).unwrap();
    d.state.layers[0].pixels.fill(0x80ff0000);
    let b = codecs::export(&d, 10).unwrap();
    assert!(b.starts_with(b"P6"));
    assert_eq!(rgba(&decode(&b).unwrap()), [[255, 127, 127, 255]]);
}
#[test]
fn gif_is_single_frame_with_binary_alpha_and_preserves_small_palettes() {
    let mut d = Document::new(4, 1).unwrap();
    for (i, p) in [0x00abcdef, 0x7fff0000, 0x80ff0000, 0xff00ff00]
        .iter()
        .enumerate()
    {
        d.state.layers[0].pixels.set(i, 0, *p);
    }
    let b = codecs::export(&d, 9).unwrap();
    let i = decode(&b).unwrap();
    assert_eq!(i.dimensions(), (4, 1));
    assert_eq!(i.get_pixel(0, 0).0[3], 0);
    assert_eq!(i.get_pixel(1, 0).0[3], 0);
    assert_eq!(i.get_pixel(2, 0).0, [255, 0, 0, 255]);
    assert_eq!(i.get_pixel(3, 0).0, [0, 255, 0, 255]);
}
fn chunk(tag: &[u8; 4], b: &[u8]) -> Vec<u8> {
    let mut v = tag.to_vec();
    v.extend_from_slice(&(b.len() as u32).to_le_bytes());
    v.extend_from_slice(b);
    if b.len() % 2 != 0 {
        v.push(0);
    }
    v
}
fn atom(tag: &[u8; 4], b: &[u8]) -> Vec<u8> {
    let mut v = ((b.len() + 8) as u32).to_be_bytes().to_vec();
    v.extend_from_slice(tag);
    v.extend_from_slice(b);
    v
}
fn icns_block(tag: &[u8; 4], b: &[u8]) -> Vec<u8> {
    let mut v = tag.to_vec();
    v.extend_from_slice(&((b.len() + 8) as u32).to_be_bytes());
    v.extend_from_slice(b);
    v
}
#[test]
fn cur_ani_sequence_icns_and_quicktime_extract_the_expected_static_frame() {
    let mut a = Document::new(2, 1).unwrap();
    a.state.layers[0].pixels.fill(0xff0080ff);
    let png = codecs::export(&a, 0).unwrap();
    let ico = codecs::export(&a, 5).unwrap();
    let mut cur = ico.clone();
    cur[2] = 2;
    assert_eq!(rgba(&decode(&cur).unwrap()), rgba(&decode(&png).unwrap()));
    let mut b = Document::new(1, 1).unwrap();
    b.state.layers[0].pixels.fill(0xffff0000);
    let red = codecs::export(&b, 5).unwrap();
    let mut list = b"fram".to_vec();
    list.extend(chunk(b"icon", &red));
    list.extend(chunk(b"icon", &cur));
    let mut ani_body = b"ACON".to_vec();
    ani_body.extend(chunk(b"seq ", &1u32.to_le_bytes()));
    ani_body.extend(chunk(b"LIST", &list));
    let mut ani = b"RIFF".to_vec();
    ani.extend_from_slice(&(ani_body.len() as u32).to_le_bytes());
    ani.extend(ani_body);
    assert_eq!(rgba(&decode(&ani).unwrap()), rgba(&decode(&png).unwrap()));
    let block = icns_block(b"icp4", &png);
    let mut icns = b"icns".to_vec();
    icns.extend_from_slice(&((block.len() + 8) as u32).to_be_bytes());
    icns.extend(block);
    assert_eq!(rgba(&decode(&icns).unwrap()), rgba(&decode(&png).unwrap()));
    assert_eq!(
        rgba(&decode(&atom(b"idat", &png)).unwrap()),
        rgba(&decode(&png).unwrap())
    );
    let mut recursive = png;
    for _ in 0..10 {
        recursive = atom(b"idat", &recursive);
    }
    assert!(decode(&recursive).is_err());
    assert!(decode(b"icns\0\0\0\xff").is_err());
    assert!(decode(b"RIFF\xff\xff\xff\xffACON").is_err());
}
#[test]
fn classic_icns_rgb_and_rle_preserve_separate_alpha_masks() {
    for compressed in [false, true] {
        let n = 16 * 16;
        let rgb = if compressed {
            let mut v = Vec::new();
            for color in [20, 80, 200] {
                for _ in 0..2 {
                    v.extend_from_slice(&[253, color]);
                }
            }
            v
        } else {
            [0, 20, 80, 200].repeat(n)
        };
        let alpha = vec![128; n];
        let mut body = icns_block(b"is32", &rgb);
        body.extend(icns_block(b"s8mk", &alpha));
        let mut icns = b"icns".to_vec();
        icns.extend_from_slice(&((body.len() + 8) as u32).to_be_bytes());
        icns.extend(body);
        let i = decode(&icns).unwrap();
        assert_eq!(i.dimensions(), (16, 16));
        assert!(i.pixels().all(|p| p.0 == [20, 80, 200, 128]));
    }
}
#[test]
fn static_svg_renders_premultiplied_alpha_and_rejects_unsupported_content() {
    let b=br##"<svg xmlns="http://www.w3.org/2000/svg" width="2" height="1"><path d="M0 0h1v1H0z" fill="#ff0000" opacity=".5"/><path d="M1 0h1v1H1z" fill="#0080ff"/></svg>"##;
    assert_eq!(
        rgba(&decode(b).unwrap()),
        [[255, 0, 0, 128], [0, 128, 255, 255]]
    );
    for b in [
        b"<!DOCTYPE svg [<!ENTITY x 'x'>]><svg/>".as_slice(),
        b"<svg><image href='/tmp/example.png'/></svg>",
        b"<svg><script>bad</script></svg>",
        b"<svg width='6001' height='1'/>",
        b"<svg width='3000' height='3000'/>",
        b"<svg><filter/></svg>",
    ] {
        assert!(decode(b).is_err());
    }
}

#[test]
fn pnm_crlf_binary_boundaries_comments_and_strict_samples() {
    let b = b"P6\r\n2 1\r\n255\r\n\x0a\x20\x23\xff\x00\x00";
    assert_eq!(
        rgba(&decode(b).unwrap()),
        [[10, 32, 35, 255], [255, 0, 0, 255]]
    );
    assert_eq!(
        rgba(&decode(b"P3\n# sizes\n2 1\n15\n15 0 0 # red\n0 15 0 #green").unwrap()),
        [[255, 0, 0, 255], [0, 255, 0, 255]]
    );
    for b in [
        b"P1 1 1 2".as_slice(),
        b"P2 1 1 15 16",
        b"P4 9 1\nX",
        b"P5 1 1 255\n",
        b"P3 1 1 255 0 0 0 0",
        b"P6 1 1 255\nxxxx",
    ] {
        assert!(decode(b).is_err(), "{b:?}");
    }
}
