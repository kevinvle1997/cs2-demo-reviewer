use std::time::Duration;

use crate::types::Bytes;

/// Refuses a file before any parsing. Real match demos run to a few hundred
/// megabytes, so two gigabytes leaves room for long overtime and still stops a
/// file that could exhaust the worker's memory.
pub(crate) const DEMO_SIZE_CAP: Bytes = Bytes(2 * Bytes::GIGABYTE);

/// The memory one parse worker may use at its peak. A worker starts only
/// while free memory has room for this much.
pub(crate) const WORKER_MEMORY_CAP: Bytes = Bytes(3 * Bytes::GIGABYTE / 2);

/// Open matches beyond the first are cached in at most this share of free
/// memory, so the cache gives way before a worker or the game is squeezed.
pub(crate) const CACHE_SHARE_OF_FREE_MEMORY: u64 = 4;

/// While the app is in use, workers get one core in this many.
pub(crate) const CORE_SHARE_IN_USE: u16 = 2;

/// When the app is idle, workers leave this many cores to everything else.
pub(crate) const CORES_KEPT_FREE_WHEN_IDLE: u16 = 1;

/// The UI thread may spend this share of one refresh interval on a frame.
pub(crate) const FRAME_BUDGET_SHARE_OF_REFRESH: u32 = 2;

/// Frames remembered for a reading: 2.5 s at 240 Hz and 10 s at 60 Hz, long
/// enough for a steady 99th percentile and short enough to follow a change.
pub(crate) const FRAMES_REMEMBERED: usize = 600;

/// The frame-time check ignores its first frames: opening the window, loading
/// fonts and building the first layout are not what a replay frame costs.
pub(crate) const CHECK_SETTLE: Duration = Duration::from_secs(2);

/// Long enough for several thousand frames at any refresh rate, so the 99th
/// percentile is not one unlucky frame.
pub(crate) const CHECK_EVERY_REFRESH: Duration = Duration::from_secs(20);

/// The fallback rate only needs to show that it holds.
pub(crate) const CHECK_EVERY_SECOND_REFRESH: Duration = Duration::from_secs(10);

/// 30 seconds at 500 Hz. A caller that never stops cannot grow the check
/// past this.
pub(crate) const CHECK_FRAMES_KEPT: usize = 15_000;

/// A frame counts as late when its gap is this many halves of the gap the
/// redraw rate asks for: one and a half refreshes, halfway to a missed one.
pub(crate) const LATE_GAP_HALVES: u32 = 3;

/// The check passes only if at most this share of a phase's frames, in
/// percent, came late: the same 1 in 100 the frame cost is judged at.
pub(crate) const LATE_FRAMES_ALLOWED_PERCENT: u32 = 1;

/// Radar images are square, this many pixels a side.
pub(crate) const RADAR_IMAGE_SIDE: f32 = 1024.0;

/// A player dot's radius in pixels of the radar image.
pub(crate) const PLAYER_DOT_RADIUS: f32 = 9.0;

/// Ten players, five a side.
pub(crate) const TEST_SCENE_DOTS: usize = 10;

/// No Source 2 map reaches past this many units from its origin, so a
/// coordinate beyond it is a decoding error and never a place.
pub(crate) const WORLD_LIMIT: f32 = 32_768.0;

/// Competitive CS2 is five a side. A sixth account on one team means the
/// roster was read wrong.
pub(crate) const TEAM_SIZE_LIMIT: usize = 5;

/// Bumped when a stored table changes in a way an older reader cannot
/// follow. Columns may be added within a version.
pub(crate) const SCHEMA_VERSION: u32 = 4;

/// A worker that prints nothing for this long is stopped. The slowest stage
/// of the largest demo measured took 13 s on four cores, so five minutes of
/// silence is a worker that hangs, even on a slow disk.
pub(crate) const WORKER_QUIET_LIMIT: Duration = Duration::from_secs(300);

/// A job that failed for a passing reason, such as the network, is tried
/// again after each of these in turn, and then left for the user. A minute
/// rides out a blip; an hour, an outage.
pub(crate) const RETRY_AFTER: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(60 * 60),
];
/// A job that failed because something was not ready yet is tried again
/// this often, this many times: ten minutes in all.
pub(crate) const NOT_READY_RETRY_AFTER: Duration = Duration::from_secs(60);
pub(crate) const NOT_READY_TRIES: u32 = 10;
/// A bug may be a fluke of the moment, so it is tried once more, a
/// minute later, before the user is shown it.
pub(crate) const BUG_RETRY_AFTER: Duration = Duration::from_secs(60);

