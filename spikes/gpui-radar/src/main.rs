//! GPUI spike: load a CS2 demo and replay player positions on a 2D radar.
//!
//! Usage: gpui-radar [path/to/demo.dem] [--tick N] [--play] [--speed X]
//! Keys: space play/pause, left/right seek 5s (shift: 30s), up/down speed,
//! [ / ] previous/next round.

mod demo;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use demo::{MapTransform, Replay, Team};
use gpui::{
    App, Application, Bounds, Context, DispatchPhase, FocusHandle, Hsla, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PathBuilder, PathPromptOptions, Pixels,
    SharedString, TextRun, Window, WindowBounds, WindowOptions, canvas, div, fill, img, point,
    prelude::*, px, rgb, size,
};

const RADAR_PX: f32 = 1024.0; // CS2 radar images are 1024x1024
const SPEEDS: &[f32] = &[0.25, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0];

enum LoadState {
    Empty,
    Loading(PathBuf, Instant),
    Failed(String),
    Ready(Box<Playback>),
}

struct Playback {
    replay: Arc<Replay>,
    transform: Option<MapTransform>,
    radar_image: Option<PathBuf>,
    /// Fractional tick so slow speeds still advance smoothly.
    cur_tick: f64,
    playing: bool,
    speed_idx: usize,
    last_frame: Option<Instant>,
    scrubbing: bool,
}

impl Playback {
    fn idx(&self) -> usize {
        self.replay.tick_index_for(self.cur_tick as i32)
    }
    fn first_tick(&self) -> i32 {
        *self.replay.ticks.first().unwrap_or(&0)
    }
    fn last_tick(&self) -> i32 {
        *self.replay.ticks.last().unwrap_or(&0)
    }
    fn seek_tick(&mut self, tick: f64) {
        self.cur_tick = tick.clamp(self.first_tick() as f64, self.last_tick() as f64);
    }
    fn seek_fraction(&mut self, f: f32) {
        let (a, b) = (self.first_tick() as f64, self.last_tick() as f64);
        self.seek_tick(a + (b - a) * f.clamp(0.0, 1.0) as f64);
    }
    fn round_at(&self, tick: i32) -> usize {
        self.replay
            .rounds
            .iter()
            .rposition(|r| r.start_tick <= tick)
            .map(|i| i + 1)
            .unwrap_or(0)
    }
    fn jump_round(&mut self, delta: i32) {
        let cur = self.round_at(self.cur_tick as i32) as i32; // 1-based, 0 = warmup
        let target = (cur + delta).max(1) as usize;
        if let Some(r) = self.replay.rounds.get(target - 1) {
            self.cur_tick = r.live_tick as f64;
        }
    }
}

struct RadarApp {
    state: LoadState,
    assets: PathBuf,
    focus: FocusHandle,
    start_tick: Option<i32>,
    autoplay: bool,
    start_speed: Option<f32>,
}

