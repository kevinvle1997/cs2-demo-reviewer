# Slice 2: full replay

Slice 1 stored a match and played its dots. This slice stores the rest of
what a demo says and shows it around the radar: who has what, who killed
whom, where the grenades and the bomb are, and the scoreboard.

## At the end of this slice you can

- Open a match and see, at any moment of any round: each player's weapon,
  armor, money and health, the bomb carrier and who holds a defuse kit.
- Watch smokes, fires, flashes and explosions happen where they happened,
  grenades fly along their stored paths, and the bomb lie where it was
  dropped or planted.
- Read the round's last five kills over the radar's corner.
- See under the scrub bar where the round went live, each death (in the
  colour of the side that lost the player), the plant, the defuse or the
  explosion, and the end.
- Switch the panel to the scoreboard: kills, deaths, assists, damage a
  round, headshot share and KAST for all ten players.

Screenshots are in the project files under `slice-2/` and not in the
repository, because they show Valve's radar art.

## Tables and columns added

`SCHEMA_VERSION` is 2. A bundle is now 13 table files and the manifest.

| Table | One row per | Columns |
| --- | --- | --- |
| `rounds` | (as before) | adds `lineup`: who was in the round when it went live, one bit a slot |
| `kills` | (as before) | adds `flash_assist` |
| `ticks` | (as before) | adds `pitch`, `velocity_x`, `velocity_y`, `velocity_z`, `armor`, `helmet`, `defuser`, `money`, `weapon`, `flash_seconds`, `scoped`, `place` |
| `names` | Weapon or place name | `name`. `weapon` and `place` in `ticks` are rows of this table; row 0 is the empty name |
| `damages` | Hit | `round`, `tick`, `victim`, `attacker`, `weapon`, `health_damage`, `armor_damage`, `hit_group`, `health_left` |
| `shots` | Shot fired | `round`, `tick`, `shooter`, `weapon` |
| `blinds` | Player blinded | `round`, `tick`, `victim`, `attacker`, `seconds` |
| `grenades` | Thrown grenade | `round`, `kind`, `thrower`, `thrown`, `effect`, `ended`, `x`, `y`, `z`, `path_start`, `path_rows` |
| `grenade_paths` | Grenade at each tick of its flight | `tick`, `x`, `y`, `z` |
| `bomb` | Thing that happened to the bomb | `round`, `tick`, `moment`, `player`, `site`, `x`, `y`, `z` |
| `purchases` | Item bought or sold back | `round`, `tick`, `buyer`, `item`, `cost`, `sold` |

The spec also lists per-tick buttons. The parser returns that column empty
for current demos, so it is not stored. Slice 6 decides from shots and
velocity whether it is missed.

## What the demo driver does now

Three passes over the demo: events, per-tick player columns, and thrown
grenades (`parse_projectiles`). Things learned about demoparser2 on the
way, all held by the fixture test:

- A grenade's rows carry a class name (`CSmokeGrenadeProjectile` and so
  on) and an entity number. The game uses an entity number again, so one
  grenade is one entity's rows of one kind without a break of more than 8
  ticks, inside one round.
- A fire is another entity than the molotov that lit it. Its start is
  matched to the fire grenade its thrower threw within half a second, and
  its end to the latest fire of that number in the round that still burns.
- The bomb's `site` in the event is an entity number. The site comes from
  the name of the place the planter stands in (`BombsiteA`, `BombsiteB`).
- An explosion's event names the planter, who by then stands elsewhere. A
  planted bomb stays where it was planted.

## The replay's views

All of them are engine functions over the fact tables (`round_view.rs`),
and the feature crate's `Replay` holds what the window shows.

| View | Engine | Worked out |
| --- | --- | --- |
| Timeline marks | `round_markers` | Once when the replay enters a round |
| Roster | `fill_roster` | Every frame, into a list that is reused |
| Kill feed | `kill_feed` | Every frame: a slice of the round's kills |
| Grenades and bomb | `fill_event_marks` | Every frame, into the draw list |
| Scoreboard | `scoreboard` | Once when the match is opened |

