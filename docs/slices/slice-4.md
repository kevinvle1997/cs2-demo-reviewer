# Slice 4, part 1: the tuning loop

Every rule compares what happened against a few numbers: how soon a
death must be traded, how long a flash must blind, how many bullets make
a spray. Until now those numbers were fixed. This part lets you move
each of them, shows at once what that does to the open match's flags,
and brings every stored match up to the numbers you chose in the
background.

Part 2 of slice 4 (notes, bookmarks, dismissing a flag, habits) is not
in this note.

## At the end of this part you can

- Open **Settings > Thresholds** and find every number a rule compares
  against, grouped by rule, each with a sentence on what it decides, a
  slider, its value and, once moved, its default beside it.
- Drag a slider and watch the rule's flag count for the open match
  change as you drag. The Review list, the sidebar's counts, the
  timeline marks and the clips of whiffed duels follow too. On the Valve Mirage demo, taking the trade
  window from 5.0 s to 2.9 s takes the untraded deaths from 48 to 53.
- Put every threshold back with one button.
- Leave Settings and have your other stored matches catch up on their
  own, one at a time, after any import waiting. The Matches page says
  how many are left while it runs.
- Open a match stored by an older version of the app. Today it is
  refused until its demo is dropped again; now the catch-up decodes it
  again from the demo the library keeps.

## What is kept

- The thresholds live in `settings.json` under `thresholds`, keyed
  `rule.threshold` (for example `untraded_death.trade_window`). Only
  moved ones are kept, so a default that changes in a later version
  reaches everyone who never touched it.
- A value is held to the range the rule declares on every read, so a
  hand-edited file or a range narrowed later never reaches a rule.
- Each bundle's manifest stamps every rule with the limits it ran with
  (`rules[].limits`). A stamp that differs from today's rules and
  thresholds makes the stored flags stale. Every match stored before
  this part has no limits in its stamp, so each catches up once.

## How it runs

- **The open match.** The store thread reads its facts once, on the
  first move, and runs the rules again on every move after that (about
  3 ms on the largest demo measured in slice 6). The window gets the new
  flags and metrics; the bundle is left for the catch-up.
- **Opening a match** with stale flags runs the rules in memory, as
  slice 6 already did for a rule whose version changed. So what you see
  is always today's, whether or not the catch-up got to it yet.
- **The catch-up** is a new worker command:
  `csmango_worker catch-up --library <folder> --settings <file> <match>`.
  A bundle decoded as this build would decode it only has its rules run
  again over its stored tables and is rewritten through the same write,
  read-back and commit an import uses. Any other bundle (another schema,
  another parser) is rebuilt from the stored demo. Imports take
  `--settings` too, so a new match is stored with your thresholds.
- **When it runs.** The app runs one catch-up at a time in the slot
  imports use, and only when no import waits. While you are on Settings
  after moving a threshold it waits, since a catch-up then would be done
  again on the next move. It starts when you leave Settings, and when
  the app starts.

## Measurements

Release build, 4-core cloud box, Valve Mirage (80 MB, 13 rounds).

| | Time |
| --- | --- |
| Import (store, decode, rules, write, check) | 3.4 s |
| Catch-up by running the rules again (read 36 ms, rules under 1 ms, write 102 ms, check 36 ms) | 0.17 s |
| Catch-up through the app, worker start to finish | 0.20 s |
| Catch-up of a match that is already current | under 5 ms |

The other two fixture demos were not downloaded this time. By slice 6's
numbers (tables 17.9 MB, rules 3.4 ms on HLTV Inferno), a rules-only
catch-up of the largest demo should take a second or two, mostly
writing its tables again.

## Tests

- Engine: a moved threshold is held to its range and forgotten at its
  default; thresholds round-trip through the settings file, a
  hand-edited one is clamped; every rule gets one limit per threshold
  and the stamp changes with them; a match opens with the flags of the
  thresholds it is asked with; a stale match catches up by running the
  rules again, is then current, and its rewritten bundle holds the tuned
  flags; a match of an older schema is decoded again from its stored
  demo.
- Worker, on the Valve fixture: no settings file means already current;
  a moved threshold makes the match catch up once, logged as
  `match_analyzed_again`; a second run does nothing.
- Every earlier test passes, with the fixture tests included.

## Calls this note makes

All are proposals until you have looked at them.

1. Thresholds are kept in `settings.json` with the rest of your
   settings, not in a file of their own.
2. Only moved thresholds are kept; a default can change under someone
   who never moved it.
3. One set of thresholds for every match and every player. No per-map or
   per-match sets yet.
4. Slider steps: 0.1 s, 10 units, 1 for counts and health, 0.5 degrees,
   1% for shares.
5. A move takes effect while dragging, not on release. The rules are
   fast enough.
6. The catch-up waits while you are on Settings after a move and starts
   when you leave.
