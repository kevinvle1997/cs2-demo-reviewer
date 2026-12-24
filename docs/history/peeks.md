# Peek stats: jiggle peeks, tight swings, wide swings

On December 24, 2026 you asked for stats on your jiggle peeks, wide
swings and tight swings, per demo. This is that build.

**None of this has run on Windows.** It was built and tried on the cloud
box, on a FACEIT and a Valve matchmaking demo.

## What counts as which

A demo has no walls, so every peek is read from movement alone.

- **A peek** starts from standing still for a quarter of a second, with a
  gun out, on the ground. The player strafes sideways (sideways at least
  half again as fast as forward or back) past 150 units a second, moves
  out at least 12 units in under a second and a quarter, and keeps the
  crosshair within 25 degrees of where it was.
- **Jiggle peek**: out less than the wide distance, no shot, and back to
  within a third of the way out within 0.75 s of stopping. Shaken again
  within 0.4 s, it is the same jiggle peek.
- **Tight swing**: stays out, or shoots, having gone out less than 80
  units (about two and a half player widths).
- **Wide swing**: the same, 80 units or more. Out far and straight back
  is a wide swing too.
- Strafing back in from a swing within five seconds is leaving the
  angle, not a new peek.

What came of each: **shot at** (an enemy fired at the player within half
a second), the fight it began (within a second) **won** or **lost**, and,
for peeks the player shot from, whether the first bullet left standing
still enough to be accurate (**still**).

The wide distance and the jiggle time are thresholds under Settings,
rule "Peeks". The other numbers are in `constants.rs`. All of them were
picked by Claude against one FACEIT match, where a player makes about 14
tight swings, 7 wide swings and 4 jiggle peeks over 30 rounds; none has
been checked against peeks judged by eye.

## The Peeks screen

Later the same day you asked for a sidebar section of its own for peeks,
with video clips. **Peeks** sits under This match (key 9), with a count:

- Every peek of yours in the match, by round, with its time from the end
  of freeze time and, if it began a fight, Won, Lost or No kill. Filter
  by Jiggle, Tight or Wide. N and P step through them.
- Picking one jumps the replay a second before it and opens the aim view
  of its fight. The card says how far out, whether you were shot at, who
  the fight was against and whether your first shot came standing still.
- **A peek that starts a fight gets its own clip**, from your view and
  your opponent's, recorded with the death clips (Record clips). Peeks
  inside a death's clip use that clip. A clip can be played in the app
  or watched in CS2 from the card.
- Peek clips are on for everyone, with no switch in Settings: the app has
  no per-trigger clip switches yet, so they add to the recorder's queue.

## Where else it shows

- **Review**, one at a time, before the first flag: a Peeks table for the
  chosen player (Times, Shot at, Won, Lost, Still).
- **Scoreboard**: Jiggle, Tight and Wide columns, for everyone in the
  match.

## How it is built

- Engine `peeks.rs` finds the peeks of one match; `rules/peeks.rs` is a
  rule that flags nothing and measures twelve metrics (four per kind),
  kept like the other metrics. Adding the rule re-analyses every stored
  match once.
- `MetricKind::Peek(kind, measure)`; `MetricKind::all()` replaces strum's
  iterator for it.
- Clips: `TriggerSource::Peek` and `ClipAnchor::Peek(order)` in engine
  `clips.rs`; a peek is named by its round, player and `Peek.order`.
  `PeekOutcome.fight` holds the opponent and the fight's last tick, which
  bound the clip. Feature `peeks.rs` turns them into rows
  (`peek_rows`); app `panels/peeks.rs` reads them from the clips panel,
  where the plan is made, so the peeks are found once per match.
- A rule may now raise no flag if it measures something. Such a rule has
  no scenario in `tests/rules.rs`; `tests/peeks.rs` holds its own.