A round's rows of every table are found by halving (`round_events`), since
each table is stored in round order.

## The scoreboard

Counted from `players`, `rounds`, `kills` and `damages` alone.

- A kill is an enemy killed. A teammate killed, or a fall, is a death and
  no kill.
- An assist is a kill helped by damage. Flash assists are counted apart.
- Damage is health taken off enemies, never more than the enemy had left:
  the game reports a 438-damage headshot on a player with 100 health.
- KAST counts a round with a kill, an assist, a survival or a traded
  death. A death is traded when the killer dies to the victim's team
  within five seconds. A flash assist alone does not count, as on HLTV.
- A round counts for a player only if the player was in it when it went
  live (`lineup`).

Checked against the numbers the awpy fixtures list for three matches:

| Match | Player | Known | Ours |
| --- | --- | --- | --- |
| Valve matchmaking, Mirage, 13-0 | organner.pl free trial | 27 / 1 / 2, ADR 183.2, HS 41% | the same |
| | bargota22 | 4 / 13 / 0, HS 25%, KAST 23.1, ADR 34.7 | the same, except ADR 37.7 |
| FACEIT, Mirage, 16-14 | babaya0310 | 21 / 25, ADR 82.8, 7 headshots, KAST 70.0 | the same |
| | cntoz | 19 / 19, ADR 63.9, 8 headshots, 5 multi-kill rounds | the same |
| Tournament, Inferno, 13-10 | dgt | 20 / 7, ADR 84.7, KAST 95.7 | the same |
| | Jame | 12 / 12, ADR 52.7, 1 flash assist | the same, and KAST 73.9 as on HLTV |

The one difference, bargota22's ADR, is 39 damage over 13 rounds. awpy
3.7 run on the same demo gives 37.7 as we do, so the 34.7 from csstats.gg
is that site's own counting. The Valve match is held by the fixture test
in CI. The other two demos are too large for CI and were checked by hand.

## Fixed on the way

Found while building this slice or by the review of PR 2:

- A fire's end was given to an older fire when the game used its number
  again, so one fire "burnt" for 52 minutes.
- An exploded bomb was placed where its planter stood at the explosion.
- A round that was started and played again left its ticks and kills in
  the round before it. They now belong to no round.
- An angle or a speed that is not a number passed the gate and then
  failed the read-back with an unhelpful reason. The gate refuses it.
- A round's ticks could be taken by the replay of another match opened in
  the meantime. The answer now carries the ask it answers.
- A round that could not be read was never asked for again. It now pauses
  the replay, and the next move asks again.
- The scrub bar only followed the replay while it played.

## Measurements

Release build, 4-core cloud machine.

| Demo | Tables, slice 1 | Tables now | Decode | Read round 1 | Read whole match |
| --- | --- | --- | --- | --- | --- |
| Valve matchmaking, Mirage, 13-0 (80 MB) | 1.0 MB | 1.8 MB | 0.40 s | 1.9 ms | 20.6 ms |
| FACEIT, Mirage, 16-14 (418 MB) | 6.8 MB | 12.7 MB | 2.25 s | 3.1 ms | 91.8 ms |
| Tournament, Inferno, 13-10 (514 MB) | 9.3 MB | 17.4 MB | 2.35 s | 4.8 ms | 158.2 ms |

- The tables are about 3% of the demo. `ticks.parquet` is nearly all of
  it; the grenade paths are about 0.4 MB.
- Opening the Inferno match in the window (all event tables and round 1)
  took 9 to 14 ms. The budget is 100 ms.
- Players, grenades, bomb and roster of one moment: 0.4 µs, over every
  fourth tick of both large matches. At most ten grenades are on the map
  at once.