7. Imports go before catch-ups. A match whose catch-up fails is not
   tried again until the app restarts, and the failure is said on the
   Matches page.
8. A rules-only catch-up rewrites the whole bundle rather than only its
   two flag tables, so the one commit step that exists stays the only
   one.
9. The app finds stale matches by schema and rule stamps. A newer parser
   alone does not start a catch-up yet: that is slice 10's.
10. The "Put every threshold back" button is always there, greyed while
    nothing is moved, so the page does not shift under a slider.

## Not in this part

- Notes, bookmarks, dismissing a flag, habits: part 2, below.
- Seeing which flags a move adds or removes, as a list.
- Presets or per-map thresholds.

## Done when

You move a threshold on a match you played, the flag counts follow, and
after leaving Settings your other matches show the same thresholds'
flags when opened. Checked in the cloud box on the Valve demo; still
yours on your PC and your own matches.

# Slice 4, part 2: what you write is yours

Part 2 adds the user data the plan puts in this slice: setting a flag
aside as not a mistake (RQ6), bookmarks and notes on moments (NT1 to
NT3), one focus habit at a time (HB1), and a daily copy of all of it.
None of it is worked out from a demo, so deleting every bundle and the
index and importing again leaves it all in place.

## At the end of this part you can

- Press W (or the thumbs down) on a flag: it is set aside as not a
  mistake and leaves the queue, which moves on to the next flag. A line
  under the queue says how many are set aside, with Show them / Hide
  them. Import the match again, or move a threshold, and it stays aside.
- Press B on any match screen to bookmark the moment on show. A dot
  marks it on the round's timeline.
- Open Notes (sidebar, under the match, or key 6): type a note on the
  moment on show and press Enter. The list gives each moment's round and
  time; click one to play from two seconds before it, the bin removes it.
  While the box has the keyboard, single-letter keys rest.
- Open Focus (sidebar, under Library, or key 7): write the habit, its
  cue, and pick the flag that shows it slipping. Starting a new focus
  ends the old one, which moves to Before. The Review screen shows the
  focus over the queue with how often this match flags it.

## What is kept

Beside `settings.json` and `judgments.json` in the data folder:

| File | Holds |
|---|---|
| `judgments.json` | Right and Not a mistake per flag, as in slice 6. Not a mistake is the dismissal |
| `notes.json` | Moments: match, round, tick, note (empty for a bookmark) |
| `habits.json` | Focuses: habit, cue, flag, started, ended |
| `backups/<YYYY-MM-DD>/` | A copy of the four user files, made once a day (UTC), the last 7 kept |

## Calls this part makes

All Claude's proposals; say if any should change.

11. **User data stays in JSON files, not SQLite.** The spec says user
    data is SQLite tables. Settings, thresholds and judgments were
    already JSON files written whole and renamed into place, the files
    are small, and a separate file per kind can be copied and read by
    hand. SQLite can come when something needs queries across them.
12. **Dismissing is the slice 6 "wrong" verdict.** A flag judged wrong
    is a flag that was not a mistake, so there is one mark, not two. It
    keeps the evidence the rule saw, which tuning wants (RQ6). The key
    is match, flag, player's Steam ID, round and event: a re-run or a
    new threshold re-attaches it, and a flag the new threshold no longer
    raises simply has nothing to attach to.
13. **A note is a bookmark with words.** One list per match, keyed by
    tick, so marking the same moment twice edits it. A note on a whole
    round is a note on one of its moments.
14. **Notes get their own screen beside the replay** (like Review and
    Deaths), not a box under the queue, so the queue keeps its room.
15. **Focus is a screen under Library**, with the current focus shown
    over the Review queue. Its count is the match's flags of the
    watched kind for the player the queue shows, set-aside ones
    included.
16. **Keys:** B bookmarks (every match screen), 6 Notes, 7 Focus. The
    palette lines for R and W now read "A fair flag" and "Not a mistake:
    set the flag aside".
17. **Backups once a day** at the first start or the first change of a
    day, a whole copy of the four files, seven days kept. A copy is
    written under another name and renamed when whole.

## Tests

- `csmango_engine/tests/user_data.rs`: a set-aside flag survives a
  rebuilt library; moments mark once, keep or replace their words;
  one focus at a time and its history; UTC day names; the backup plan.
- `csmango_driver_os/tests/settings.rs`: eight days of backups leave
  seven, a day is copied once, an unwritten file is not copied.
- `csmango_feature_review/tests/review.rs`: a flag set aside leaves the
  queue and comes back when asked.
- `csmango_feature_notes`, `csmango_feature_habits`: a controller each,
  with the lines the screens show.