impl RadarApp {
    fn load(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.state = LoadState::Loading(path.clone(), Instant::now());
        cx.notify();
        let assets = self.assets.clone();
        // Parse off the UI thread so the window stays responsive.
        let task = cx
            .background_executor()
            .spawn(async move { demo::load(&path) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.state = match result {
                    Ok(replay) => {
                        let transform = demo::load_map_transform(
                            &assets.join("map_data.json"),
                            &replay.map_name,
                        )
                        .ok();
                        let radar = assets.join(format!("{}.png", replay.map_name));
                        let mut pb = Playback {
                            transform,
                            radar_image: radar.exists().then_some(radar),
                            cur_tick: 0.0,
                            playing: this.autoplay,
                            speed_idx: SPEEDS
                                .iter()
                                .position(|s| Some(*s) == this.start_speed)
                                .unwrap_or(2),
                            last_frame: None,
                            scrubbing: false,
                            replay: Arc::new(replay),
                        };
                        // Default: start at round 1 going live, not in warmup.
                        let start = this
                            .start_tick
                            .or_else(|| pb.replay.rounds.first().map(|r| r.live_tick))
                            .unwrap_or(pb.first_tick());
                        pb.seek_tick(start as f64);
                        eprintln!(
                            "parsed {}: {} ticks, {} players, {} rounds, {} kills in {} ms",
                            pb.replay.map_name,
                            pb.replay.ticks.len(),
                            pb.replay.players.len(),
                            pb.replay.rounds.len(),
                            pb.replay.kills.len(),
                            pb.replay.parse_ms
                        );
                        LoadState::Ready(Box::new(pb))
                    }
                    Err(e) => LoadState::Failed(format!("{e:#}")),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_dialog(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open demo".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(p) = paths.into_iter().next()
            {
                this.update(cx, |this, cx| this.load(p, cx)).ok();
            }
        })
        .detach();
    }

    fn playback(&mut self) -> Option<&mut Playback> {
        match &mut self.state {
            LoadState::Ready(pb) => Some(pb),
            _ => None,
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        let Some(pb) = self.playback() else { return };
        let rate = pb.replay.tick_rate as f64;
        let step = if ev.keystroke.modifiers.shift {
            30.0
        } else {
            5.0
        } * rate;
        match ev.keystroke.key.as_str() {
            "space" => {
                pb.playing = !pb.playing;
                pb.last_frame = None;
            }
            "left" => pb.seek_tick(pb.cur_tick - step),
            "right" => pb.seek_tick(pb.cur_tick + step),
            "up" => pb.speed_idx = (pb.speed_idx + 1).min(SPEEDS.len() - 1),
            "down" => pb.speed_idx = pb.speed_idx.saturating_sub(1),
            "[" => pb.jump_round(-1),
            "]" => pb.jump_round(1),
            _ => return,
        }
        cx.notify();
    }
}

fn team_color(team: Team) -> Hsla {
    match team {
        Team::T => rgb(0xeab308).into(),
        Team::Ct => rgb(0x3b82f6).into(),
        Team::Other => rgb(0x9ca3af).into(),
    }
}

fn fmt_time(seconds: f32) -> String {
    let s = seconds.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

fn button(label: impl Into<SharedString>, active: bool) -> gpui::Stateful<gpui::Div> {
    let label: SharedString = label.into();
    div()
        .id(label.clone())
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .bg(if active { rgb(0x2563eb) } else { rgb(0x27272a) })
        .hover(|s| s.bg(rgb(0x3f3f46)))
        .child(label)
}

impl Render for RadarApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if std::env::var_os("RADAR_DEBUG").is_some() {
            static FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            let n = FRAMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if n % 60 == 0 {
                eprintln!("render #{n}");
            }
        }
        let root = div()
            .key_context("RadarApp")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _, cx| this.on_key(ev, cx)))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(0x09090b))
            .text_color(rgb(0xe4e4e7))
            .text_sm();

