use std::time::Duration;

use csmango_engine::{
    DrawList, PanelSize, RadarPos, ScreenPos, Side, TestScene, fill_draw_list, screen_pos,
    view_fitting,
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
