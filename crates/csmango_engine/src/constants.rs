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

pub(crate) const CORE_SHARE_IN_USE: u16 = 2;

/// Catch-ups at once, at most. One catch-up of moved limits keeps one core
/// busy for about 120 ms a match, and the store writes each match's row of
/// the index on its one thread: past two, that thread and the window's
/// answers would wait on it more than the catch-up gains.
pub(crate) const CATCH_UP_WORKERS_MAX: u16 = 2;

/// What one catch-up may take at its peak. One that decodes a FACEIT demo
/// again, as every stored match does after an update changes how demos are
/// read, peaked at 1.95 GB: more than `WORKER_MEMORY_CAP`. A second
/// catch-up runs only where free memory holds two of these.
pub(crate) const CATCH_UP_WORKER_PEAK: Bytes = Bytes(2 * Bytes::GIGABYTE);

pub(crate) const CORES_KEPT_FREE_WHEN_IDLE: u16 = 1;

pub(crate) const FRAME_BUDGET_SHARE_OF_REFRESH: u32 = 2;

/// Frames remembered for a reading: 2.5 s at 240 Hz and 10 s at 60 Hz, long
/// enough for a steady 99th percentile and short enough to follow a change.
pub(crate) const FRAMES_REMEMBERED: usize = 600;

pub(crate) const CHECK_SETTLE: Duration = Duration::from_secs(2);

/// Long enough for several thousand frames at any refresh rate, so the 99th
/// percentile is not one unlucky frame.
pub(crate) const CHECK_EVERY_REFRESH: Duration = Duration::from_secs(20);

pub(crate) const CHECK_EVERY_SECOND_REFRESH: Duration = Duration::from_secs(10);

/// 30 seconds at 500 Hz. A caller that never stops cannot grow the check
/// past this.
pub(crate) const CHECK_FRAMES_KEPT: usize = 15_000;

pub(crate) const LATE_GAP_HALVES: u32 = 3;

/// The check passes only if at most this share of a phase's frames, in
/// percent, came late: the same 1 in 100 the frame cost is judged at.
pub(crate) const LATE_FRAMES_ALLOWED_PERCENT: u32 = 1;

pub(crate) const RADAR_IMAGE_SIDE: f32 = 1024.0;

pub(crate) const PLAYER_DOT_RADIUS: f32 = 9.0;

pub(crate) const TEST_SCENE_DOTS: usize = 10;

/// No Source 2 map reaches past this many units from its origin, so a
/// coordinate beyond it is a decoding error and never a place.
pub(crate) const WORLD_LIMIT: f32 = 32_768.0;

/// Competitive CS2 is five a side. A sixth player on one side when a round
/// goes live means the roster was read wrong.
pub(crate) const TEAM_SIZE_LIMIT: usize = 5;

/// A round's lineup and who spotted whom keep one bit per player in 16
/// bits, so a match holds no more players than that.
pub(crate) const ROSTER_LIMIT: usize = u16::BITS as usize;

/// Raised with every added or changed column of a stored table. A match
/// stored under another number is decoded again from its demo, and cannot
/// be opened until it has been. A test holds this number together with
/// what the tables are declared as, and fails when one moves alone.
pub const SCHEMA_VERSION: u32 = 4;

/// Raised when this build would make other facts of a demo that an earlier
/// build could already read: a parser copy that reads an old demo
/// otherwise, or a change to how what the parser read becomes facts. A
/// parser copy that only learns a newer game leaves it alone. Every stored
/// match of another number is then decoded again, in the background, and
/// can be opened as it is until its turn comes. The pinned facts of the
/// sample demo fail when this was forgotten.
pub const DECODE_VERSION: u32 = 2;

/// A worker that prints nothing for this long is stopped. The slowest stage
/// of the largest demo measured took 13 s on four cores, so five minutes of
/// silence is a worker that hangs, even on a slow disk.
pub(crate) const WORKER_QUIET_LIMIT: Duration = Duration::from_secs(300);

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
pub const TICKS_PER_SECOND: f64 = 64.0;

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

pub(crate) const SMOKE_RADIUS: f32 = 144.0;

pub(crate) const FIRE_RADIUS: f32 = 120.0;

pub(crate) const BURST_RADIUS: f32 = 90.0;

pub(crate) const DECOY_RADIUS: f32 = 30.0;

pub(crate) const GRENADE_DOT_RADIUS: f32 = 4.0;

pub(crate) const BOMB_MARK_RADIUS: f32 = 7.0;

/// The kill feed shows this many kills, as the game's own does at most.
pub(crate) const KILL_FEED_ROWS: usize = 5;

/// A flash's blinds and an HE grenade's hits are joined to the grenade by
/// their tick. In a 23-round professional match all 290 blinds and all 74
/// HE hits fell on the very tick their grenade went off, so two ticks
/// either way is slack for a demo that records them a moment apart.
pub(crate) const EFFECT_JOIN_TICKS: i32 = 2;

