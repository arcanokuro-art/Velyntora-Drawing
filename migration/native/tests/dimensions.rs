use serde_json::json;
use velyntora_engine::{document::Document, project};
#[test]
fn all_canvas_anchors_preserve_layers_and_undo_restores_dimensions() {
    for anchor in 0..9 {
        let mut d = Document::new(2, 2).unwrap();
        d.state.layers[0].pixels.fill(0);
        d.state.layers[0].pixels.set(0, 0, 0xff0080ff);
        d.layer_command("add", 0, &json!(null)).unwrap();
        d.state.layers[1].pixels.set(1, 1, 0x80ff0000);
        let before = project::encode(&d);
        d.resize_canvas(4, 4, anchor).unwrap();
        let (dx, dy) = ((anchor % 3), (anchor / 3));
        assert_eq!((d.width, d.height), (4, 4));
        assert_eq!(d.state.layers[0].pixels.get(dx, dy), 0xff0080ff);
        assert_eq!(d.state.layers[1].pixels.get(dx + 1, dy + 1), 0x80ff0000);
        assert_eq!(
            d.pixel(if dx > 0 { 0 } else { 3 }, if dy > 0 { 0 } else { 3 }),
            0
        );
        let after = project::encode(&d);
        d.try_undo().unwrap();
        assert_eq!((d.width, d.height), (2, 2));
        assert_eq!(project::encode(&d), before);
        d.try_redo().unwrap();
        assert_eq!(project::encode(&d), after);
    }
}
#[test]
fn resampling_is_premultiplied_and_nearest_and_selection_scales() {
    let mut d = Document::new(2, 1).unwrap();
    d.state.layers[0].pixels.set(0, 0, 0x00ff0000);
    d.state.layers[0].pixels.set(1, 0, 0xff0000ff);
    d.select_region("rectangle", &[[1., 0.], [2., 1.]], "replace", 0)
        .unwrap();
    let before = project::encode(&d);
    d.resize_image(4, 2, "bilinear").unwrap();
    assert_eq!(d.state.layers[0].pixels.get(1, 0), 0x400000ff);
    assert_eq!(d.state.layers[0].pixels.get(2, 0), 0xbf0000ff);
    assert!(!d.state.selection.as_ref().unwrap().get(1, 0));
    assert!(d.state.selection.as_ref().unwrap().get(2, 1));
    d.undo();
    assert_eq!(project::encode(&d), before);
    d.resize_image(4, 1, "nearest").unwrap();
    assert_eq!(d.state.layers[0].pixels.get(1, 0), 0x00ff0000);
    assert_eq!(d.state.layers[0].pixels.get(2, 0), 0xff0000ff);
}
#[test]
fn crop_uses_selection_bounds_for_every_layer_and_serializes_new_size() {
    let mut d = Document::new(6, 4).unwrap();
    d.layer_command("add", 0, &json!(null)).unwrap();
    d.state.layers[1].pixels.set(3, 2, 0xff0080ff);
    d.select_region("rectangle", &[[2., 1.], [5., 3.]], "replace", 0)
        .unwrap();
    let before = project::encode(&d);
    d.crop_selection().unwrap();
    assert_eq!((d.width, d.height), (3, 2));
    assert_eq!(d.state.layers[1].pixels.get(1, 1), 0xff0080ff);
    let r = project::decode(&project::encode(&d)).unwrap();
    assert_eq!((r.width, r.height), (3, 2));
    d.undo();
    assert_eq!(project::encode(&d), before);
}
#[test]
fn bad_dimensions_or_budgets_do_not_mutate_or_allocate_dense_layers() {
    let mut d = Document::new(8, 8).unwrap();
    let before = project::encode(&d);
    assert!(d.resize_canvas(0, 1, 4).is_err());
    assert!(d.resize_canvas(4, 4, 9).is_err());
    assert!(d.resize_image(6001, 1, "nearest").is_err());
    assert!(d.resize_image(8, 8, "bad").is_err());
    assert!(d.crop_selection().is_err());
    assert_eq!(project::encode(&d), before);
    assert_eq!(d.info()["undo_steps"], 0);
}