- The scoreboard of a match: 3 to 4 µs. A round's timeline marks: 2 µs.
- Frame time with every panel live, software rendering on the cloud
  machine: 1.6 ms usual, 4.6 ms for the slow frame in a hundred. This
  says nothing about a real graphics card. Your PC decides.

## Tests

180 tests pass with the fixture tests included. New here:

- `tests/match_events.rs`: rounds and slots of every event, a grenade
  from its rows and events, a reused entity number, a reused fire number,
  the bomb's place and site, the lineup.
- `tests/scoreboard.rs`: kills and deaths, a teammate and a fall, flash
  assists, capped damage, the trade window to the tick, KAST, a round a
  player was not in.
- `tests/round_view.rs`: a round's own events, timeline marks in order
  and in place, the kill feed's five, the roster and the bomb carrier, a
  grenade in flight and where it went off, a smoke's end, the bomb's mark.
- `csmango_feature_replay/tests/replay.rs`: the marks follow the round,
  one moment's roster, feed, grenades and bomb, nothing shown of a round
  that is not read yet, ticks of another match dropped.
- The fixture test now also holds the grenade, bomb and purchase counts
  of the Valve match and its scoreboard.

## Calls this note makes

Each is a choice the spec left open. Say so if one should go the other
way.

1. **Events outside every scored round are not stored**: warm-up, a knife
   round, and a round that was stopped and played again.
2. **A grenade is one row with its flight as rows of another table**, so
   the layer reads a few rows a grenade and the analysis reads landing
   spots without the flights.
3. **The flight stops when the grenade goes off.** What lies still after
   that is not kept.
4. **Weapon and place names per tick are numbers into `names`**, one
   small table a match, not text in two million rows.
5. **Money is the balance at that tick**, so the roster needs no
   bookkeeping, and purchases are stored as well for the economy views.
6. **The scoreboard is not stored.** It takes microseconds from the
   tables. Slice 3 stores findings, and slice 9 stores metrics.
7. **Trade window: five seconds.** awpy uses 5.25.
8. **KAST leaves flash assists out**, as HLTV does and awpy does not.
9. **How long things last when the demo names no end**: a smoke 22 s
   (every smoke measured), a fire 7 s (the median measured), a flash or
   an explosion is marked for half a second.
10. **Sizes on the radar**: a smoke 144 units, a fire 120, both as plain
    circles. The fire's true outline is not drawn.
11. **The roster is under the radar in two columns**, T left and CT
    right, so the radar keeps the panel's full width in a narrow window.
12. **The kill feed shows the round's last five kills** and does not fade
    them, since a review reads it more slowly than a game does.
13. **The scoreboard takes the replay's place** behind a button, and
    names the teams by the side they started on.
14. **Kill-feed weapon names are the game's own** (`ak47`, `hegrenade`).
    Display names arrive with the weapon table in slice 6.
15. **A failed gate check for numbers that are not numbers** is a new
    check, `NumberNotFinite`.

## Glossary and how-to-add rows

- Glossary: *lineup*, *event table*, *grenade path*, *round events*,
  *timeline mark*, *roster line*, *kill feed*, *draw list mark*,
  *score line*, *KAST*, *trade*.
- How to add: an event table, a per-tick column, a mark on the timeline,
  a layer on the radar, a column of the scoreboard.

## Not in this slice

Per-tick buttons (empty in current demos), the bomb timer, a grenade's
trail behind it, who is flashed at the moment, names over the dots,
keyboard control, the round list, and the review findings from the PR 2
review that are about the import and not the replay: a damaged bundle is
kept when the manifest is whole, two imports of one demo at once, a
worker that outlives the app, a bad index file, the order of the list
after an index rebuild, no upper bound on a round's length, a demo stored
before it fails the gate, the fixture tests on Windows, and the engine's
module cycles.

## Done when

A full match plays with every panel live inside the frame budget on your
PC, and the scoreboard matches the game's for three matches you know.
Before that: CI is green.
