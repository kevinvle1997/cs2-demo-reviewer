//! The pure part of a replay frame. CI has no graphics card, so this is the
//! share of the frame budget it can hold.
use std::hint::black_box;
use std::time::Duration;

use criterion::{Criterion, criterion_group, criterion_main};
use csmango_engine::{
    Bytes, DrawList, Frame, FrameTimes, MachineFacts, PanelSize, TestScene, fill_draw_list,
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

criterion_group!(frame_path, scene_builder, frame_reading, resource_planner);
criterion_main!(frame_path);
