# Slice 6: mechanics review

Slice 3 flagged decisions: a death nobody traded, a flash on a teammate.
This slice starts on mechanics. It stores what a demo says about each
bullet and each player's movement, joins that into shots and fights,
flags four mechanical mistakes, measures three accuracy numbers, and
shows one fight tick by tick in an aim view.

It was built before slices 4 and 5, in the order you chose on December
11: mechanics and clips right after the first review queue.

## At the end of this slice you can

- Import a demo and find four new kinds of flag in the review queue:
  whiffed the duel, shot while moving, spray drifted off, and crosshair
  far from the enemy.
- Click one of them, or a death nobody traded, and see that fight in the
  **Aim view** under the replay: how far the crosshair was from the
  enemy's head at every tick, the player's speed with each bullet on it,
  the keys held, the spray as it left the gun, and how long the first
  bullet took.
- Step the replay a tick back or on with the comma and the full stop,
  and play the fight again at quarter speed with one button.
- Say a flag was right or wrong, with R and W or the two buttons under
  it. The queue shows what you said and counts it.
- With a player picked in the queue, read three numbers for the match:
  bullets fired standing still, first bullets that landed, and spray
  bullets that landed.

Screenshots are in the project files under `slice-6/` and not in the
repository, because they show Valve's radar art.

## What a demo gives for aim

Checked on three demos (Valve matchmaking build 14169, FACEIT, HLTV
build 14167). All three carry everything below.

| Fact | Where it comes from | Stored as |
| --- | --- | --- |
| Where each bullet left and which way | the `fire_bullets` event: the eye (about 62 units above the feet) and the view with the recoil added | seven columns on `shots.parquet`, with a flag for shots that have none (grenades, knives, older demos) |
| Crouch, in the air, walking | per-tick properties | three tick columns |
| Movement and fire keys | eight per-tick button properties | one byte a tick |
| Who has whom on the radar | the per-tick list of Steam IDs that spot a player | one 16-bit column, a bit per roster slot |

Three things were measured before anything was built on them:

- Every `fire_bullets` has a `weapon_fire` at the same tick by the same
  player, so a bullet joins its shot by tick and shooter.
- With the bullet's own origin and direction, a bullet that hit passes
  0.64 degrees from its target's body at the median, 2.0 at the 90th
  percentile and 4.6 at the 99th (408 hits of the HLTV match). That is
  the angle math checked against the game's own hit results.
- The radar's "spotted" list lags and is thin. At the tick of a hit the
  victim is on the shooter's radar in about half the hits (198 of 408),
  and half a second earlier in 11%. It is the only first-sight signal a
  demo has, so reaction time is shown only where it is known and is
  called an estimate. A real line-of-sight check needs map geometry (C3).

## Whether sub-tick input is worth storing

No. Sub-tick input is in all three demos: view angles, mouse deltas and
an input history of several entries a tick for each player. The aim view
does not need it, because `fire_bullets` already gives each bullet's
exact origin and direction at the moment it left, which is what sub-tick
input would have been used to work out. Only the keys held at each tick
are stored.

Reading the keys has a price. The button properties make the parser read
every user command, which adds 4.6 s to decoding the largest demo (1.0 s
to 5.6 s for the tick pass). The other new columns cost under 0.15 s
each. I kept the keys, since "movement keys around the shot" is one of
the aim view's five readings. Dropping them is one line in the driver's
request if you would rather have the faster import.

## The weapon table

`crates/csmango_engine/data/weapons.toml` holds each gun's class, the
fastest its holder runs, and the same scoped for the guns with a scope.
It is keyed by game build: a block applies from its `since` build on,
and a match is judged with the newest block not newer than its own
build. There is one block today. The file is compiled into the engine;
fetching it as a data pack comes with slice 10.

Seventeen speeds were measured: the 99th percentile of ground speed with
the gun out, in the three demos, matches the table to the unit (AK 215,
AWP 200 and 100 scoped, Deagle 230, M4s 225, the pistols 240, and so
on). The rest are from public weapon tables and are marked so in the
file. The Negev's 150 is from memory and unchecked.

A gun is accurate under 34% of that speed. That is the rule as players
know it. I found no primary source for the number, so it is a threshold
(`accurate_speed_share`) and not a constant of the rule.

## The model: shots and fights

Two more model tables, built in memory like the others and never stored.

| Rows | One per | Holds |
| --- | --- | --- |
| shots | bullet from a gun | shooter, tick, gun class, eye, direction, speed over the ground, the gun's top speed (scoped or not), in the air, place in its spray, the enemy it was meant for, how far it passed from them, and what it hit |
| engagements | fight between two enemies | first and last tick, each fighter's bullets, hits and damage, their first bullet, when the radar first showed them the other, how far their crosshair was from the other's head half a second before the first bullet, and who died |

How each is decided:

- A bullet **hit** when the game reports gun damage by its shooter on an
  enemy in the same tick. Damage names guns differently from shots
  (`hkp2000` for a USP), so the join is by tick and attacker.
- A bullet that hit nobody was **meant for** the living enemy nearest its
  line, if that enemy is within 10 degrees. Walls are not known.
