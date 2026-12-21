//! The flag under review, shown on the map: the players in it stand out,
//! the map zooms to where it happened, what the rule measured is drawn,
//! and the moment plays again until the user moves on.

use crate::constants::TICKS_PER_SECOND;
use crate::decoded::Presence;
use crate::facts::{KillFact, RoundFact, RoundTicks};
use crate::finding::{EvidenceKind, Finding, Measure};
use crate::maps::{MapProjection, radar_pos};
use crate::review::flag_start;
use crate::scene::{DotMark, RadarBox, RadarPos, ScreenPos, SpotMarks, ViewTransform};
use crate::types::{PlayerSlot, Tick};

/// How long the moment plays on after the flag before it starts again.
const TAIL_SECONDS: f64 = 1.5;
/// Every how many ticks the players' paths are sampled to frame them.
const FRAME_SAMPLE_TICKS: usize = 8;
/// The least of the map a zoomed view shows, in radar pixels, so a fight
/// in one corner still shows the corner around it.
const LEAST_FOCUS_SIDE: f32 = 280.0;
/// Room around the players' paths, in radar pixels.
const FOCUS_MARGIN: f32 = 60.0;

/// One flag, as the map shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Spotlight {
    pub round: u16,
    /// Whom the flag is about.
    pub player: PlayerSlot,
    /// The others the flag names: the killer, the target, the flasher.
    pub others: Vec<PlayerSlot>,
    /// The moment plays from here, which is where the replay goes for it.
    pub from: Tick,
    /// To here, a little after the flag.
    pub until: Tick,
    /// The distance the rule held the nearest teammate to, in game units.
    pub teammate_limit: Option<f32>,
    /// The rule measured how far the nearest teammate stood.
    pub shows_teammate: bool,
}

pub fn spotlight(finding: &Finding, kills: &[KillFact], rounds: &[RoundFact]) -> Spotlight {
    let teammate = finding
        .evidence
        .iter()
        .find(|evidence| evidence.what == EvidenceKind::NearestTeammate);
    let teammate_limit = teammate
        .and_then(|evidence| evidence.limit.as_ref())
        .and_then(|limit| {
            if let Measure::Units(units) = limit {
                Some(*units as f32)
            } else {
                None
            }
        });
    let tail = (TAIL_SECONDS * TICKS_PER_SECOND) as i32;
    Spotlight {
        round: finding.round,
        player: finding.player,
        others: others_in(finding, kills),
        from: flag_start(finding, rounds),
        until: Tick(finding.tick.0 + tail),
        teammate_limit,
        shows_teammate: teammate.is_some(),
    }
}

/// The players a flag names, and whoever killed its player at its moment.
fn others_in(finding: &Finding, kills: &[KillFact]) -> Vec<PlayerSlot> {
    let named = finding.evidence.iter().filter_map(|evidence| {
        if let Measure::Player(slot) = evidence.value {
            Some(slot)
        } else {
            None
        }
    });
    let killer = kills
        .iter()
        .find(|kill| {
            kill.round == finding.round
                && kill.victim == finding.player
                && kill.tick == finding.tick
        })
        .and_then(|kill| kill.attacker);
    let mut others: Vec<PlayerSlot> = named.chain(killer).collect();
    others.retain(|slot| *slot != finding.player);
    others.sort_unstable();
    others.dedup();
    others
}

impl Spotlight {
    /// The flag's player first, then the others.
    pub fn involved(&self) -> Vec<PlayerSlot> {
        std::iter::once(self.player)
            .chain(self.others.iter().copied())
            .collect()
    }

    /// Whether the replay, at this round and moment, is inside it.
    pub fn holds(&self, round: u16, tick: f64) -> bool {
        round == self.round && tick >= f64::from(self.from.0) && tick <= f64::from(self.until.0)
    }

    /// Whether a replay that moved from one moment to another in this
    /// round just played past its end, and should go back to its start.
    pub fn played_past(&self, round: u16, (before, after): (f64, f64)) -> bool {
        let end = f64::from(self.until.0);
        round == self.round && before >= f64::from(self.from.0) && before <= end && after > end
    }
}

/// The part of the map the players in the moment move through, with room
/// around it. `None` while the round's ticks are another round's.
pub fn spot_box(
    spot: &Spotlight,
    ticks: &RoundTicks,
    projection: &MapProjection,
) -> Option<RadarBox> {
    if ticks.round != spot.round {
        return None;
    }
    let moments = (spot.from.0..=spot.until.0).step_by(FRAME_SAMPLE_TICKS);
    let mut points = Vec::new();
    for slot in spot.involved() {
        for tick in moments.clone() {
            let Some(row) = ticks.row(slot, Tick(tick)) else {
                continue;
            };
            if ticks.presence[row] != Presence::Absent {
                points.push(radar_pos(ticks.x[row], ticks.y[row], projection));
            }
        }
    }
    let first = *points.first()?;
    let (mut min, mut max) = (first, first);
    for point in &points {
        min = RadarPos {
            x: min.x.min(point.x),
            y: min.y.min(point.y),
        };
        max = RadarPos {
            x: max.x.max(point.x),
            y: max.y.max(point.y),
        };
    }
    Some(grown(RadarBox { min, max }))
}

/// A box with its margin, and at least the least side.
fn grown(found: RadarBox) -> RadarBox {
    let side = (found.max.x - found.min.x)
        .max(found.max.y - found.min.y)
        .max(LEAST_FOCUS_SIDE - 2.0 * FOCUS_MARGIN);
    let half = side / 2.0 + FOCUS_MARGIN;
    let center = RadarPos {
        x: (found.min.x + found.max.x) / 2.0,
        y: (found.min.y + found.max.y) / 2.0,
    };
    RadarBox {
        min: RadarPos {
            x: center.x - half,
            y: center.y - half,
        },
        max: RadarPos {
            x: center.x + half,
            y: center.y + half,
        },
    }
}

