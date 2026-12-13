use serde_json::json;
use velyntora_engine::{
    curve::{Curve, Node},
    document::Document,
    selection::Selection,
};
#[test]
fn selection_shape_combination_and_inversion_are_pixel_exact() {
    let rect = Selection::shape(12, 10, "rectangle", &[[2., 2.], [8., 8.]]).unwrap();
    assert_eq!(rect.bounds(), Some([2, 2, 8, 8]));
    assert!(rect.get(2, 2));
    assert!(!rect.get(8, 2));
    let ellipse = Selection::shape(12, 10, "ellipse", &[[2., 2.], [8., 8.]]).unwrap();
    assert!(!ellipse.get(2, 2));
    assert!(ellipse.get(4, 4));
    let mut difference = rect.clone();
    difference.combine(&ellipse, "subtract");
    assert!(difference.get(2, 2));
    assert!(!difference.get(4, 4));
    assert!(!rect.invert().get(2, 2));
}
#[test]
fn all_painting_and_fill_respect_selection() {
    let mut d = Document::new(12, 12).unwrap();
    d.select_region("rectangle", &[[3., 3.], [7., 7.]], "replace", 0)
        .unwrap();
    d.begin();
    d.stroke(0., 5., 12., 5., 12., 0xff000000, 1., false, false)
        .unwrap();
    d.end();
    assert_eq!(d.pixel(2, 5), 0xffffffff);
    assert_eq!(d.pixel(4, 5), 0xff000000);
    d.begin();
    d.bucket(4, 5, 0xffff0000, 0).unwrap();
    d.end();
    assert_eq!(d.pixel(4, 5), 0xffff0000);
    assert_eq!(d.pixel(8, 5), 0xffffffff);
}
#[test]
fn overlapping_move_uses_a_frozen_source_and_undo_restores_selection() {
    let mut d = Document::new(8, 1).unwrap();
    d.state.layers[0].pixels.fill(0);
    d.state.layers[0].pixels.set(0, 0, 0xffff0000);
    d.state.layers[0].pixels.set(1, 0, 0xff0000ff);
    d.select_region("rectangle", &[[0., 0.], [2., 1.]], "replace", 0)
        .unwrap();
    d.move_selected(1, 0, true).unwrap();
    assert_eq!(d.pixel(0, 0), 0);
    assert_eq!(d.pixel(1, 0), 0xffff0000);
    assert_eq!(d.pixel(2, 0), 0xff0000ff);
    d.undo();
    assert_eq!(d.pixel(0, 0), 0xffff0000);
    assert_eq!(
        d.state.selection.as_ref().unwrap().bounds(),
        Some([0, 0, 2, 1])
    );
}
#[test]
fn clipboard_and_selection_only_move_do_not_damage_pixels() {
    let mut d = Document::new(10, 10).unwrap();
    d.select_region("rectangle", &[[2., 2.], [4., 4.]], "replace", 0)
        .unwrap();
    d.copy_selection().unwrap();
    d.delete_selected();
    assert_eq!(d.pixel(2, 2), 0);
    d.paste_clipboard(6, 6).unwrap();
    assert_eq!(d.pixel(6, 6), 0xffffffff);
    let pixel = d.pixel(6, 6);
    d.move_selected(-2, 0, false).unwrap();
    assert_eq!(d.pixel(6, 6), pixel);
    assert_eq!(
        d.state.selection.as_ref().unwrap().bounds(),
        Some([4, 6, 6, 8])
    );
}
#[test]
fn wand_uses_contiguous_composite_pixels_and_tolerance() {
    let mut d = Document::new(5, 1).unwrap();
    for (x, c) in [0xff000000, 0xff050505, 0xffeeeeee, 0xff000000, 0xff000000]
        .into_iter()
        .enumerate()
    {
        d.state.layers[0].pixels.set(x, 0, c);
    }
    d.select_region("wand", &[[0., 0.]], "replace", 5).unwrap();
    let mask = d.state.selection.as_ref().unwrap();
    assert!(mask.get(0, 0) && mask.get(1, 0));
    assert!(!mask.get(3, 0));
}
#[test]
fn curve_geometry_matches_the_original_java_tension_formula() {
    let mut c = Curve {
        nodes: vec![
            Node {
                x: 0.,
                y: 0.,
                tension: 0.,
            },
            Node {
                x: 40.,
                y: 70.,
                tension: 1. / 3.,
            },
            Node {
                x: 100.,
                y: 0.,
                tension: 0.,
            },
        ],
    };
    assert_eq!(c.segment(0, 0.5), [13.75, 35.]);
    assert_eq!(c.segment(1, 0.5), [76.25, 35.]);
    c.nodes[1].tension = 0.;
    assert_eq!(c.segment(0, 0.5), [20., 35.]);
    assert_eq!(c.hit(40., 70., 1.), Some(1));
}
#[test]
fn curve_remains_editable_until_confirm_and_image_undo_restores_it() {
    let mut d = Document::new(100, 100).unwrap();
    for (action, x, y) in [
        ("down", 10., 50.),
        ("move", 90., 50.),
        ("up", 90., 50.),
        ("down", 50., 50.),
        ("move", 50., 20.),
        ("up", 50., 20.),
    ] {
        d.curve_action(action, x, y, 8., 0., 0xff000000, 4., 1.)
            .unwrap();
    }
    assert_eq!(d.state.curve.as_ref().unwrap().lines[0].nodes.len(), 3);
    assert_eq!(d.pixel(50, 20), 0xffffffff);
    d.curve_action("corner", 0., 0., 8., 0., 0xff000000, 4., 1.)
        .unwrap();
    d.curve_action("confirm", 0., 0., 8., 0., 0xff000000, 4., 1.)
        .unwrap();
    assert!(d.state.curve.is_none());
    assert_ne!(d.pixel(50, 20), 0xffffffff);
    d.undo();
    assert!(d.state.curve.is_some());
    assert_eq!(d.pixel(50, 20), 0xffffffff);
}
#[test]
fn catalogue_preserves_all_original_presets_and_categories() {
    let presets = velyntora_engine::brush::catalogue();
    assert_eq!(presets.len(), 34);
    let categories: std::collections::HashSet<_> = presets.iter().map(|p| &p.category).collect();
    assert_eq!(categories.len(), 9);
    for p in presets {
        assert!(p.tips.len() >= 16384 && p.tips.len() % 16384 == 0);
        assert!(p.texture.is_empty() || p.texture.len() == 16384);
        assert!(p.params.iter().all(|v| v.is_finite()));
    }
}
#[test]
fn every_brush_respects_the_mask_and_undo() {
    for p in velyntora_engine::brush::catalogue() {
        let mut d = Document::new(64, 48).unwrap();
        d.select_region("rectangle", &[[8., 8.], [50., 40.]], "replace", 0)
            .unwrap();
        d.configure_brush(p.id).unwrap();
        d.begin();
        d.tip_stroke(2., 2., 55., 42., 20., 0xffaa0033, 1., 0.8)
            .unwrap();
        d.end();
        assert_eq!(d.pixel(3, 3), 0xffffffff, "{}", p.name);
        d.undo();
        assert_eq!(d.pixel(32, 24), 0xffffffff);
    }
}
#[test]
fn filled_shapes_fill_the_interior_without_a_brush_width_dependency() {
    let mut d = Document::new(20, 20).unwrap();
    d.draw_shape(
        "Rectángulo relleno",
        4.,
        4.,
        16.,
        16.,
        1.,
        0xff000000,
        1.,
        &[],
    )
    .unwrap();
    assert_eq!(d.pixel(8, 8), 0xff000000);
    assert_eq!(d.pixel(2, 2), 0xffffffff);
    d.undo();
    assert_eq!(d.pixel(8, 8), 0xffffffff);
    d.layer_command("add", 0, &json!(null)).unwrap();
}
#[test]
fn classic_opacity_and_recolor_match_the_original_grouped_stroke_contract() {
    let mut d = Document::new(64, 32).unwrap();
    d.state.layers[0].pixels.fill(0);
    d.begin();
    for _ in 0..20 {
        d.stroke(8.5, 16.5, 40.5, 16.5, 8., 0xffff0000, 0.5, false, true)
            .unwrap();
    }
    d.end();
    assert_eq!(d.pixel(24, 16), 0x80ff0000);
    d.begin();
    d.stroke(8.5, 16.5, 40.5, 16.5, 8., 0xffff0000, 0.5, false, true)
        .unwrap();
    d.end();
    assert_eq!(d.pixel(24, 16) >> 24, 192);
    d.state.layers[0].pixels.fill(0x800000ff);
    d.begin();
    for _ in 0..20 {
        d.sampled_stroke(8.5, 16.5, 40.5, 16.5, 8., 0xffff0000, 0.5, false, 0, 0, 0)
            .unwrap();
    }
    d.end();
    assert_eq!(d.state.layers[0].pixels.get(24, 16), 0x80800080);
}
#[test]
fn brush_pixels_match_the_cpp_engine_across_all_nine_categories() {
    let data = include_bytes!("brush-reference.bin");
    let stride = 4 + 64 * 48 * 4;
    for case in data.chunks_exact(stride) {
        let id = u32::from_le_bytes(case[..4].try_into().unwrap());
        let mut d = Document::new(64, 48).unwrap();
        for y in 0..48 {
            for x in 0..64 {
                let pixel = ((200 + (x + y) % 56) as u32) << 24
                    | (((x * 5) % 256) as u32) << 16
                    | (((y * 7) % 256) as u32) << 8
                    | (((x + y) * 3 % 256) as u32);
                d.state.layers[0].pixels.set(x, y, pixel);
            }
        }
        d.configure_brush(id).unwrap();
        d.begin();
        d.tip_stroke(8.5, 8.5, 45.5, 24.5, 24., 0xffb03080, 0.7, 0.2)
            .unwrap();
        d.tip_stroke(45.5, 24.5, 50.5, 40.5, 24., 0xffb03080, 0.7, 0.8)
            .unwrap();
        d.end();
        for (i, expected) in case[4..].chunks_exact(4).enumerate() {
            let original = u32::from_le_bytes(expected.try_into().unwrap());
            let rust = d.state.layers[0].pixels.get(i % 64, i / 64);
            for shift in [0, 8, 16, 24] {
                assert!(
                    (((rust >> shift) & 255) as i32 - ((original >> shift) & 255) as i32).abs()
                        <= 1,
                    "brush {id}, pixel {i}: {rust:08x} != {original:08x}"
                );
            }
        }
    }
}
#[test]
fn move_preview_uses_original_pixels_and_commits_a_single_undo() {
    let mut d = Document::new(8, 1).unwrap();
    d.state.layers[0].pixels.fill(0);
    d.state.layers[0].pixels.set(0, 0, 0xffff0000);
    d.select_region("rectangle", &[[0., 0.], [1., 1.]], "replace", 0)
        .unwrap();
    d.preview_move(1, 0, true).unwrap();
    d.preview_move(3, 0, true).unwrap();
    assert_eq!(d.pixel(1, 0), 0);
    assert_eq!(d.pixel(3, 0), 0xffff0000);
    d.end();
    d.undo();
    assert_eq!(d.pixel(0, 0), 0xffff0000);
    assert_eq!(d.pixel(3, 0), 0);
    d.preview_move(5, 0, true).unwrap();
    d.cancel();
    assert_eq!(d.pixel(0, 0), 0xffff0000);
    assert_eq!(d.pixel(5, 0), 0);
}
#[test]
fn merge_down_matches_visible_pair_and_undo_preserves_original_layers() {
    let mut d = Document::new(2, 2).unwrap();
    d.state.layers[0].pixels.fill(0x80ff0000);
    d.state.layers[0].opacity = 0.6;
    d.layer_command("add", 0, &json!(null)).unwrap();
    d.state.layers[1].pixels.fill(0x900000ff);
    d.state.layers[1].opacity = 0.7;
    d.state.layers[1].mode = 8;
    let before = d.pixel(0, 0);
    d.layer_command("merge_down", 1, &json!(null)).unwrap();
    assert_eq!(d.pixel(0, 0), before);
    assert_eq!(d.state.layers.len(), 1);
    d.undo();
    assert_eq!(d.state.layers.len(), 2);
    assert_eq!(d.pixel(0, 0), before);
}