- A **spray** is bullets by one player a quarter second apart or less.
- A **fight** is every bullet two enemies meant for each other with no
  pause longer than three seconds. One killing the other ends it.

On the HLTV match: 3,172 gun bullets, 408 hits, 1,788 aimed misses, 976
meant for nobody; 368 fights, of which 126 ended in a death (of 133
kills). First sight is known for 69 of the 368.

## Rules

Four rules, each one file and one line of `RULES`, as slice 3 set out.

| Rule | Flags | Measures | Thresholds |
| --- | --- | --- | --- |
| `counter_strafe` | shot while moving: a lost fight in which half the loser's bullets at the winner or more were fired on the move | bullets fired standing still, of all gun bullets | accurate under 0.34 of top speed; half the bullets |
| `spray_control` | spray drift: a spray of five bullets or more that began on an enemy (within 1.5 degrees in its first three) and whose later bullets, none landing, passed more than 3 degrees wide at the median | first bullets that landed, and later spray bullets that landed, of those meant for an enemy | 5 bullets; 1.5 degrees; 3 degrees |
| `crosshair_far` | crosshair far: the loser of a fight was looking 45 degrees or more away from the winner's head half a second before the first bullet | | 45 degrees |
| `whiffed_duel` | whiffed duel: the loser fired three bullets or more at their killer and landed none | | 3 bullets |

Each threshold's reason is in a comment beside it. All four skip a death
after the round was decided. Bullets from submachine guns and shotguns
are not held against a player for moving, since those guns are made for
it, but they count in the measure.

A rule can now measure as well as flag: `Rule` has `metrics()` and
`measure()`, both empty by default. A metric is kept as two counts, the
part and the whole, so it reads back exactly and can be summed over
matches later.

Weights for the ranker: whiffed duel 4, shot while moving 3, crosshair
far and spray drift 2. As before, times 1.5 in a lost round.

Crosshair far is an estimate until map geometry exists: with no walls, a
player holding a different angle from the one the enemy came through is
flagged the same as one staring at the floor. It is the flag I trust
least and the one your right-and-wrong answers will say most about.

## Stored

- `SCHEMA_VERSION` 4. A bundle has 15 table files: `metrics.parquet` is
  new (metric, player, part, whole).
- `ticks.parquet` gains five columns and `shots.parquet` eight.
- A match stored by an earlier version of the app does not open and has
  to be dropped on the window again, as with every schema change so far.
  The library-wide catch-up is slice 4.
- A match of this schema whose findings were made by other rules than
  today's is no longer refused or decoded again: opening it reads its
  ticks, runs today's rules in memory and shows those. The bundle is
  left as it was for the catch-up to rewrite.

## The aim view

`aim_view` builds one fight for one player from a round's stored facts:
the shots and fights of that round, then the fight at or nearest the
flag's tick against the opponent the flag names. Nothing of it is
stored.

It holds the five readings: crosshair error at every tick, speed at
every tick and at each bullet against the speed under which the gun is
accurate, each bullet's place against the first of its spray, the keys
at every tick, and the ticks from first sight to first bullet when the
radar gives a first sight. It runs from a second before the fight began
to a quarter second past its end.

The replay feature keeps the view of the flag last gone to and drops it
when the replay leaves that flag's round. Six flags have one: the four
of this slice and the two kinds of untraded death.

In the window the Aim view is a panel under the replay. Its strips share
one time axis with a line at the tick on show:

- crosshair error as points, a line down the strip for each of the
  player's bullets (green landed, amber missed, grey meant for someone
  else), a dot along the top for each bullet that came back, and a grey
  line where the radar first showed the opponent;
- speed as points, a line at the accurate speed, and a dot for each
  bullet at the speed it left at;
- one row each for W, A, S, D and fire.

Beside them the spray is drawn around a cross at its first bullet.

Stepping is a new playback command, `Step`, which moves whole ticks,
pauses, and stays inside the round. Slow motion is the quarter and half
speeds the replay already had.

## Judgments

A judgment is your word on one flag: right or wrong. It is yours and not
worked out from a demo, so it is kept apart from the library, in
`judgments.json` beside `settings.json` in the data folder, and survives
every re-decode.

Each names its flag the way a finding's key does (match, flag, round,
and the event it hangs on), with the player's Steam ID in place of the
roster slot, and carries a copy of the evidence as it was when you
judged it. That copy is the tuning data: after a rule changes, the
judgment still says what numbers you called right or wrong.

R and W set the verdict and can be pressed twice without undoing it. The
buttons take a verdict back when the one already said is pressed again.

The spec keeps user data in SQLite. A JSON file is enough for a list
this small and needs no migration yet. It moves into the user tables
when slice 4 brings notes and dismissals.

## Measurements

Release build, 4-core cloud box, the same three demos as before.

