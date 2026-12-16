# Slice 3: review queue v1

Slice 2 showed everything a demo says. This slice starts saying what in
it is worth a second look: four rules flag moments, a ranker orders them,
and a queue beside the replay takes you to each one with its evidence.

## At the end of this slice you can

- Open a match and see under the library its review queue: every flagged
  moment, the gravest first, as what happened, to whom, and when.
- Click a flag: the replay plays from five seconds before it, and what
  the rule measured is written under the flag, each number beside the
  threshold it was held against.
- Press N for the next flag and P for the one before.
- See the round's flags as violet squares under the scrub bar.
- Step the queue through the players and through the kinds of flag, and
  with a player picked, press "This is me": from then on a match you
  played in opens on your own flags.

Screenshots are in the project files under `slice-3/` and not in the
repository, because they show Valve's radar art.

## The model

Rules do not read raw tables. `match_model` joins them once into the rows
rules ask about. It is built in memory when a match is analysed and
never stored.

| Rows | One per | Holds |
| --- | --- | --- |
| player rounds | player per round played | side, won, kills, headshots, assists, flash assists, died, traded, damage. The scoreboard is now the sum of these rows, with the same numbers as before on all three checked demos |
| deaths | kill | victim, side, enemy killer (none for a teammate or the world), where both stood, the place name, ticks until the killer died to the victim's team, teammates alive at that tick and how far the nearest stood, and whether the round was already decided |
| grenade effects | flash or HE grenade that went off | thrower, tick, everyone it blinded with seconds and whether a teammate, health taken off enemies and off teammates |

A kill's and a grenade's `order` is its place among its round's kills or
grenades. That, and not a tick, names the event in a finding's key.

Facts the joins rest on, measured on the HLTV Inferno demo: at the tick
of a kill the victim's sample is already a dead one and has not moved
(133 of 133); every blind and every HE hit falls on the very tick its
grenade went off (290 of 290, 74 of 74), with the thrower as attacker.

## Rules

A rule is a file that implements `Rule`: a key, a version, the tables it
reads, the flags it can raise, its thresholds (key, default, range,
unit, and the why beside each), and a pure `run`. `RULES` lists them,
one line each. `run_rules` takes the list as a value, so tests run it
with rules of their own.

| Rule | Flags | Flagged when | Thresholds |
| --- | --- | --- | --- |
| `untraded_death` (A1) | died alone untraded; died untraded with a teammate close | An enemy killed the player before the round was decided, a teammate was alive, and the killer did not die to the player's team inside the window. Split by how far the nearest living teammate stood | `trade_window` 5 s; `isolated_distance` 750 units |
| `team_flash` (A3) | flashed a teammate; flashed a teammate who died | A flash blinded a teammate other than its thrower for longer than the cutoff. The graver flag when a blinded teammate died to an enemy before seeing again | `team_blind_seconds` 1.1 s |
| `no_effect_utility` (A5) | flash with no effect; HE with no effect | A flash blinded no enemy for the cutoff or longer; an HE grenade took less than the threshold off enemies | `enemy_blind_seconds` 1.1 s; `he_damage` 1 |
| `repeated_death_spot` (A12) | died in the same spot again | A player on one side died within the spot distance of an earlier death, to a killer within the killer distance of that death's killer, three times or more. One finding, hung on the latest of the deaths | `spot_distance` 250; `killer_distance` 400; `repeat_deaths` 3 |

A finding is a flag, the player it is about, the round, the event it
hangs on, the tick, a severity, and its evidence: typed values (time in
milliseconds, distance in units, counts, health, a player, a place, a
list of rounds), each with the threshold it was held against where
there was one. Values are whole numbers so that a finding reads back
from disk exactly.

The runner runs each rule at its default thresholds inside
`catch_unwind`: a rule that panics is named in the import report and
costs its own findings only. Findings are sorted by key (rule, player,
round, event), so the same match gives the same list every time.

## Ranking

The first ranker is a fixed weight per flag, times 1.5 in a round the
player's team lost.

| Flag | Weight |
| --- | --- |
| flashed a teammate who died | 5 |
| died alone untraded; died in the same spot again | 4 |
| died untraded with a teammate close | 3 |
| flashed a teammate | 2 |
| flash with no effect; HE with no effect | 1 |

The queue is the findings the filter shows, by severity, then by time.

## Stored

`SCHEMA_VERSION` is 3. A bundle gains `findings.parquet` (flag, player,
round, event, tick, severity, evidence as JSON text), 3.5 to 6.4 KB for
the three demos, and its manifest gains `rules`: each rule's key and
version. A stored match whose rule stamps differ from today's is
imported again, like one decoded by another parser. The import has a
fifth stage, Analyze, between Decode and Write, and the read-back check
compares the findings too. `OpenMatch` carries the findings, so opening
a match reads them with its other event tables.

Matches stored by slice 2 are schema 2: the list shows them, opening one
says it must be imported again, and dropping its demo again rebuilds it.

## The review feature and the window

`csmango_feature_review` holds `ReviewQueue` (filter, order, selection,
next and previous), the queue's lines and evidence sentences in the
user's language, and `SetMeController`. The replay feature gains
`go_to_flag` and `show_flags`; the engine gains the `PlayFrom` playback
command and `flag_start`.

Settings are one small JSON file in the data folder (`settings.json`),
behind a `SettingsDriver` in the OS driver, written to a second file and
renamed over the first. It holds `my_steam_id`. Nobody types a Steam ID:
pick a player in the queue and press "This is me".