/// CS2 runs and records 64 ticks a second, on every server.
pub(crate) const TICKS_PER_SECOND: f64 = 64.0;

/// A replay enters a round this long before the round goes live: time to
/// see where everyone stands, without the buy time before it.
pub(crate) const ROUND_LEAD_IN: Duration = Duration::from_secs(3);

/// Where radar images come from: the awpy-data release named after the
/// game build its files were taken from, which is also where the overview
/// numbers in `maps.rs` come from. A new map means a newer release here.
pub(crate) const RADAR_ARCHIVE_URL: &str =
    "https://github.com/pnxenopoulos/awpy-data/releases/download/2000952/images.zip";

/// The radar archive is 3 MB and its largest image 0.3 MB. Ten times the
/// archive leaves room for more maps; anything larger is not that archive.
pub(crate) const RADAR_ARCHIVE_LIMIT: Bytes = Bytes(32 * 1024 * 1024);

/// Every player starts a round on 100 health, so a round's first hit on a
/// player can count for no more than that.
pub(crate) const FULL_HEALTH: u16 = 100;

/// A death is traded when the killer dies inside five seconds, the usual
/// window on public stats sites (awpy allows 5.25). In ticks, at 64 a second.
pub(crate) const TRADE_WINDOW_TICKS: i32 = 320;

/// A smoke stands this long. Every one of the 162 smokes that ended in a
/// 23-round professional match lasted exactly this many ticks (22 s).
pub(crate) const SMOKE_LIFE_TICKS: i32 = 1412;

/// A fire burns this long when the demo does not say when it went out:
/// the median of 141 fires in the same match, which is a molotov's 7 s.
pub(crate) const FIRE_LIFE_TICKS: i32 = 449;

/// A decoy's noise, when the demo does not say when it ended. The one
/// decoy in the measured match ran this long (16 s).
pub(crate) const DECOY_LIFE_TICKS: i32 = 1053;

/// A flash or an explosion is over at once. Its mark stays for half a
/// second so that it can be seen at normal speed.
pub(crate) const BURST_TICKS: i32 = 32;

/// How far a smoke reaches from where it landed, in world units.
pub(crate) const SMOKE_RADIUS: f32 = 144.0;

/// A fire spreads unevenly over about this far from where it landed, in
/// world units. The mark is a rough circle, not the fire's true outline.
pub(crate) const FIRE_RADIUS: f32 = 120.0;

/// The size of the mark of a flash or an explosion, in world units. It
/// says where and when, not how far the effect reached.
pub(crate) const BURST_RADIUS: f32 = 90.0;

/// A decoy's mark, in world units: a small thing on the floor.
pub(crate) const DECOY_RADIUS: f32 = 30.0;

/// A grenade in the air, in pixels of the radar image: under half a
/// player's dot.
pub(crate) const GRENADE_DOT_RADIUS: f32 = 4.0;

/// The bomb on the ground, in pixels of the radar image: smaller than a
/// player, larger than a grenade.
pub(crate) const BOMB_MARK_RADIUS: f32 = 7.0;

/// The kill feed shows this many kills, as the game's own does at most.
pub(crate) const KILL_FEED_ROWS: usize = 5;

/// A flash's blinds and an HE grenade's hits are joined to the grenade by
/// their tick. In a 23-round professional match all 290 blinds and all 74
/// HE hits fell on the very tick their grenade went off, so two ticks
/// either way is slack for a demo that records them a moment apart.
pub(crate) const EFFECT_JOIN_TICKS: i32 = 2;

/// A flag in a round the player's team lost counts for half as much
/// again: the same mistake cost more there.
pub(crate) const LOST_ROUND_WEIGHT: f32 = 1.5;

/// Going to a flag starts the replay this long before it, enough to see
/// how the moment came about.
pub(crate) const FLAG_LEAD_IN: Duration = Duration::from_secs(5);

/// Bullets a quarter of a second apart or less are one spray. An AK fires
/// every tenth of a second, and a tap comes slower than four a second.
pub(crate) const SPRAY_GAP_TICKS: i32 = 16;