pub(crate) const LOST_ROUND_WEIGHT: f32 = 1.5;

/// Going to a flag starts the replay this long before it, enough to see
/// how the moment came about.
pub(crate) const FLAG_LEAD_IN: Duration = Duration::from_secs(5);

pub(crate) const SPRAY_GAP_TICKS: i32 = 16;

/// A verdict names its flag by the tick of the event, and still names it
/// when a later decode puts that event a few ticks off. Half the gap that
/// starts a new spray: the closest two flags of one kind about one player
/// can lie today, so a verdict never reaches the next one.
pub const SAME_MOMENT_TICKS: u32 = 8;

pub(crate) const TARGET_CONE_DEGREES: f32 = 10.0;

pub(crate) const ENGAGEMENT_GAP_TICKS: i32 = 192;

pub(crate) const SEEN_LOOK_BACK_TICKS: i32 = 320;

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

/// The most "before the fight" a person can set. A clip never starts more
/// than 12 seconds before the death, so more would change nothing.
pub(crate) const CLIP_MOST_BEFORE_DUEL_MILLIS: u32 = 12_000;

/// The most "after the death" a person can set: ten seconds shows the rest
/// of a fight, and more fills the clip with spectating.
pub(crate) const CLIP_MOST_AFTER_DEATH_MILLIS: u32 = 10_000;

/// A clip length typed in seconds keeps a tenth of a second: finer than
/// anyone can see in a clip, and short to write back in the box.
pub(crate) const CLIP_LENGTH_GRAIN_MILLIS: u32 = 100;

pub(crate) const CLIP_LEAST_BEFORE_TICKS: i32 = 256;

pub(crate) const CLIP_MOST_BEFORE_TICKS: i32 = 768;

pub(crate) const CLIP_MERGE_GAP_TICKS: i32 = 64;

/// Clips are recorded at 120 frames a second, so that quarter speed still
/// shows 30. A setting; this is what it starts at.
pub(crate) const CLIP_FRAMES_PER_SECOND: u16 = 120;

/// The fewest frames a second a clip is recorded at: the player reads
/// clips back at 30, and HLAE can't record at 0.
pub(crate) const CLIP_LEAST_FRAMES_PER_SECOND: u16 = 30;

/// The most frames a second a clip is recorded at: twice the 120 it starts
/// at. Each frame costs recording time and disk, so more makes a run last
/// for hours for nothing an eye sees at a quarter of the speed.
pub(crate) const CLIP_MOST_FRAMES_PER_SECOND: u16 = 240;

/// Recording by itself waits for the PC to be left alone at least a
/// minute: at 0 it would start CS2 under someone at the keyboard.
pub(crate) const CLIP_LEAST_IDLE_MINUTES: u16 = 1;

/// And at most two hours: a PC seldom idles longer while it is on, so more
/// would never record.
pub(crate) const CLIP_MOST_IDLE_MINUTES: u16 = 120;

/// The recorder jumps to a second before a clip's first frame and lets
/// the game play up to it, so that the jump itself is never in the clip.
pub(crate) const CAPTURE_LEAD_TICKS: i32 = 64;

/// A jump lands a quarter of a second before the first command of a clip
/// is due, so that the command is not skipped by landing on its tick.
pub(crate) const JUMP_MARGIN_TICKS: i32 = 16;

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

// Peeks. A peek is read from movement alone: the demo has no walls, so
// how far out a swing went is how far the player moved sideways. Each
// number below was checked against the strafes of a FACEIT match of
// December 2026; none has been checked against peeks judged by eye.

/// Standing still before a peek: slower than a shift-walk's half speed.
pub(crate) const PEEK_STILL_SPEED: f32 = 60.0;

/// A quarter of a second still before it: holding a spot, not passing by.
pub(crate) const PEEK_STILL_TICKS: usize = 16;

/// The sideways speed that starts a peek, and the sideways speed it must
/// reach: a real strafe, where a shift-walk tops out at 130.
pub(crate) const PEEK_START_SPEED: f32 = 100.0;
pub(crate) const PEEK_TOP_SPEED: f32 = 150.0;

/// Sideways at half again the speed forward or back: a strafe, not a run
/// with a little drift.
pub(crate) const PEEK_SIDEWAYS_RATIO: f32 = 1.5;

/// The peek goes on while the player still moves out faster than this.
pub(crate) const PEEK_GOING_SPEED: f32 = 30.0;

/// Less than this far out is a shuffle on the spot.
pub(crate) const PEEK_LEAST_UNITS: f32 = 12.0;

/// Strafing out for longer than a second and a quarter is running across,
/// not peeking.
pub(crate) const PEEK_MOST_OUT_TICKS: usize = 80;

/// Turning more than this on the way out is moving somewhere, not
/// peeking an angle with the crosshair on it.
pub(crate) const PEEK_MOST_TURN_DEGREES: f32 = 25.0;