| | Valve Mirage 80 MB | HLTV Inferno 514 MB |
| --- | --- | --- |
| Decode, before and now | 0.6 s, 1.8 s | 3.3 s, 7.5 s |
| Whole import | 4.1 s | 21.8 s |
| Tables | 1.9 MB | 17.9 MB (was 17.4) |
| Shots and fights for the whole match | 0.4 ms | 2.6 ms |
| All eight rules | | 3.4 ms (budget 250 ms) |
| Flags, before and now | 72, 99 | 310, 369 |
| New flags: crosshair far, moving, drift, whiff | 19, 4, 2, 2 | 19, 12, 22, 6 |

The measures look right for professionals: 63% to 86% of bullets fired
standing still, 7% to 28% of first bullets landed, 8% to 28% of spray
bullets. The Valve fixture has players with every first bullet landing
and 78 degree flicks, so its numbers say little.

Opening a match whose rules are stale reads the whole match (140 ms on
the HLTV demo) and runs the rules (3.4 ms), which is over the 100 ms
budget for opening. It happens once per match per rule change until
slice 4 rewrites bundles in the background.

Frame time with the Aim view open, and how the charts read on a real
display, are for your PC. In the cloud box the window draws in software.

## Tests

- The four rules: 26 scenarios written out by hand, with one flagged,
  one not, and one on each side of all seven thresholds, held to the
  same structural tests as slice 3's.
- Metrics: what each rule measures on a hand-written list of bullets;
  every rule measures only what it declares; every kind has its words.
- Angle math, the weapon table, and the shots and fights of a duel
  written out by hand: speeds, sprays, targets, hits, first sight,
  crosshair placement, who lost.
- The aim view of that duel: its window, each reading, the bullets that
  came back, and no view for a player who did not fight.
- Stepping, judgments (kept, replaced, taken back, read back, and a file
  that cannot be read is never taken for an empty one), metrics stored
  and read back, and today's findings for a match stored by other rules.
- The Valve fixture: the aim facts are there, and the flags by kind are
  pinned at [14, 34, 3, 0, 5, 11, 5, 4, 2, 19, 2].

## Calls this note makes

All mine until you review them.

1. Bullets come from `fire_bullets`. A shot without one is taken to
   leave the eye along the view.
2. The keys are stored at 4.6 s of import on the largest demo.
3. Sub-tick input is not stored.
4. Reaction time is first radar sighting to first bullet, shown only
   when known, as an estimate.
5. The weapon table is a compiled-in data file keyed by build.
6. Accurate means under 0.34 of the gun's top speed, as a threshold.
7. A missed bullet was meant for the nearest living enemy within 10
   degrees of its line.
8. A spray is bullets a quarter second apart or less.
9. A fight is two enemies' bullets at each other with no pause over
   three seconds, ended by one killing the other.
10. Crosshair placement is read half a second before the first bullet,
    against the middle of the head, with no walls.
11. Submachine guns and shotguns are not flagged for moving.
12. The thresholds: half the bullets moving, 5 bullets a spray, 1.5 and
    3 degrees, 45 degrees, 3 bullets.
13. The weights: 4, 3, 2, 2.
14. A flag hangs on the death that ended its fight. Spray drift hangs on
    the spray's first bullet.
15. Metrics are stored as part and whole in their own table.
16. The aim view is built for six flags and never stored.
17. Comma and full stop step a tick. R and W judge.
18. Judgments are a JSON file in the data folder, with the evidence
    copied in.
19. A match with stale rules gets today's findings in memory when
    opened, and its bundle is not rewritten.
20. The aim view sits under the replay, 330 pixels high to start.

## Glossary and how-to-add rows

- Glossary: *shot*, *spray*, *engagement*, *metric*, *aim view*,
  *judgment*, *weapon table*.
- How to add: a metric, a gun.

## Not in this slice

Tuning thresholds, line of sight and map geometry, reaction time that
can be trusted, counter-strafe timing from the keys (the keys are stored
and shown, no rule reads them yet), comparing a fight with your usual,
metrics in the index or across matches, clips, and a catch-up for
matches stored by an earlier schema.

## Done when

You open one of your whiffed duels and step through it tick by tick, and
you have judged twenty mechanical flags as right or wrong in a plain
list.

In the cloud box a whiffed duel from the HLTV match opens in the Aim
view, steps by the keys, replays at quarter speed and takes a verdict
that is kept across a restart. Yours: the same on a match you played,
twenty verdicts (they are the first tuning data), and the frame time
with the Aim view open.

Slice 8, clips, comes next and waits on the recording spike:
`docs/history/spike-c.md`.

Kevin asked on December 15, 2026 for two clips on each of his deaths,
one from his view and one from the killer's, tied to the replay (feature
list row MC19). What this slice already gives slice 8 for that:

- `aim_ask` answers for the death flags as well as the mechanics flags,
  and names the player, the killer and the tick. That is the pair of
  views to record.
- An `AimView` carries the fight's first and last tick. The clip planner
  starts from those, so both clips cover the same ticks.
- A flag is already the link to the replay: `go_to_flag` puts the replay
  and the Aim view on the moment. A clip stored against the flag's key
  (match, flag, player, round, event, as a judgment is) opens the same
  way, and the flag can list its two clips.

What is not decided: whether every death of his is recorded or only the
lost duels the first clip decision named, and how the two views are
shown (side by side or one after the other). Both are calls for slice 8.
