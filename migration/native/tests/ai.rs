use serde_json::json;
use velyntora_engine::{ai, document::Document};
#[test]
fn real_migan_preserves_alpha_exterior_and_undo() {
    let Ok(model) = std::env::var("VELYNTORA_MIGAN_MODEL") else {
        return;
    };
    let runtime = std::env::var("VELYNTORA_ORT").expect("real runtime required with model");
    let mut d = Document::new(48, 40).unwrap();
    for y in 0..40 {
        for x in 0..48 {
            d.state.layers[0].pixels.set(
                x,
                y,
                0x80000000 | ((x as u32 * 5) << 16) | ((y as u32 * 6) << 8) | 33,
            );
        }
    }
    let before = d.state.layers[0].pixels.clone();
    let strokes = json!([{"size":8,"points":[[20,18],[25,20]]}]);
    let mask = ai::mask(&d, &strokes).unwrap();
    let id = ai::start(
        77,
        &d,
        &json!({"strokes":strokes,"model":model,"runtime":runtime}),
    )
    .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    loop {
        let s = ai::status(77, id).unwrap();
        if s["done"] == true {
            assert!(s["error"].is_null(), "{s}");
            assert_eq!(s["ready"], true);
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    assert_eq!(d.revision, 1);
    assert_eq!(d.state.layers[0].pixels.get(21, 19), before.get(21, 19));
    let mut preview = vec![0; 48 * 40 * 4];
    assert!(ai::preview(77, &d, &mut preview, 48, 40));
    ai::apply(77, id, &mut d).unwrap();
    let mut changed = 0;
    for y in 0..40 {
        for x in 0..48 {
            let a = before.get(x, y);
            let b = d.state.layers[0].pixels.get(x, y);
            assert_eq!(a >> 24, b >> 24);
            if !mask.get(x, y) {
                assert_eq!(a, b)
            } else if a != b {
                changed += 1
            }
        }
    }
    assert!(changed > 0);
    d.try_undo().unwrap();
    for y in 0..40 {
        for x in 0..48 {
            assert_eq!(before.get(x, y), d.state.layers[0].pixels.get(x, y))
        }
    }
    // A failed hash check never changes a document and is reported by the worker.
    let bad = ai::start(
        77,
        &d,
        &json!({"strokes":strokes,"model":"/not/a/model","runtime":runtime}),
    )
    .unwrap();
    while ai::status(77, bad).unwrap()["done"] != true {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ai::status(77, bad).unwrap()["error"].is_string());
    assert!(ai::apply(77, bad, &mut d).is_err());
    ai::cancel(77);
    // Stale results cannot replace edits made while inference was running.
    let stale = ai::start(
        77,
        &d,
        &json!({"strokes":strokes,"model":model,"runtime":runtime}),
    )
    .unwrap();
    d.resize_canvas(50, 42, 4).unwrap();
    while ai::status(77, stale).unwrap()["done"] != true {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ai::apply(77, stale, &mut d).is_err());
    let mut preview = vec![0; 50 * 42 * 4];
    assert!(!ai::preview(77, &d, &mut preview, 50, 42));
    ai::cancel(77);
    let canceled = ai::start(
        77,
        &d,
        &json!({"strokes":strokes,"model":model,"runtime":runtime}),
    )
    .unwrap();
    ai::cancel(77);
    loop {
        let status = ai::status(77, canceled);
        // Already-finished tasks are discarded immediately by cancel.
        if status.is_err() || status.as_ref().unwrap()["done"] == true {
            break;
        }
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert!(ai::apply(77, canceled, &mut d).is_err());
    ai::cancel(77);
}
