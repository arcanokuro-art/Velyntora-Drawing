use serde_json::json;
use velyntora_engine::{document::Document, history::Archive, project};
#[test]
fn disk_history_restores_pixels_selections_and_dimensions_without_evicting_recent_steps() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Document::new(128, 128).unwrap();
    d.configure_history(dir.path().to_path_buf(), 8 * 1024 * 1024)
        .unwrap();
    d.set_history_budget(16 * 1024);
    let original = project::encode(&d);
    for n in 0..8 {
        d.begin();
        for y in 0..128 {
            for x in 0..128 {
                d.state.layers[0]
                    .pixels
                    .set(x, y, 0xff000000 | ((x + y * 128 + n * 79) as u32));
            }
        }
        d.end();
    }
    assert!(d.info()["history_disk_bytes"].as_u64().unwrap() > 0);
    assert_eq!(d.info()["undo_steps"], 8);
    assert!(d.info()["history_bytes"].as_u64().unwrap() <= 16 * 1024);
    let painted = project::encode(&d);
    d.resize_canvas(132, 130, 4).unwrap();
    assert_eq!((d.width, d.height), (132, 130));
    d.try_undo().unwrap();
    assert_eq!(project::encode(&d), painted);
    for _ in 0..8 {
        d.try_undo().unwrap();
    }
    assert_eq!(project::encode(&d), original);
    for _ in 0..8 {
        d.try_redo().unwrap();
    }
    assert_eq!(project::encode(&d), painted);
    drop(d);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
#[test]
fn snapshot_stream_preserves_curve_and_selection_and_sparse_uniform_layers() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Document::new(6000, 6000).unwrap();
    d.layer_command("duplicate", 0, &json!(null)).unwrap();
    d.select_region("rectangle", &[[1., 2.], [4., 6.]], "replace", 0)
        .unwrap();
    d.curve_action("down", 0., 0., 12., 0., 0xff0080ff, 4., 1.)
        .unwrap();
    let mut archive = Archive::save(&d.state, dir.path(), 8 * 1024 * 1024).unwrap();
    assert!(archive.bytes < 128 * 1024);
    let saved = archive.load().unwrap();
    assert_eq!(saved.layers.len(), 2);
    assert_eq!((saved.width, saved.height), (6000, 6000));
    assert!(saved.selection.unwrap().get(2, 3));
    assert_eq!(saved.curve, d.state.curve);
}
#[test]
fn disk_budget_is_hard_and_storage_failure_keeps_current_document_valid() {
    let dir = tempfile::tempdir().unwrap();
    let mut d = Document::new(512, 512).unwrap();
    d.configure_history(dir.path().to_path_buf(), 1024 * 1024)
        .unwrap();
    d.set_history_budget(16 * 1024);
    let mut rng = 7u32;
    for _ in 0..8 {
        d.begin();
        for y in 0..512 {
            for x in 0..512 {
                rng ^= rng << 13;
                rng ^= rng >> 17;
                rng ^= rng << 5;
                d.state.layers[0].pixels.set(x, y, rng);
            }
        }
        d.end();
        assert!(d.info()["history_disk_bytes"].as_u64().unwrap() <= 1024 * 1024);
    }
    let before = project::encode(&d);
    let blocked = dir.path().join("blocked");
    std::fs::write(&blocked, b"file").unwrap();
    assert!(d
        .configure_history(blocked.join("child"), 1024 * 1024)
        .is_err());
    assert_eq!(project::encode(&d), before);
}