        let pb = match &mut self.state {
            LoadState::Ready(pb) => pb,
            other => {
                let msg = match other {
                    LoadState::Empty => "Open a CS2 .dem to begin.".to_string(),
                    LoadState::Loading(p, t) => {
                        window.request_animation_frame(); // keep the timer ticking
                        format!(
                            "Parsing {} … {:.1}s",
                            p.file_name().unwrap_or_default().to_string_lossy(),
                            t.elapsed().as_secs_f32()
                        )
                    }
                    LoadState::Failed(e) => format!("Failed: {e}"),
                    LoadState::Ready(_) => unreachable!(),
                };
                return root.child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .items_center()
                        .justify_center()
                        .child(msg)
                        .child(
                            button("Open demo…", false)
                                .on_click(cx.listener(|this, _, _, cx| this.open_dialog(cx))),
                        ),
                );
            }
        };

        // Advance playback using wall-clock time, then ask for another frame.
        let now = Instant::now();
        if pb.playing && !pb.scrubbing {
            if let Some(prev) = pb.last_frame {
                let dt = now.duration_since(prev).as_secs_f64();
                let rate = pb.replay.tick_rate as f64 * SPEEDS[pb.speed_idx] as f64;
                pb.seek_tick(pb.cur_tick + dt * rate);
                if pb.cur_tick as i32 >= pb.last_tick() {
                    pb.playing = false;
                }
            }
            pb.last_frame = Some(now);
            window.request_animation_frame();
        } else {
            pb.last_frame = None;
        }

        let replay = pb.replay.clone();
        let idx = pb.idx();
        let tick = replay.ticks.get(idx).copied().unwrap_or(0);
        let frame: Vec<_> = replay.frames.get(idx).cloned().unwrap_or_default();
        let round = pb.round_at(tick);
        let cur_round = replay.rounds.get(round.wrapping_sub(1));
        let round_start = cur_round.map(|r| r.start_tick);
        let round_clock = match cur_round {
            None => "warmup".into(),
            Some(r) if tick < r.live_tick => {
                format!(
                    "freeze {}",
                    fmt_time((r.live_tick - tick) as f32 / replay.tick_rate)
                )
            }
            Some(r) => fmt_time((tick - r.live_tick) as f32 / replay.tick_rate),
        };
        let playing = pb.playing;
        let speed = SPEEDS[pb.speed_idx];
        let transform = pb.transform;
        let radar_image = pb.radar_image.clone();
        let (first, last) = (pb.first_tick(), pb.last_tick());

        // Kills in this round up to now: X markers on the radar + kill feed.
        let round_kills: Vec<_> = replay
            .kills
            .iter()
            .filter(|k| k.tick <= tick && round_start.is_some_and(|s| k.tick >= s))
            .cloned()
            .collect();

        let vp = window.viewport_size();
        let sidebar_w = 260.0;
        let side = (f32::from(vp.width) - sidebar_w - 24.0)
            .min(f32::from(vp.height) - 110.0)
            .max(200.0);

        let view = cx.entity();

        // --- top bar ---------------------------------------------------------
        let mut speeds = div().flex().gap_1();
        for (i, s) in SPEEDS.iter().enumerate() {
            speeds = speeds.child(
                button(format!("{s}x"), (s - speed).abs() < f32::EPSILON).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if let Some(pb) = this.playback() {
                            pb.speed_idx = i;
                            cx.notify();
                        }
                    },
                )),
            );
        }
        let top = div()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(rgb(0x27272a))
            .child(
                button("Open…", false).on_click(cx.listener(|this, _, _, cx| this.open_dialog(cx))),
            )
            .child(
                button(if playing { "Pause" } else { "Play" }, playing).on_click(cx.listener(
                    |this, _, _, cx| {
                        if let Some(pb) = this.playback() {
                            pb.playing = !pb.playing;
                            cx.notify();
                        }
                    },
                )),
            )
            .child(
                button("◀ Round", false).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(pb) = this.playback() {
                        pb.jump_round(-1);
                        cx.notify();
                    }
                })),
            )
            .child(
                button("Round ▶", false).on_click(cx.listener(|this, _, _, cx| {
                    if let Some(pb) = this.playback() {
                        pb.jump_round(1);
                        cx.notify();
                    }
                })),
            )
            .child(speeds)
            .child(div().ml_auto().text_color(rgb(0xa1a1aa)).child(format!(
                "{}  ·  round {}  ·  {}  ·  tick {}  ·  parsed in {:.1}s",
                replay.map_name,
                round,
                round_clock,
                tick,
                replay.parse_ms as f32 / 1000.0
            )));

        // --- radar -----------------------------------------------------------
        let players = replay.players.clone();
        let canvas_frame = frame.clone();
        let canvas_players = players.clone();
        let kill_marks: Vec<(f32, f32)> = round_kills.iter().filter_map(|k| k.victim_pos).collect();
        let radar_canvas = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, _, window, cx| {
                let Some(t) = transform else { return };
                let k = f32::from(bounds.size.width) / RADAR_PX;
                let to_screen = |x: f32, y: f32| {
                    let (rx, ry) = t.to_radar(x, y);
                    point(bounds.origin.x + px(rx * k), bounds.origin.y + px(ry * k))
                };
                for (x, y) in &kill_marks {
                    let c = to_screen(*x, *y);
                    let r = px(5.0);
                    let mut b = PathBuilder::stroke(px(2.0));
                    b.move_to(point(c.x - r, c.y - r));
                    b.line_to(point(c.x + r, c.y + r));
                    b.move_to(point(c.x + r, c.y - r));
                    b.line_to(point(c.x - r, c.y + r));
                    if let Ok(path) = b.build() {
                        window.paint_path(path, rgb(0xef4444));
                    }
                }
                let font = window.text_style().font();
                for p in canvas_frame.iter().filter(|p| p.alive) {
                    let c = to_screen(p.x, p.y);
                    let color = team_color(p.team);
                    // view direction
                    let yaw = p.yaw.to_radians();
                    let mut b = PathBuilder::stroke(px(2.0));
                    b.move_to(c);
                    b.line_to(point(
                        c.x + px(16.0 * yaw.cos()),
                        c.y - px(16.0 * yaw.sin()),
                    ));
                    if let Ok(path) = b.build() {
                        window.paint_path(path, color);
                    }
                    let r = px(7.0);
                    window.paint_quad(
                        fill(Bounds::centered_at(c, size(r * 2.0, r * 2.0)), color)
                            .corner_radii(r)
                            .border_widths(px(1.5))
                            .border_color(gpui::black()),
                    );
                    let name: SharedString = canvas_players[p.player as usize].name.clone().into();
                    let run = TextRun {
                        len: name.len(),
                        font: font.clone(),
                        color: gpui::white(),
                        background_color: Some(gpui::black().opacity(0.55)),
                        underline: None,
                        strikethrough: None,
                    };
                    let line = window
                        .text_system()
                        .shape_line(name, px(11.0), &[run], None);
                    let origin = point(c.x - line.width / 2.0, c.y - px(22.0));
                    line.paint(origin, px(13.0), window, cx).ok();
                }
            },
        )
        .absolute()
        .size_full();

        let radar = div()
            .relative()
            .flex_none()
            .w(px(side))
            .h(px(side))
            .bg(rgb(0x18181b))
            .when_some(radar_image, |d, path| {
                d.child(img(path).absolute().size_full())
            })
            .when(transform.is_none(), |d| {
                d.child(format!("No radar data for {}", replay.map_name))
            })
            .child(radar_canvas);

        // --- sidebar: players + kill feed ------------------------------------
        let mut roster = div().flex().flex_col().gap_1();
        let mut sorted = frame.clone();
        sorted.sort_by_key(|p| (p.team as u8, p.player));
        for p in &sorted {
            let name = players[p.player as usize].name.clone();
            let hp = if p.alive { p.health.clamp(0, 100) } else { 0 };
            roster = roster.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_color(if p.alive {
                                team_color(p.team)
                            } else {
                                rgb(0x52525b).into()
                            })
                            .child(name)
                            .child(hp.to_string()),
                    )
                    .child(
                        div().h(px(3.0)).w_full().bg(rgb(0x27272a)).child(
                            div()
                                .h_full()
                                .w(px(sidebar_w * hp as f32 / 100.0))
                                .bg(team_color(p.team)),
                        ),
                    ),
            );
        }
        let mut feed = div().flex().flex_col().gap_1().text_xs();
        for k in round_kills.iter().rev().take(8) {
            feed = feed.child(format!("{} ✕ {}  [{}]", k.attacker, k.victim, k.weapon));
        }
        let sidebar = div()
            .w(px(sidebar_w))
            .flex()
            .flex_col()
            .gap_4()
            .child(roster)
            .child(
                div()
                    .text_color(rgb(0xa1a1aa))
                    .child("Kill feed (this round)"),
            )
            .child(feed);

        // --- scrub bar -------------------------------------------------------
        let rounds: Vec<i32> = replay.rounds.iter().map(|r| r.start_tick).collect();
        let span = (last - first).max(1) as f32;
        let progress = (tick - first) as f32 / span;
        let scrub = canvas(
            |_, _, _| {},
            move |bounds: Bounds<Pixels>, _, window, _cx| {
                let w = f32::from(bounds.size.width);
                let mid = bounds.origin.y + bounds.size.height / 2.0;
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.origin.x, mid - px(3.0)),
                            size(bounds.size.width, px(6.0)),
                        ),
                        rgb(0x27272a),
                    )
                    .corner_radii(px(3.0)),
                );
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(bounds.origin.x, mid - px(3.0)),
                            size(px(w * progress), px(6.0)),
                        ),
                        rgb(0x2563eb),
                    )
                    .corner_radii(px(3.0)),
                );
                for r in &rounds {
                    let x = bounds.origin.x + px(w * (r - first) as f32 / span);
                    window.paint_quad(fill(
                        Bounds::new(point(x, mid - px(8.0)), size(px(1.0), px(16.0))),
                        rgb(0x71717a),
                    ));
                }
                let knob = point(bounds.origin.x + px(w * progress), mid);
                window.paint_quad(
                    fill(
                        Bounds::centered_at(knob, size(px(14.0), px(14.0))),
                        gpui::white(),
                    )
                    .corner_radii(px(7.0)),
                );

                // Hit-testing is done by hand: canvas has no built-in input handling.
                let frac = move |x: Pixels| f32::from(x - bounds.origin.x) / w;
                let v = view.clone();
                window.on_mouse_event(move |ev: &MouseDownEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble
                        && ev.button == MouseButton::Left
                        && bounds.contains(&ev.position)
                    {
                        v.update(cx, |this, cx| {
                            if let Some(pb) = this.playback() {
                                pb.scrubbing = true;
                                pb.seek_fraction(frac(ev.position.x));
                                cx.notify();
                            }
                        });
                    }
                });
                let v = view.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble
                        && ev.pressed_button == Some(MouseButton::Left)
                    {
                        v.update(cx, |this, cx| {
                            if let Some(pb) = this.playback()
                                && pb.scrubbing
                            {
                                pb.seek_fraction(frac(ev.position.x));
                                cx.notify();
                            }
                        });
                    }
                });
                let v = view.clone();
                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Bubble {
                        v.update(cx, |this, _| {
                            if let Some(pb) = this.playback() {
                                pb.scrubbing = false;
                            }
                        });
                    }
                });
            },
        )
        .h(px(28.0))
        .w_full()
        .cursor_pointer();

        root.child(top)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .gap_3()
                    .p_3()
                    .child(radar)
                    .child(sidebar),
            )
            .child(div().px_3().pb_3().child(scrub))
    }
}

