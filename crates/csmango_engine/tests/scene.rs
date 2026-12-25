use std::time::Duration;

use csmango_engine::{
    DrawList, LabelBox, PanelSize, RadarBox, RadarPos, ScreenPos, Side, TestScene, fill_draw_list,
    screen_pos, stack_labels, view_fitting, view_focusing,
};

#[test]
fn the_radar_image_is_shown_whole_and_centered_in_a_wide_panel() {
    let view = view_fitting(PanelSize {
        width: 1600.0,
        height: 512.0,
    });
    assert_eq!(view.scale, 0.5, "a 1024 px image fits a 512 px tall panel");
    assert_eq!(
        screen_pos(RadarPos { x: 0.0, y: 0.0 }, &view),
        ScreenPos { x: 544.0, y: 0.0 },
        "the image's corner sits so that equal space is left on both sides"
    );
}

#[test]
fn the_test_scene_keeps_ten_dots_five_a_side_inside_the_radar_image() {
    let view = view_fitting(PanelSize {
        width: 1024.0,
        height: 1024.0,
    });
    let mut list = DrawList::default();
    for tenth_of_a_second in 0..600 {
        let scene = TestScene {
            at: Duration::from_millis(tenth_of_a_second * 100),
            view: &view,
        };
        fill_draw_list(&scene, &mut list);
        assert_eq!(list.dots.len(), 10, "ten players");
        let t_side = list.dots.iter().filter(|dot| dot.side == Side::T).count();
        assert_eq!(t_side, 5, "five a side");
        for dot in &list.dots {
            let inside =
                (0.0..=1024.0).contains(&dot.center.x) && (0.0..=1024.0).contains(&dot.center.y);
            assert!(inside, "a dot stays on the image, got {:?}", dot.center);
        }
    }
}

#[test]
fn the_dots_move_between_frames() {
    let view = view_fitting(PanelSize {
        width: 1024.0,
        height: 1024.0,
    });
    let mut first = DrawList::default();
    let mut next = DrawList::default();
    fill_draw_list(
        &TestScene {
            at: Duration::ZERO,
            view: &view,
        },
        &mut first,
    );
    fill_draw_list(
        &TestScene {
            at: Duration::from_millis(4),
            view: &view,
        },
        &mut next,
    );
    assert_ne!(first.dots, next.dots, "one 240 Hz frame later, dots moved");
}

#[test]
fn refilling_a_draw_list_reuses_its_buffer() {
    let view = view_fitting(PanelSize {
        width: 800.0,
        height: 600.0,
    });
    let mut list = DrawList::default();
    let scene = TestScene {
        at: Duration::from_secs(1),
        view: &view,
    };
    fill_draw_list(&scene, &mut list);
    let buffer = list.dots.as_ptr();
    fill_draw_list(&scene, &mut list);
    assert_eq!(
        list.dots.as_ptr(),
        buffer,
        "the second frame allocated nothing"
    );
}

fn label(left: f32, top: f32) -> LabelBox {
    LabelBox {
        left,
        top,
        width: 60.0,
        height: 16.0,
    }
}

#[test]
fn names_of_players_who_stand_together_stack_and_the_rest_stay_put() {
    let mut labels = [
        label(100.0, 108.0),
        label(110.0, 100.0),
        label(105.0, 104.0),
        label(400.0, 104.0),
    ];
    stack_labels(&mut labels, 3.0);
    assert_eq!(labels[1].top, 100.0, "the highest label keeps its place");
    assert_eq!(labels[2].top, 119.0, "the next goes under it, a gap apart");
    assert_eq!(labels[0].top, 138.0, "and the third under the second");
    assert_eq!(
        labels[3],
        label(400.0, 104.0),
        "a label on its own is not moved"
    );
}

#[test]
fn labels_that_only_touch_are_left_where_they_are() {
    let mut labels = [label(0.0, 0.0), label(60.0, 0.0), label(0.0, 16.0)];
    let before = labels;
    stack_labels(&mut labels, 3.0);
    assert_eq!(labels, before, "side by side and one under the other");
}

#[test]
fn a_zoomed_view_frames_the_box_and_never_shrinks_the_map() {
    let panel = PanelSize {
        width: 1000.0,
        height: 1000.0,
    };
    let small = RadarBox {
        min: RadarPos { x: 400.0, y: 400.0 },
        max: RadarPos { x: 500.0, y: 500.0 },
    };
    let view = view_focusing(panel, small, 2.5);
    let fitted = view_fitting(panel);
    assert!(
        (view.scale - fitted.scale * 2.5).abs() < 1e-4,
        "the zoom is capped at 2.5 times the fitted view"
    );
    let center = screen_pos(RadarPos { x: 450.0, y: 450.0 }, &view);
    assert!(
        (center.x - 500.0).abs() < 1e-3 && (center.y - 500.0).abs() < 1e-3,
        "the box's middle is the panel's middle"
    );
}