/// A bullet that missed everyone was meant for the enemy nearest its way
/// if that enemy was within this many degrees of it. Farther off, it was
/// meant for nobody: fired through a smoke, at a sound, or at a wall.
pub(crate) const TARGET_CONE_DEGREES: f32 = 10.0;

/// Two enemies who stop shooting at each other for three seconds are no
/// longer in the same fight: the next bullet starts a new one.
pub(crate) const ENGAGEMENT_GAP_TICKS: i32 = 192;

/// How far back from a fight's first bullet its first sight is looked
/// for: five seconds, longer than anyone holds an enemy in view unshot.
pub(crate) const SEEN_LOOK_BACK_TICKS: i32 = 320;

/// The radar's own check comes and goes. A quarter of a second off it
/// does not count as having lost sight.
pub(crate) const SEEN_GAP_TICKS: i32 = 16;

/// Crosshair placement is read half a second before a fight's first
/// bullet: late enough that the player is already holding their angle,
/// early enough that the flick to the enemy has not begun.
pub(crate) const CROSSHAIR_LEAD_TICKS: i32 = 32;

/// A gun is accurate while the player carrying it moves slower than about
/// a third of the fastest it lets them run. The game's own rule, as players
/// know it: 34% of top speed.
pub(crate) const ACCURATE_SPEED_SHARE: f32 = 0.34;

/// The aim view opens a second before its fight begins, enough to see how
/// the player came into it.
pub(crate) const AIM_VIEW_LEAD_TICKS: i32 = 64;

/// The aim view runs on a quarter of a second past the fight's last
/// bullet or death, so that the end does not sit on the view's edge.
pub(crate) const AIM_VIEW_TAIL_TICKS: i32 = 16;

/// A clip starts three seconds before its duel begins: long enough to see
/// how the player came to the fight, as asked for with clips whose length
/// follows the moment. A setting; this is what it starts at.
pub(crate) const CLIP_BEFORE_DUEL_MILLIS: u32 = 3_000;

/// A clip runs two seconds past the death, enough to see what the killer
/// did next. A setting; this is what it starts at.
pub(crate) const CLIP_AFTER_DEATH_MILLIS: u32 = 2_000;

/// However short the duel, a clip shows at least four seconds before the
/// death: a death with no fight before it still needs its run-up.
pub(crate) const CLIP_LEAST_BEFORE_TICKS: i32 = 256;

/// However long the duel, a clip shows at most twelve seconds before the
/// death. A fight that dragged on is watched in the replay.
pub(crate) const CLIP_MOST_BEFORE_TICKS: i32 = 768;

/// Two moments of one player against one opponent that come within a
/// second of each other are one clip: a clip belongs to a moment, and
/// two flags on one death share its recording.
pub(crate) const CLIP_MERGE_GAP_TICKS: i32 = 64;

/// Clips are recorded at 120 frames a second, so that quarter speed still
/// shows 30. A setting; this is what it starts at.
pub(crate) const CLIP_FRAMES_PER_SECOND: u16 = 120;

/// The recorder jumps to a second before a clip's first frame and lets
/// the game play up to it, so that the jump itself is never in the clip.
pub(crate) const CAPTURE_LEAD_TICKS: i32 = 64;

/// A jump lands a quarter of a second before the first command of a clip
/// is due, so that the command is not skipped by landing on its tick.
pub(crate) const JUMP_MARGIN_TICKS: i32 = 16;

/// The recorder skips ahead only when the next clip is more than three
/// seconds away. Nearer than that, playing on is quicker than a jump.
pub(crate) const WORTH_A_JUMP_TICKS: i32 = 192;

/// Clips are MP4 files: every player on Windows opens them.
pub(crate) const CLIP_FILE_ENDING: &str = "mp4";

/// Starting CS2 and loading a demo takes about a minute on a hard disk
/// and less on any SSD. Three minutes is a game that will not come up.
pub(crate) const GAME_LAUNCH_ALLOWANCE: Duration = Duration::from_secs(180);

/// Capture may run frame by frame, far slower than the demo plays on a
/// slow PC. Twenty times a clip's length is longer than any PC that runs
/// CS2 should need, and short enough to notice a hung game the same day.
pub(crate) const RECORDING_SLOWDOWN: f64 = 20.0;
