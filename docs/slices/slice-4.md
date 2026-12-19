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

- Notes, bookmarks, dismissing a flag, habits: part 2.
- Seeing which flags a move adds or removes, as a list.
- Presets or per-map thresholds.

## Done when

You move a threshold on a match you played, the flag counts follow, and
after leaving Settings your other matches show the same thresholds'
flags when opened. Checked in the cloud box on the Valve demo; still
yours on your PC and your own matches.
