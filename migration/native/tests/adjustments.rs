use serde_json::json;
use velyntora_engine::document::Document;
#[test]
fn adjustments_match_the_original_cpp_for_every_input_intensity() {
    let cases = [
        ("grayscale", json!({})),
        ("invert", json!({})),
        ("sepia", json!({})),
        ("brightness", json!({"brightness":31,"contrast":-17})),
        ("hsl", json!({"hue":-123,"saturation":154,"lightness":-21})),
        ("posterize", json!({"bands":7})),
        (
            "levels",
            json!({"black":12,"white":240,"gamma":132,"outputBlack":5,"outputWhite":247}),
        ),
        ("auto_levels", json!({"clip":17})),
    ];
    let reference = include_bytes!("adjust-reference.bin");
    for (case, (kind, args)) in cases.iter().enumerate() {
        let mut d = Document::new(256, 1).unwrap();
        for i in 0..256 {
            d.state.layers[0].pixels.set(
                i,
                0,
                ((100 + i as u32 % 156) << 24)
                    | ((i as u32) << 16)
                    | ((((i * 7) % 256) as u32) << 8)
                    | (255 - i as u32),
            );
        }
        let original = d.state.layers[0].pixels.clone();
        d.adjust(kind, args).unwrap();
        for x in 0..256 {
            let at = case * 1024 + x * 4;
            let expected = u32::from_le_bytes(reference[at..at + 4].try_into().unwrap());
            assert_eq!(d.pixel(x, 0), expected, "{kind}: x={x}");
        }
        d.undo();
        for x in 0..256 {
            assert_eq!(d.pixel(x, 0), original.get(x, 0));
        }
    }
}
#[test]
fn adjustments_clip_to_selection_and_reject_invalid_parameters() {
    let mut d = Document::new(4, 1).unwrap();
    d.select_region("rectangle", &[[1., 0.], [3., 1.]], "replace", 0)
        .unwrap();
    d.adjust("invert", &json!({})).unwrap();
    assert_eq!(d.pixel(0, 0), 0xffffffff);
    assert_eq!(d.pixel(1, 0), 0xff000000);
    assert!(d
        .adjust("levels", &json!({"black":200,"white":100}))
        .is_err());
    assert!(d.adjust("hsl", &json!({"saturation":300})).is_err());
}
#[test]
fn all_seven_effects_match_cpp_including_translucent_pixels() {
    let reference = include_bytes!("effect-reference.bin");
    for kind in 0..7 {
        let mut d = Document::new(16, 16).unwrap();
        for i in 0..256 {
            d.state.layers[0].pixels.set(
                i % 16,
                i / 16,
                ((100 + i as u32 % 156) << 24)
                    | ((i as u32) << 16)
                    | ((((i * 7) % 256) as u32) << 8)
                    | (255 - i as u32),
            );
        }
        d.effect(kind, 17).unwrap();
        for i in 0..256 {
            let at = kind as usize * 1024 + i * 4;
            let expected = u32::from_le_bytes(reference[at..at + 4].try_into().unwrap());
            assert_eq!(
                d.pixel(i % 16, i / 16),
                expected,
                "effect {kind}, pixel {i}"
            );
        }
    }
}
