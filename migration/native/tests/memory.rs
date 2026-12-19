use serde_json::json;
use velyntora_engine::document::Document;
#[test]
fn history_evicts_old_tiles_under_budget_and_preserves_recent_undo() {
    let mut d = Document::new(64, 64).unwrap();
    d.set_history_budget(48 * 1024);
    for n in 0..20 {
        d.begin();
        d.state.layers[0].pixels.set(0, 0, 0xff000000 + n);
        d.end();
    }
    assert!(d.info()["history_bytes"].as_u64().unwrap() <= 48 * 1024);
    assert!(d.info()["undo_steps"].as_u64().unwrap() < 20);
    d.undo();
    assert_eq!(d.pixel(0, 0), 0xff000012);
    d.redo();
    assert_eq!(d.pixel(0, 0), 0xff000013);
}
#[test]
fn unchanged_layers_share_tile_indexes_and_history_does_not_count_pixels_twice() {
    let mut d = Document::new(512, 512).unwrap();
    for y in (0..512).step_by(64) {
        for x in (0..512).step_by(64) {
            d.state.layers[0].pixels.set(x, y, 0xff0080ff);
        }
    }
    d.set_history_budget(128 * 1024);
    for n in 0..80 {
        d.layer_command("rename", 0, &json!(format!("Capa {n}")))
            .unwrap();
    }
    assert!(d.info()["history_bytes"].as_u64().unwrap() < 128 * 1024);
    assert_eq!(d.info()["undo_steps"], 80);
    d.undo();
    assert_eq!(d.state.layers[0].name, "Capa 78");
    assert_eq!(d.pixel(0, 0), 0xff0080ff);
}

#[test]
fn serialized_size_cannot_wrap_on_32_bit_android(){
    let mut d=Document::new(6000,6000).unwrap();
    for _ in 1..32 {d.layer_command("duplicate",d.state.active,&json!(null)).unwrap();}
    assert!(velyntora_engine::project::encoded_size(&d)>512*1024*1024);
}
