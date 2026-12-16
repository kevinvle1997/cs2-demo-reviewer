//! The pure part of a replay frame. CI has no graphics card, so this is the
//! share of the frame budget it can hold.
use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use csmango_engine::{
    Bytes, DrawList, Frame, FrameTimes, MachineFacts, PanelSize, Presence, ReplayScene, RoundFact,
    RoundTicks, Side, Team, TestScene, Tick, fill_draw_list, fill_replay_draw_list, map_projection,
    plan_frames, plan_resources, view_fitting,
};

fn scene_builder(criterion: &mut Criterion) {
    let view = view_fitting(PanelSize {
        width: 1920.0,
        height: 1080.0,
    });
    let mut list = DrawList::default();
    let mut frame = 0_u64;
    criterion.bench_function("fill_draw_list, ten dots", |bench| {
        bench.iter(|| {
            frame += 1;
            let scene = TestScene {
                at: Duration::from_micros(frame * 4167),
                view: &view,
            };
            fill_draw_list(black_box(&scene), &mut list);
        });
    });
}

/// Two minutes of ten players walking: as many rows as a long round stores.
fn long_round() -> RoundTicks {
    let round = RoundFact {
        number: 1,
        start: Tick(0),
        freeze_end: Tick(960),
        end: Tick(7600),
        last: Tick(7679),
        winner: Side::T,
        t_team: Team::A,
        lineup: 0b11_1111_1111,
        reason: "bomb_exploded".to_owned(),
    };
    let mut ticks = RoundTicks::absent(&round, 10);
    for row in 0..ticks.x.len() {
        let step = (row % 7680) as f32;
        ticks.x[row] = -2000.0 + step * 0.4;
        ticks.y[row] = -1500.0 + step * 0.3;
        ticks.yaw[row] = step % 360.0;
        ticks.alive[row] = true;
        let on_t = row / 7680 < 5;
        ticks.presence[row] = if on_t { Presence::T } else { Presence::Ct };
    }
    ticks
}

fn replay_scene_builder(criterion: &mut Criterion) {
    let view = view_fitting(PanelSize {
        width: 1920.0,
        height: 1080.0,
    });
    let projection = map_projection("de_mirage").expect("Mirage is in the table");
    let ticks = long_round();
    let mut list = DrawList::default();
    let mut frame = 0_u32;
    criterion.bench_function("fill_replay_draw_list, ten players", |bench| {
        bench.iter(|| {
            // A 240 Hz display shows a new moment every 0.27 ticks.
            frame = (frame + 1) % 28_000;
            let scene = ReplayScene {
                ticks: &ticks,
                tick: f64::from(frame) * 0.27,
                projection: &projection,
                view: &view,
            };
            fill_replay_draw_list(black_box(&scene), &mut list);
        });
    });
}

fn frame_reading(criterion: &mut Criterion) {
    let mut times = FrameTimes::default();
    for nth in 0..600_u64 {
        times.note_frame(Frame {
            gap: Duration::from_micros(4167),
            cost: Duration::from_micros(600 + nth % 300),
        });
    }
    criterion.bench_function("frame reading and plan, full window", |bench| {
        bench.iter(|| {
            let reading = times.reading().expect("600 frames were noted");
            plan_frames(black_box(reading.refresh), reading.cost_p99)
        });
    });
}

fn resource_planner(criterion: &mut Criterion) {
    let facts = MachineFacts {
        threads: 16,
        memory_total: Bytes(32 * Bytes::GIGABYTE),
        memory_free: Bytes(20 * Bytes::GIGABYTE),
        disk_free: Bytes(500 * Bytes::GIGABYTE),
    };
    criterion.bench_function("plan_resources", |bench| {
        bench.iter(|| plan_resources(black_box(&facts)));
    });
}

criterion_group!(
    frame_path,
    scene_builder,
    replay_scene_builder,
    frame_reading,
    resource_planner
);
criterion_main!(frame_path);
