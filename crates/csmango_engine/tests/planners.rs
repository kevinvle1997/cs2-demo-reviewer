use std::time::Duration;

use csmango_engine::{
    Bytes, DrawPace, MachineFacts, Redraw, ResourcePlan, WindowPlace, WorkerPlan, draw_pace,
    plan_frames, plan_resources,
};

fn gigabytes(count: u64) -> Bytes {
    Bytes(count * Bytes::GIGABYTE)
}

#[test]
fn the_cs2_minimum_pc_gets_two_workers_in_use_and_three_when_idle() {
    let cs2_minimum = MachineFacts {
        threads: 4,
        memory_total: gigabytes(8),
        memory_free: gigabytes(5),
        disk_free: gigabytes(100),
    };
    assert_eq!(
        plan_resources(&cs2_minimum),
        ResourcePlan {
            in_use: WorkerPlan {
                workers: 2,
                threads_per_worker: 1
            },
            idle: WorkerPlan {
                workers: 3,
                threads_per_worker: 1
            },
            cache: Bytes(5 * Bytes::GIGABYTE / 4),
            catch_up_workers: 2,
        },
        "half the threads in use, all but one when idle, a quarter of free memory cached, two catch-ups"
    );
}

#[test]
fn a_large_pc_gets_more_workers_from_the_same_rule() {
    let large = MachineFacts {
        threads: 32,
        memory_total: gigabytes(64),
        memory_free: gigabytes(48),
        disk_free: gigabytes(900),
    };
    let plan = plan_resources(&large);
    assert_eq!(plan.in_use.workers, 16, "half of 32 threads while in use");
    assert_eq!(plan.idle.workers, 31, "all but one of 32 threads when idle");
    assert_eq!(
        plan.catch_up_workers, 2,
        "catch-ups stay at two, for the store's one thread"
    );
}

#[test]
fn free_memory_caps_the_workers_and_gives_each_the_spare_cores() {
    let short_of_memory = MachineFacts {
        threads: 16,
        memory_total: gigabytes(16),
        memory_free: gigabytes(4),
        disk_free: gigabytes(200),
    };
    assert_eq!(
        plan_resources(&short_of_memory).in_use,
        WorkerPlan {
            workers: 2,
            threads_per_worker: 4
        },
        "4 GB free holds two 1.5 GB workers, which share the eight cores in use"
    );
}

#[test]
fn no_worker_is_planned_when_free_memory_has_no_room_for_one() {
    let nearly_full = MachineFacts {
        threads: 8,
        memory_total: gigabytes(8),
        memory_free: gigabytes(1),
        disk_free: gigabytes(50),
    };
    assert_eq!(
        plan_resources(&nearly_full).idle,
        WorkerPlan {
            workers: 0,
            threads_per_worker: 0
        },
        "1 GB free is below one worker's 1.5 GB cap"
    );
    assert_eq!(
        plan_resources(&nearly_full).catch_up_workers,
        1,
        "the stored matches still catch up, one at a time, as before there was a plan"
    );
}

#[test]
fn a_pc_with_two_threads_or_room_for_one_worker_catches_up_one_match_at_a_time() {
    let two_threads = MachineFacts {
        threads: 2,
        memory_total: gigabytes(8),
        memory_free: gigabytes(6),
        disk_free: gigabytes(100),
    };
    assert_eq!(
        plan_resources(&two_threads).catch_up_workers,
        1,
        "one of two threads is in use"
    );
    let room_for_one_decode = MachineFacts {
        threads: 4,
        memory_free: Bytes(7 * Bytes::GIGABYTE / 2),
        ..two_threads
    };
    let plan = plan_resources(&room_for_one_decode);
    assert_eq!(
        plan.in_use.workers, 2,
        "3.5 GB free holds two 1.5 GB workers"
    );
    assert_eq!(
        plan.catch_up_workers, 1,
        "but not two catch-ups that each decode a FACEIT demo again, at 2 GB"
    );
}

#[test]
fn the_frame_budget_is_half_the_refresh_interval_at_any_rate() {
    let at_240_hz = Duration::from_micros(4167);
    let plan = plan_frames(at_240_hz, Duration::from_micros(900));
    assert_eq!(plan.budget, at_240_hz / 2, "half of one refresh at 240 Hz");
    assert_eq!(
        plan.redraw,
        Redraw::EveryRefresh,
        "a 0.9 ms frame fits a 2.1 ms budget"
    );
}

#[test]
fn a_frame_cost_over_budget_falls_back_to_every_second_refresh() {
    let at_240_hz = Duration::from_micros(4167);
    let plan = plan_frames(at_240_hz, Duration::from_micros(3000));
    assert_eq!(
        plan.redraw,
        Redraw::EverySecondRefresh,
        "a 3 ms frame misses a 2.1 ms budget"
    );
}

#[test]
fn a_window_behind_the_running_game_draws_slowly_and_no_other() {
    assert_eq!(
        draw_pace(WindowPlace::Behind, true),
        DrawPace::BehindTheGame,
        "behind the running game, the replay draws slowly"
    );
    assert_eq!(
        draw_pace(WindowPlace::Behind, false),
        DrawPace::WithTheDisplay,
        "a replay on a second monitor stays smooth while no game runs"
    );
    assert_eq!(
        draw_pace(WindowPlace::InFront, true),
        DrawPace::WithTheDisplay,
        "in front, it keeps pace even while the game runs"
    );
    assert_eq!(
        draw_pace(WindowPlace::InFront, false),
        DrawPace::WithTheDisplay,
        "in front with no game, it keeps pace"
    );
}