Tried in the cloud box on the Valve Mirage demo: set a flag aside (99 to
98 in Review, the next flag opened), bookmarked two moments and wrote a
note (letters typed did not trigger keys), started a focus watching
"Died alone, untraded" (14 in this match), then quit, deleted
`library/` and `index.sqlite`, imported the demo again: 98 flags with 1
set aside, 3 notes with their dots, the focus over the queue.

## Not in part 2

- The remaining MVP flags (A2, A4, A6, A10, A11) and round tags and
  stories (F1, F2): part 3, below.
- Done and Saved marks, undo, and the offer to tune a rule after "not a
  mistake" (RQ10, RQ11).
- Set-aside flags still show as dots on the timeline.
- A trend for the focus across matches (needs H1).

# Part 3: the last MVP flags, round tags and round stories

## What it does

- Five more rules, seven more flags. All Claude's proposals, numbers
  included, tunable on the Thresholds screen like the others.

  | Rule | Flag | When | Default |
  |---|---|---|---|
  | `died_flashed` (A2) | Died while flashed | killed by an enemy with more of the blind left than the limit; shows whose flash | 0.5 s left |
  | `unused_utility` (A4) | Died with utility unused | killed with grenades bought this round not thrown (kept from earlier rounds are not known, so left out; capped at what a player can carry) | 2 grenades |
  | `bad_buy` (A6) | Bought alone on a team eco | spent at least the limit while the side's buy reads as an eco; not on pistol rounds | $2500 |
  | `bad_buy` (A6) | Rifle without armor | bought a rifle or sniper and had no armor at any point while buying | none |
  | `bomb_clock` (A10) | Defuse started too late without a kit | a kitless defuse begun with under 10 s on a 40 s bomb; once per player per round | none |
  | `bomb_clock` (A10) | Round lost on time | the round ended `time_ran_out` with no plant: each terrorist still alive, when at least the limit were | 2 alive |
  | `off_guard` (A11) | Died with a grenade out | a grenade in hand the tick before the death | none |

- A fourth topic, **Decisions**, under Review in the sidebar (buys and
  the bomb clock). Dying flashed and with a grenade out count as
  Positioning, unused grenades as Utility.
- **Gear** (engine `gear.rs`): each player's best gun held while alive,
  spend, armor while buying, and the rifle bought, per round. A side's
  buy: 4 or more rifles is a full buy, 3 or more guns a force, else an
  eco; rounds 1 and 13 are pistol rounds.
- **Round stories** (engine `round_story.rs`, F1 and F2): over the scrub
  bar, tags (each side's buy, the opening kill's side, the plant site, a
  clutch, how it ended) and a few sentences, all from the words file.
  The story is told when the round's ticks arrive, so nothing new is
  stored and old matches get stories too.

## Calls made in part 3

18. **Reloading is left out of A11**: the demo does not say when a
    player reloads. Only the grenade-in-hand half is built.
19. **The parser repeats purchases.** demoparser2 rebuilds buys from a
    player's buy history, which the game sends again (at a death, say),
    so the same items show up a second time at one tick. A batch of two
    or more items at one tick that were all bought already this round
    is dropped; a refunded item is dropped too. On the Valve Mirage demo
    this took "died with utility unused" from 17 to 9 and fixed spends
    like $9100 for one player.
20. **Buy flags sit at the end of the freeze time**, keyed to no event,
    one per player per round.
21. **A clutch** is the first moment the winning side is down to one
    player with an enemy still alive. A round where that player died
    but the bomb still won it counts.
22. **Weapon names in stories** are the names the game shows (AK-47),
    from a new `shown` table in `data/weapons.toml`. A kill by a knife or
    a grenade gets a sentence with no weapon.
23. **The eventful test demo's blind moved** from the CT who dies to the
    other CT, so the older tests keep one finding each; the blind-death
    case has its own scenarios.

## Tests (part 3)

- `csmango_engine/tests/decisions/mod.rs`: scenarios for every new rule,
  on both sides of every threshold, read from hand-written demos (the
  scenario runner now takes a demo and gear of its own), including the
  repeated-purchase case.
- `csmango_driver_demoparser/tests/demos.rs`: the Valve Mirage flags by
  kind pinned with the seven new ones: 4, 9, 10, 7, 0, 0, 3.
- `csmango_feature_replay/tests/replay.rs`: round 1 of the test demo is
  told in four tags and five sentences; every buy, plant and end fills
  its sentences.

Tried in the cloud box on the Valve Mirage demo: Review counts 131
flags (Decisions 17), round 1 reads "Pistol round, Opening kill to T,
Planted on A" with its sentences, and the first Decisions flag opens
round 2 told as "T full buy, CT eco". Screenshots 08 and 09 in the
project files.

## Not in part 3

- Reloading for A11.
- Stories for a whole match (only rounds), and tags in the round strip.
- Done and Saved marks, undo, the tune offer (RQ10, RQ11); set-aside
  flags still dotted on the timeline.