/// How the map lies on screen this frame: what turns game units into
/// panel pixels.
#[derive(Clone, Copy, Debug)]
pub struct SpotView<'a> {
    pub view: &'a ViewTransform,
    pub projection: &'a MapProjection,
}

/// What to draw over this frame's dots for the moment: lines from the
/// enemies in it to the player, the rule's ring and the nearest teammate.
pub fn spot_marks(spot: &Spotlight, dots: &[DotMark], on: SpotView<'_>) -> SpotMarks {
    let SpotView { view, projection } = on;
    let involved = spot.involved();
    let mut marks = SpotMarks {
        involved: involved.clone(),
        ..SpotMarks::default()
    };
    let Some(player) = dots.iter().find(|dot| dot.slot == spot.player) else {
        return marks;
    };
    let living = |dot: &&DotMark| dot.alive;
    marks.lines = dots
        .iter()
        .filter(living)
        .filter(|dot| involved.contains(&dot.slot) && dot.side != player.side)
        .map(|enemy| (enemy.center, player.center))
        .collect();
    let pixels_per_unit = view.scale / projection.units_per_pixel;
    if !spot.shows_teammate || !player.alive {
        return marks;
    }
    marks.ring = spot
        .teammate_limit
        .map(|limit| (player.center, limit * pixels_per_unit));
    let distance = |dot: &DotMark| distance(dot.center, player.center);
    let nearest = dots
        .iter()
        .filter(living)
        .filter(|dot| dot.slot != spot.player && dot.side == player.side)
        .min_by(|one, other| distance(one).total_cmp(&distance(other)));
    marks.teammate = nearest.map(|mate| {
        let units = distance(mate) / pixels_per_unit;
        (player.center, mate.center, units)
    });
    marks
}

fn distance(one: ScreenPos, other: ScreenPos) -> f32 {
    (one.x - other.x).hypot(one.y - other.y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::{Evidence, Flag};
    use crate::types::Side;

    fn finding() -> Finding {
        Finding {
            flag: Flag::UntradedDeathTeammateClose,
            player: PlayerSlot(2),
            round: 4,
            event: 0,
            tick: Tick(1_000),
            severity: 1.0,
            evidence: vec![
                Evidence {
                    what: EvidenceKind::Killer,
                    value: Measure::Player(PlayerSlot(7)),
                    limit: None,
                },
                Evidence {
                    what: EvidenceKind::NearestTeammate,
                    value: Measure::Units(475),
                    limit: Some(Measure::Units(750)),
                },
            ],
        }
    }

    fn dot(slot: u8, side: Side, x: f32) -> DotMark {
        DotMark {
            slot: PlayerSlot(slot),
            center: ScreenPos { x, y: 0.0 },
            radius: 5.0,
            side,
            alive: true,
            facing: ScreenPos { x: 1.0, y: 0.0 },
        }
    }

    #[test]
    fn the_spotlight_names_the_killer_and_the_rules_limit() {
        let spot = spotlight(&finding(), &[], &[]);
        assert_eq!(spot.involved(), vec![PlayerSlot(2), PlayerSlot(7)]);
        assert_eq!(spot.teammate_limit, Some(750.0));
        assert!(spot.holds(4, 1_000.0));
        assert!(!spot.holds(5, 1_000.0));
        assert!(spot.played_past(4, (1_090.0, 1_100.0)));
        assert!(!spot.played_past(4, (1_100.0, 1_110.0)));
    }

    #[test]
    fn marks_measure_the_nearest_teammate_in_game_units() {
        let spot = spotlight(&finding(), &[], &[]);
        let view = ViewTransform {
            scale: 1.0,
            shift: ScreenPos::default(),
        };
        let projection = MapProjection {
            left: 0.0,
            top: 0.0,
            units_per_pixel: 5.0,
        };
        let dots = [
            dot(2, Side::T, 0.0),
            dot(3, Side::T, 40.0),
            dot(4, Side::T, 90.0),
            dot(7, Side::Ct, 200.0),
            dot(8, Side::Ct, 300.0),
        ];
        let on = SpotView {
            view: &view,
            projection: &projection,
        };
        let marks = spot_marks(&spot, &dots, on);
        assert_eq!(marks.lines.len(), 1, "only the killer, not every enemy");
        let (_, _, units) = marks.teammate.expect("a teammate");
        assert!((units - 200.0).abs() < 0.01);
        let (_, radius) = marks.ring.expect("a ring");
        assert!((radius - 150.0).abs() < 0.01);
    }

    #[test]
    fn a_zoomed_view_frames_the_box_and_never_shrinks_the_map() {
        let panel = crate::scene::PanelSize {
            width: 1000.0,
            height: 1000.0,
        };
        let small = RadarBox {
            min: RadarPos { x: 400.0, y: 400.0 },
            max: RadarPos { x: 500.0, y: 500.0 },
        };
        let view = crate::scene::view_focusing(panel, small, 2.5);
        let fitted = crate::scene::view_fitting(panel);
        assert!(
            (view.scale - fitted.scale * 2.5).abs() < 1e-4,
            "capped zoom"
        );
        let center = crate::scene::screen_pos(RadarPos { x: 450.0, y: 450.0 }, &view);
        assert!((center.x - 500.0).abs() < 1e-3 && (center.y - 500.0).abs() < 1e-3);
    }
}
