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

#[test]
fn combined_curves_match_sequential_channels_and_undo_as_one_transaction() {
    let mut a = Document::new(256, 1).unwrap();
    for x in 0..256 {
        a.state.layers[0].pixels.set(
            x,
            0,
            0x80000000 | ((x as u32) << 16) | (((255 - x) as u32) << 8) | ((x * 3 % 256) as u32),
        );
    }
    let bytes = velyntora_engine::project::encode(&a);
    let mut b = velyntora_engine::project::decode(&bytes).unwrap();
    let tables: Vec<Vec<u32>> = (0..5)
        .map(|c| {
            (0..256)
                .map(|i| match c {
                    0 => 255 - i,
                    1 => (i + 20).min(255),
                    2 => i / 2,
                    3 => i,
                    _ => (i + 10).min(255),
                })
                .collect()
        })
        .collect();
    for (channel, values) in tables.iter().enumerate() {
        b.adjust("curve", &json!({"channel":channel,"values":values}))
            .unwrap();
    }
    a.adjust("curves", &json!({"tables":tables})).unwrap();
    for x in 0..256 {
        assert_eq!(a.pixel(x, 0), b.pixel(x, 0));
    }
    a.undo();
    assert_eq!(velyntora_engine::project::encode(&a), bytes);
    a.redo();
    for x in 0..256 {
        assert_eq!(a.pixel(x, 0), b.pixel(x, 0));
    }
}
#[test]
fn curves_validate_all_tables_before_mutation_and_keep_identity_near_black() {
    let mut d = Document::new(2, 1).unwrap();
    d.state.layers[0].pixels.fill(0xff000001);
    let identity: Vec<u32> = (0..256).collect();
    let mut tables = vec![identity; 5];
    let before = velyntora_engine::project::encode(&d);
    d.adjust("curves", &json!({"tables":tables})).unwrap();
    assert_eq!(velyntora_engine::project::encode(&d), before);
    assert_eq!(d.info()["undo_steps"], 0);
    tables[1][255] = 254;
    d.adjust("curves", &json!({"tables":tables})).unwrap();
    assert_eq!(d.pixel(0, 0), 0xff000001);
    let before = velyntora_engine::project::encode(&d);
    tables[4][200] = 300;
    assert!(d.adjust("curves", &json!({"tables":tables})).is_err());
    assert_eq!(velyntora_engine::project::encode(&d), before);
}