The Review panel sits under the Library. The selected flag opens in
place to show why it matters and its evidence. N and P are handled at
the window's root, so they work wherever the pointer is.

## Measurements

Release build, four-core cloud box.

| | Valve Mirage | FACEIT Mirage | HLTV Inferno |
| --- | --- | --- | --- |
| Rounds, kills | 13, 78 | 30, 214 | 23, 133 |
| Flags | 72 | 331 | 310 |
| Model and all four rules | 0.1 ms | under 1 ms | 0.3 ms |

The budget for the rule run is 250 ms on four cores. It uses about a
thousandth of it, so the rules run one after another on one thread.

By kind, Valve / HLTV: died alone untraded 14 / 37, untraded with a
teammate close 34 / 58, team flash 3 / 45, team flash and death 0 / 2,
flash no effect 5 / 100, HE no effect 11 / 68, repeated spot 5 / 0.

## Tests

- `tests/rules.rs`: 28 scenarios written out by hand, run through each
  rule. Structural tests hold the list to its promises: every rule has a
  scenario it flags, one it does not, one raising each of its flags and
  one on each side of every threshold; keys are unique; defaults lie
  inside their ranges; every flag belongs to exactly one rule; every
  rule, flag, threshold and kind of evidence has its words.
- `tests/review.rs`: the model on the hand-written demo, a rule that
  panics, the same findings twice in key order, the queue's order and
  filters, where a flag starts the replay, the timeline's flag marks,
  and an import whose findings read back.
- The review feature's tests, the replay's (`go_to_flag`, hidden flags
  are not marked), the settings driver's on a real file.
- The fixture test pins the Valve match's flags by kind.

## Calls this note makes

All of these are proposals until you say otherwise.

1. A flag is a closed enum and a rule is a trait object in one list.
   Adding a rule touches the list, the enum, the words and the tests,
   and the compiler and the structural tests name whatever was missed.
   Rules read from a config file would need flags as text; that is left
   until a rule needs it.
2. A finding's key is rule, player, round and the event's place in its
   round. Notes and "seen" marks can hang on it across re-decodes.
3. An untraded death needs a living teammate. The last player alive has
   nobody to trade for them, so that death is not flagged.
4. "Isolated" is 750 units to the nearest living teammate, in three
   dimensions and in a straight line, not along the map's paths. Walls
   are not known until map geometry is.
5. Deaths and grenades after the round is decided are not flagged.
6. A flash's own thrower is never counted as blinded by it.
7. "No effect" uses the same 1.1 s cutoff as a team flash (Leetify's). A
   flash thrown to turn an enemy's head is flagged all the same, and
   the flag's text says so.
8. A flash that blinds only a teammate raises both a team flash and a
   no-effect flag. They are two different things to learn from it.
9. A repeated spot groups greedily from the earliest death and reports
   once, at the latest death of the group.
10. Thresholds are declared with ranges but run at their defaults.
    Tuning them is slice 4.
11. Findings are stored in the bundle and not in the index. The index
    gets them when a view across matches needs them.
12. The lost-round multiplier is the whole of "context" for now.
13. N and P step through the queue in its ranked order, not in the
    order of the match.
14. The filters are two buttons that step through their values. A
    proper picker comes with the settings screen.
15. The queue draws every row it shows. With "Everyone" that is about
    300 rows, drawn only when the queue changes. A list that draws only
    what is on screen comes when the queue spans matches.
16. Flags are violet, the one hue that is neither side's colour, nor
    the bomb's red, nor the green and amber of good and warn.

## The import review's three high findings

The review of slices 0 to 2 found three ways an import could go wrong.
They were not fixed before the merge, so they are fixed here.

- **A damaged bundle was kept.** A stored match counted as done when its
  manifest read whole, even with a table file missing or changed. Now
  every table the manifest lists must be there with the size and digest
  the manifest gives, or the match is decoded again.
- **Two imports of one demo wrote the same files.** Each process now
  stages in a folder of its own (`staging/<process id>/`), staging older
  than an hour is removed when the library opens, and a commit that
  loses to another process's commit of the same match keeps that one.
  The window also holds `csmango.lock` in the data folder, so a second
  window says CsMango is already open instead of restarting the first
  one's imports. The worker run by hand takes no lock: it only ever adds
  whole matches.
- **The worker outlived the app.** The app now holds the worker's input
  open and never writes to it. When the app ends, however it ends, that
  input closes and the worker stops at once (exit code 3). A bundle is
  committed in one step, so stopping never leaves half of one.

Still open from that review, waiting for your pick: M2, M3, M8, M9, M10
and C1.

## Glossary and how-to-add rows

- Glossary: *player round*, *model*, *death*, *grenade effect*, *rule*,
  *flag*, *finding*, *evidence*, *threshold*, *severity*, *review queue*.
- How to add: a rule, a kind of evidence, a setting.

## Not in this slice

Tuning thresholds, marking a flag as seen or wrong, notes, rules that
need map geometry or line of sight, findings in the index, a queue
across matches, and any flag for aim or movement.

A lot is flagged: about 30 flags a player in a 23-round professional
match. That is what the four definitions give at their defaults. Slice 4
is where the volume is tuned against matches you know.

## Done when

Opening a match shows a ranked queue, and clicking a flag starts the
replay five seconds before it with the evidence on screen. That works in
the cloud box on all three demos. Still yours: whether the flags of a
match you played look right to you, and the frame time with the queue
open on your PC.
