//! Our own thin layer over demoparser2's Rust core (`parser` crate).
//!
//! The parser hands back a column store keyed by prop id. We turn that into a
//! replay-friendly shape: one frame per tick, each frame holding the state of
//! every player we know about.

use std::{collections::BTreeMap, fs::File, path::Path, time::Instant};

use ahash::AHashMap;
use anyhow::{Context as _, Result, anyhow};
use demoparser::{
    first_pass::parser_settings::{ParserInputs, rm_user_friendly_names},
    parse_demo::{Parser, ParsingMode},
    second_pass::{
        parser_settings::create_huffman_lookup_table,
        variants::{PropColumn, VarVec, Variant},
    },
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Team {
    T,
    Ct,
    Other,
}

#[allow(dead_code)] // steamid unused in the spike
#[derive(Debug, Clone)]
pub struct PlayerInfo {
    pub name: String,
    pub steamid: u64,
}

#[allow(dead_code)] // z unused in the spike (no multi-level maps yet)
#[derive(Debug, Clone, Copy)]
pub struct PlayerState {
    /// Index into `Replay::players`.
    pub player: u16,
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub health: i32,
    pub alive: bool,
    pub team: Team,
}

#[derive(Debug, Clone)]
pub struct Kill {
    pub tick: i32,
    pub attacker: String,
    pub victim: String,
    pub weapon: String,
    pub victim_pos: Option<(f32, f32)>,
}

#[derive(Debug, Clone)]
pub struct Round {
    /// Tick of `round_start` (freeze time begins).
    pub start_tick: i32,
    /// Tick when freeze time ended (round goes live).
    pub live_tick: i32,
}

pub struct Replay {
    pub map_name: String,
    pub tick_rate: f32,
    pub players: Vec<PlayerInfo>,
    /// Sorted, unique ticks that have player data.
    pub ticks: Vec<i32>,
    /// `frames[i]` is every player's state at `ticks[i]`.
    pub frames: Vec<Vec<PlayerState>>,
    pub kills: Vec<Kill>,
    pub rounds: Vec<Round>,
    pub parse_ms: u128,
}

impl Replay {
    pub fn tick_index_for(&self, tick: i32) -> usize {
        match self.ticks.binary_search(&tick) {
            Ok(i) => i,
            Err(i) => i.min(self.ticks.len().saturating_sub(1)),
        }
    }
}

const PLAYER_PROPS: &[&str] = &["X", "Y", "Z", "yaw", "health", "is_alive", "team_num"];
const EVENTS: &[&str] = &["round_start", "round_freeze_end", "player_death"];

pub fn load(path: &Path) -> Result<Replay> {
    let started = Instant::now();
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    // Safety: the demo file is opened read-only and not expected to change while we parse.
    let mmap = unsafe { memmap2::Mmap::map(&file)? };

    let friendly: Vec<String> = PLAYER_PROPS.iter().map(|s| s.to_string()).collect();
    let real = rm_user_friendly_names(&friendly).map_err(|e| anyhow!("{e}"))?;
    let mut real_name_to_og_name = AHashMap::default();
    for (r, f) in real.iter().zip(&friendly) {
        real_name_to_og_name.insert(r.clone(), f.clone());
    }

    // demoparser stops collecting per-tick props when any events are wanted
    // (collect_data.rs), so ticks and events need two passes. Run them in parallel.
    let huf = create_huffman_lookup_table();
    let settings = |props: Vec<String>, events: Vec<String>, names| ParserInputs {
        real_name_to_og_name: names,
        wanted_players: vec![],
        wanted_player_props: props,
        wanted_other_props: vec![],
        wanted_prop_states: AHashMap::default(),
        wanted_ticks: vec![],
        wanted_events: events,
        parse_ents: true,
        parse_projectiles: false,
        parse_grenades: false,
        parse_weapons: false,
        vector_props_as_lists: false,
        only_header: false,
        only_convars: false,
        huffman_lookup_table: &huf,
        order_by_steamid: false,
        list_props: false,
        fallback_bytes: None,
    };
    let tick_settings = settings(real, vec![], real_name_to_og_name);
    let event_settings = settings(
        vec![],
        EVENTS.iter().map(|s| s.to_string()).collect(),
        AHashMap::default(),
    );
    let (out, events_out) = std::thread::scope(|s| {
        let ev = s.spawn(|| Parser::new(event_settings, ParsingMode::Normal).parse_demo(&mmap));
        let ticks = Parser::new(tick_settings, ParsingMode::Normal).parse_demo(&mmap);
        (ticks, ev.join().expect("event parser thread panicked"))
    });
    let out = out.map_err(|e| anyhow!("tick parse failed: {e}"))?;
    let events_out = events_out.map_err(|e| anyhow!("event parse failed: {e}"))?;

    let header = events_out
        .header
        .clone()
        .or(out.header.clone())
        .unwrap_or_default();
    if std::env::var_os("RADAR_DEBUG").is_some() {
        eprintln!(
            "debug: df={} prop_infos={} events={} header={:?}",
            out.df.len(),
            out.prop_controller.prop_infos.len(),
            out.game_events.len(),
            header
        );
    }
    let map_name = header.get("map_name").cloned().unwrap_or_default();

    // Column lookup by friendly name ("tick", "steamid", "name" come for free).
    let mut cols: AHashMap<&str, &PropColumn> = AHashMap::default();
    for info in &out.prop_controller.prop_infos {
        if let Some(col) = out.df.get(&info.id) {
            cols.insert(info.prop_friendly_name.as_str(), col);
        }
    }
    let col = |name: &str| -> Result<&VarVec> {
        cols.get(name).and_then(|c| c.data.as_ref()).ok_or_else(|| {
            anyhow!(
                "column {name} missing; have {:?}",
                cols.keys().collect::<Vec<_>>()
            )
        })
    };

    let ticks = as_i32(col("tick")?)?;
    let steamids = as_u64(col("steamid")?)?;
    let names = as_string(col("name")?);
    let xs = as_f32(col("X")?)?;
    let ys = as_f32(col("Y")?)?;
    let zs = as_f32(col("Z")?)?;
    let yaws = as_f32(col("yaw")?)?;
    let healths = as_i32(col("health")?)?;
    let alive = as_bool(col("is_alive")?)?;
    let teams = as_i32(col("team_num")?)?;

    let mut players: Vec<PlayerInfo> = vec![];
    let mut player_idx: AHashMap<u64, u16> = AHashMap::default();
    let mut by_tick: BTreeMap<i32, Vec<PlayerState>> = BTreeMap::new();
    for row in 0..ticks.len() {
        let (Some(tick), Some(sid), Some(x), Some(y)) =
            (ticks[row], steamids[row], xs[row], ys[row])
        else {
            continue;
        };
        let team = match teams[row] {
            Some(2) => Team::T,
            Some(3) => Team::Ct,
            _ => Team::Other,
        };
        if team == Team::Other || sid == 0 {
            continue; // spectators, GOTV, bots without ids
        }
        let idx = *player_idx.entry(sid).or_insert_with(|| {
            players.push(PlayerInfo {
                name: names
                    .get(row)
                    .cloned()
                    .flatten()
                    .unwrap_or_else(|| sid.to_string()),
                steamid: sid,
            });
            (players.len() - 1) as u16
        });
        by_tick.entry(tick).or_default().push(PlayerState {
            player: idx,
            x,
            y,
            z: zs[row].unwrap_or(0.0),
            yaw: yaws[row].unwrap_or(0.0),
            health: healths[row].unwrap_or(0),
            alive: alive[row].unwrap_or(false),
            team,
        });
    }
    let (ticks, frames): (Vec<_>, Vec<_>) = by_tick.into_iter().unzip();

    let mut kills = vec![];
    let mut rounds = vec![];
    let mut last_round_start = None;
    let mut events: Vec<_> = events_out.game_events.iter().collect();
    events.sort_by_key(|e| e.tick);
    for ev in events {
        let field = |n: &str| {
            ev.fields
                .iter()
                .find(|f| f.name == n)
                .and_then(|f| f.data.clone())
        };
        match ev.name.as_str() {
            "round_start" => last_round_start = Some(ev.tick),
            "round_freeze_end" => rounds.push(Round {
                start_tick: last_round_start.take().unwrap_or(ev.tick),
                live_tick: ev.tick,
            }),
            "player_death" => {
                let s = |n: &str| match field(n) {
                    Some(Variant::String(s)) => s,
                    _ => String::new(),
                };
                kills.push(Kill {
                    tick: ev.tick,
                    attacker: s("attacker_name"),
                    victim: s("user_name"),
                    weapon: s("weapon"),
                    victim_pos: None,
                });
            }
            _ => {}
        }
    }
    kills.sort_by_key(|k| k.tick);
    // Fill in where each victim died from the position stream.
    for k in &mut kills {
        let i = match ticks.binary_search(&k.tick) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        if let Some(frame) = frames.get(i) {
            k.victim_pos = frame
                .iter()
                .find(|p| players[p.player as usize].name == k.victim)
                .map(|p| (p.x, p.y));
        }
    }

    let tick_rate = header
        .get("playback_ticks")
        .zip(header.get("playback_time"))
        .and_then(|(t, s)| Some(t.parse::<f32>().ok()? / s.parse::<f32>().ok()?))
        .filter(|r| r.is_finite() && *r > 0.0)
        .unwrap_or(64.0);

    Ok(Replay {
        map_name,
        tick_rate,
        players,
        ticks,
        frames,
        kills,
        rounds,
        parse_ms: started.elapsed().as_millis(),
    })
}

fn as_f32(v: &VarVec) -> Result<&Vec<Option<f32>>> {
    match v {
        VarVec::F32(v) => Ok(v),
        other => Err(anyhow!("expected f32 column, got {}", kind(other))),
    }
}
fn as_i32(v: &VarVec) -> Result<Vec<Option<i32>>> {
    match v {
        VarVec::I32(v) => Ok(v.clone()),
        VarVec::U32(v) => Ok(v.iter().map(|x| x.map(|x| x as i32)).collect()),
        other => Err(anyhow!("expected i32 column, got {}", kind(other))),
    }
}
fn as_u64(v: &VarVec) -> Result<&Vec<Option<u64>>> {
    match v {
        VarVec::U64(v) => Ok(v),
        other => Err(anyhow!("expected u64 column, got {}", kind(other))),
    }
}
fn as_bool(v: &VarVec) -> Result<&Vec<Option<bool>>> {
    match v {
        VarVec::Bool(v) => Ok(v),
        other => Err(anyhow!("expected bool column, got {}", kind(other))),
    }
}
fn as_string(v: &VarVec) -> Vec<Option<String>> {
    match v {
        VarVec::String(v) => v.clone(),
        VarVec::StrDict(d) => d.iter().map(|s| s.map(str::to_owned)).collect(),
        _ => vec![],
    }
}
fn kind(v: &VarVec) -> &'static str {
    match v {
        VarVec::U32(_) => "u32",
        VarVec::Bool(_) => "bool",
        VarVec::U64(_) => "u64",
        VarVec::F32(_) => "f32",
        VarVec::I32(_) => "i32",
        VarVec::String(_) | VarVec::StrDict(_) => "string",
        _ => "other",
    }
}

/// World-to-radar transform (Valve overview format: pos_x/pos_y is the world
/// coordinate of the radar's top-left corner, scale is world units per pixel).
#[derive(Debug, Clone, Copy, serde::Deserialize)]
pub struct MapTransform {
    pub pos_x: f32,
    pub pos_y: f32,
    pub scale: f32,
}

impl MapTransform {
    /// World (x, y) to radar-image pixel coordinates (0..1024 for CS2 radars).
    pub fn to_radar(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.pos_x) / self.scale, (self.pos_y - y) / self.scale)
    }
}

pub fn load_map_transform(map_data_json: &Path, map: &str) -> Result<MapTransform> {
    let text = std::fs::read_to_string(map_data_json)?;
    let all: std::collections::HashMap<String, MapTransform> = serde_json::from_str(&text)?;
    all.get(map)
        .copied()
        .ok_or_else(|| anyhow!("no radar transform for {map}"))
}