/// Back to within a third of the way out counts as coming back in.
pub(crate) const PEEK_BACK_SHARE: f32 = 0.35;

/// Heading back in within five seconds of a swing is leaving the angle,
/// not peeking a new one.
pub(crate) const PEEK_RETURN_TICKS: usize = 320;

/// A jiggle that starts this soon after the last one came back is the same
/// jiggle peek, shaken again.
pub(crate) const JIGGLE_CHAIN_TICKS: i32 = 24;

/// An enemy who fires within half a second of the peek fired at it.
pub(crate) const PEEK_ANSWER_TICKS: i32 = 32;

/// A fight that begins within a second of the peek came from it.
pub(crate) const PEEK_FIGHT_TICKS: i32 = 64;

/// What the peek thresholds start at.
pub(crate) const WIDE_SWING_UNITS: f32 = 80.0;
pub(crate) const JIGGLE_BACK_SECONDS: f32 = 0.75;

/// Times kept a kind for its percentiles over one period: 6 minutes of
/// frames at 240 Hz, about 400 KB. Past it only the count, total and worst
/// are kept.
pub(crate) const TIMES_KEPT_PER_KIND: usize = 100_000;

/// A freeze this long is one a user feels: a click that does nothing for a
/// tenth of a second reads as lag.
pub(crate) const HANG_WORTH_A_LOOK: Duration = Duration::from_millis(100);

/// How many freezes and causes the report lists, longest first.
pub(crate) const HANGS_LISTED: usize = 15;

/// One frame in ten waiting this long after a click or a store reply feels
/// slow, though no single piece of work froze the window.
pub(crate) const FRAME_WAIT_SLOW: Duration = Duration::from_millis(100);

/// A request this slow keeps the user looking at an old screen: opening a
/// match or a round should feel immediate.
pub(crate) const STORE_REQUEST_SLOW: Duration = Duration::from_millis(250);

/// The store answers one request at a time; a request waiting this long sat
/// behind another one.
pub(crate) const STORE_WAIT_SLOW: Duration = Duration::from_millis(100);

/// The clip player shows 30 frames a second, so a frame that takes longer
/// than one of them to decode drops the next.
pub(crate) const CLIP_DECODE_SLOW: Duration = Duration::from_millis(33);

/// The wait after N or a click on a clip before it moves.
pub(crate) const CLIP_FIRST_FRAME_SLOW: Duration = Duration::from_millis(300);

/// The window should be up well inside the time a user waits for a desktop
/// app; 0.5 s was measured on the cloud box.
pub(crate) const FIRST_FRAME_SLOW: Duration = Duration::from_millis(1500);

/// 290 MB was measured with one match open. Past this the app is holding
/// more than the minimum PC can spare beside CS2.
pub(crate) const MEMORY_HIGH_MB: f64 = 1500.0;

/// An app nobody is using should be close to asleep: idle drawing was
/// measured at no frames, and 0.6% of a core with a replay paused.
pub(crate) const IDLE_CPU_PERCENT_HIGH: f64 = 2.0;

/// Imports ran 2.5 to 3.4 s per 100 MB on the 4-core cloud box after the
/// speed-ups. Ten seconds is several times that on any PC that runs CS2.
pub(crate) const IMPORT_SLOW_PER_100_MB: Duration = Duration::from_secs(10);

/// A screen's slow end is judged only over this many frames: with fewer,
/// the 99th percentile is one or two unlucky frames, such as the first
/// after a screen change.
pub(crate) const FRAMES_FOR_A_VERDICT: f64 = 100.0;

/// FACEIT's Data API. Its key is free and made for apps handed to users,
/// unlike the Downloads API that holds the demo files, which takes no new
/// apps.
pub(crate) const FACEIT_API: &str = "https://open.faceit.com/data/v4";

/// A match room, where the user's own click on Watch Demo fetches the file.
/// English, since FACEIT redirects a room to the user's own language.
pub(crate) const FACEIT_ROOM: &str = "https://www.faceit.com/en/cs2/room/";

/// The most matches FACEIT gives in one page. With no start time it gives
/// the last month, about as long as it keeps a match's demo.
pub(crate) const FACEIT_HISTORY_LIMIT: u16 = 100;

/// A page of 100 matches with ten players each is about 200 KB. Twenty
/// times that leaves room for longer names and stops an answer that is
/// not FACEIT's.
pub(crate) const FACEIT_ANSWER_LIMIT: Bytes = Bytes(4 * Bytes::MEGABYTE);

/// FACEIT answers in well under a second; this ends a look that hangs.
pub(crate) const FACEIT_TIME_LIMIT: Duration = Duration::from_secs(30);

/// A FACEIT match is a stored demo's match when at least this share of its
/// players, in percent, played in that demo. Not all of them: a player who
/// was replaced, or left before the demo began, is missing from the demo.
pub(crate) const SAME_MATCH_PLAYER_PERCENT: usize = 80;
