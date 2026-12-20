use serde_json::{json, Value};
use velyntora_engine::{document::Document, project, selection::Selection};
fn fixture() -> Document {
    let mut d = Document::new(13, 9).unwrap();
    for i in 0..117 {
        let a = if i % 11 == 0 { 0 } else { 64 + i * 13 % 192 };
        let p = (a << 24) | ((i * 17 % 256) << 16) | ((i * 29 % 256) << 8) | (i * 7 % 256);
        d.state.layers[0].pixels.set(i % 13, i / 13, p as u32);
    }
    d
}
#[test]
fn all_32_effects_match_cpp_with_alpha_and_masks_and_undo() {
    let cases: Vec<Value> = serde_json::from_str(include_str!("advanced-reference.json")).unwrap();
    assert_eq!(cases.len(), 128);
    for case in cases {
        let mut d = fixture();
        if case["masked"] == true {
            let mut s = Selection::empty(13, 9);
            for i in 0..117 {
                s.set(i % 13, i / 13, i % 3 != 0);
            }
            d.state.selection = Some(s);
        }
        let before = project::encode(&d);
        d.advanced_effect(case["family"].as_str().unwrap(), &case)
            .unwrap();
        for (i, p) in case["pixels"].as_array().unwrap().iter().enumerate() {
            let expected = p.as_u64().unwrap() as u32;
            let actual = d.state.layers[0].pixels.get(i % 13, i / 13);
            assert_eq!(
                actual, expected,
                "{} kind={} masked={} at {i}",
                case["family"], case["kind"], case["masked"]
            );
        }
        d.undo();
        assert_eq!(
            project::encode(&d),
            before,
            "undo {} {}",
            case["family"],
            case["kind"]
        );
    }
}
#[test]
fn invalid_effect_parameters_preserve_pixels_metadata_and_history() {
    let mut d = fixture();
    let before = project::encode(&d);
    for (f, v) in [
        ("blur", json!({"kind":0,"amount":33})),
        ("blur", json!({"kind":2,"amount":46})),
        ("blur", json!({"angle":"a"})),
        ("distortion", json!({"kind":1,"amount":-101})),
        ("artistic", json!({"kind":0,"strength":1})),
        ("artistic", json!({"kind":5,"radius":5})),
        ("utility", json!({"kind":4,"size":4})),
        ("utility", json!({"kind":2,"parameter":-1})),
        ("render", json!({"seed":-1})),
        ("object", json!({"kind":0,"amount":9})),
        ("object", json!({"option":42})),
        ("object", json!({"color":4294967296u64})),
        ("unknown", json!({})),
        ("blur", json!({"kind":3.2})),
    ] {
        assert!(d.advanced_effect(f, &v).is_err(), "{f} {v}");
        assert_eq!(project::encode(&d), before);
        assert_eq!(d.info()["undo_steps"], 0);
    }
    let mut large = Document::new(2001, 2000).unwrap();
    assert!(large.advanced_effect("render", &json!({})).is_err());
    assert_eq!(large.info()["undo_steps"], 0);
}
#[test]
fn single_pixel_and_transparent_objects_are_safe_at_parameter_boundaries() {
    for family in [
        "blur",
        "distortion",
        "artistic",
        "render",
        "object",
        "utility",
    ] {
        let count = match family {
            "blur" => 4,
            "distortion" | "render" => 5,
            "artistic" => 7,
            "object" => 3,
            _ => 8,
        };
        for kind in 0..count {
            for p in [0, 0x80ff0080, 0xffffffff] {
                let mut d = Document::new(1, 1).unwrap();
                d.state.layers[0].pixels.fill(p);
                d.advanced_effect(family, &json!({"kind":kind})).unwrap();
                if p == 0 && family != "render" && !(family == "object" && kind == 2) {
                    assert_eq!(d.state.layers[0].pixels.get(0, 0), 0);
                }
            }
        }
    }
}