fn main() {
    env_logger::init();
    let mut args = std::env::args().skip(1);
    let mut demo_path: Option<PathBuf> = None;
    let mut start_tick = None;
    let mut autoplay = false;
    let mut start_speed = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tick" => start_tick = args.next().and_then(|v| v.parse().ok()),
            "--play" => autoplay = true,
            "--speed" => start_speed = args.next().and_then(|v| v.parse().ok()),
            "--parse-only" => {
                let path = PathBuf::from(args.next().expect("--parse-only <demo>"));
                let r = demo::load(&path).expect("parse");
                println!(
                    "{}: {} ticks, {} players, {} rounds, {} kills, tick rate {}, parsed in {} ms",
                    r.map_name,
                    r.ticks.len(),
                    r.players.len(),
                    r.rounds.len(),
                    r.kills.len(),
                    r.tick_rate,
                    r.parse_ms
                );
                return;
            }
            _ => demo_path = Some(PathBuf::from(a)),
        }
    }
    let assets = std::env::var_os("RADAR_ASSETS")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets"));

    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.0), px(900.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(gpui::TitlebarOptions {
                    title: Some("CS2 radar (GPUI spike)".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus);
                    let mut app = RadarApp {
                        state: LoadState::Empty,
                        assets,
                        focus,
                        start_tick,
                        autoplay,
                        start_speed,
                    };
                    if let Some(p) = demo_path {
                        app.load(p, cx);
                    }
                    app
                })
            },
        )
        .unwrap();
        cx.activate(true);
    });
}
