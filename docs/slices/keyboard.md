# Keyboard: every screen, every list, and a palette

You asked on December 16, 2026 to "add lots of keyboard nav". This is
that build. The whole window can now be driven without the mouse: keys
for the screens, the lists and the replay, a palette that searches
everything the app can do, and a sheet that shows every key. It changes
how the window is driven and nothing about what the app knows: no
stored table, rule or threshold changed, and the schema version stays
where it was.

**None of this has run on Windows.** It was built and tried on the
cloud box, in a window drawn in software, with keys sent by a tool.
What to try on your PC is listed at the end.

## At the end of this build you can

- Press **Ctrl K** (or Ctrl P) anywhere and type: every command of the
  screen on show, every match in the library ("Open Mirage 13 : 0"),
  the topics and filters of the flags, the speeds, the Settings cards
  and the three looks. Arrows move, Enter does it, Esc closes.
- Press **?** to see every key on one card, grouped by where it works.
- Press **1** to **5** to go to Matches, Review, Deaths, Scoreboard and
  Settings, and **Ctrl B** to fold the sidebar.
- On Matches, move with **J K** or the arrows and open with **Enter**.
  Enter alone opens the newest match. **Ctrl O** picks demo files.
- On Review and Deaths, move through the list with **N P** (or J K, or
  the arrows) and play the picked moment again with **Enter**.
- On Review, say **R** or **W**, show every flag with **A**, switch to
  one at a time with **F**, and walk the topics with **T**.
- Move the replay: **Space**, **Left** and **Right** for five seconds,
  the comma and the full stop for a tick, **[ ]** or Shift with an
  arrow for a round, **Home** for its start, **-** and **=** for the
  speed, **Tab** for the players.

Screenshots are in the project files under `keyboard/` and not in the
repository, because they show Valve's radar art.

## The keys

| Where | Key | Does |
| --- | --- | --- |
| Anywhere | Ctrl K, Ctrl P | Search commands and matches |
| Anywhere | Ctrl B | Fold or unfold the sidebar |
| Anywhere | Ctrl O | Add demo files |
| Screens | 1 2 3 4 | Matches, Review, Deaths, Scoreboard |
| Screens | 5, Ctrl , | Settings |
| Screens | ? | Show every key |
| Screens | Esc | Close what lies over the screen |
| Lists | J, Down | Next row |
| Lists | K, Up | Previous row |
| Lists | Enter | Open the match, or play the moment again |
| Replay | Space | Play or pause |
| Replay | Left, Right | Back or on 5 seconds |
| Replay | , . | Back or on one tick |
| Replay | [ ], Shift Left, Shift Right | Previous or next round |
| Replay | Home | Start of the round |
| Replay | - = | Slower, faster |
| Replay | Tab | Show or hide the players |
| Review | N, P | Next or previous flag |
| Review | R, W | The flag was right, or wrong |
| Review | A | Show every flag |
| Review | F | One flag at a time, or the list |
| Review | T | Next topic |
| Deaths | N, P | Next or previous death |

## How it is built

**One table** (`keys.rs`, `SHORTCUTS`). A row is some keys, a scope,
what it does in words, and a `Do`: the one thing the window is asked.
The key bindings are made from the table, the sheet of keys is drawn
from it, and the palette lists it. A key cannot be bound and left off
the sheet, or shown and not bound.

**One action** (`Run`) carries the `Do`, and one handler on the window
receives it. `workspace/commands.rs` holds `run`, where a key and a
palette line that do the same thing end in the same arm.

**Scopes.** A key belongs to Anywhere, Screens, Lists, Replay, Review
or Deaths. A screen names the scopes that are live on it
(`scopes_on`), and the window's key context is built from those. While
the palette or the sheet is up, the screen's scopes are off, so a
letter typed in the palette is only a letter. The keys of Anywhere are
all held with Ctrl and work there too.

**The palette** (`palette.rs`) is the Kit's `Command`. Its lines are
made as it opens: first the keys of the screen on show, with the key
beside each, then what has no key of its own.

**The engine** gained, each with tests: `PlaybackCommand::Skip` (whole
seconds on or back, inside the round, playing or paused as it was),
`Faster` and `Slower` (one speed up or down, stopping at the ends), and
`place_after` with `ListStep` (the row a step leads to in a list).

**The lists** keep the picked row in view when a key moves past what
is on show, and Matches marks the row the keyboard is on.

## The calls made here

All of these are proposals until you have used it.

1. **Plain keys, no chords.** One press does one thing. Keys held with
   Ctrl are the ones that must work while typing in the palette.
2. **1 to 5 follow the sidebar's order.** With no match open, 2 to 4
   show "Nothing open yet".
3. **Up and down move in a list, left and right move in time.** That
   keeps both hands' habits: J K and N P for the list, arrows for
   either.
4. **Left and Right skip five seconds.** Far enough to pass a quiet
   stretch, near enough to land before the next fight. With Shift they
   go a round, as do the brackets.
5. **- and = step the speed.** An exact speed is a palette line
   ("Speed 0.25x").
6. **Enter opens.** On Matches it opens the row the keyboard is on,
   and the newest match before the keyboard has moved, since that row
   carries the filled button. On Review and Deaths it plays the picked
   moment again from its start.
7. **N and P now work on Deaths too**, with the same meaning as on
   Review.
8. **T walks the topics**: all flags, Positioning, Utility, Aim, and
   round again.
9. **Esc closes one thing**: the palette or the sheet, else the
   players over the map.
10. **Ctrl K and Ctrl P both open the palette**, since both habits are
    common. Pressing either again closes it.
11. **The palette shows what the screen is for first.** On Matches
    that is the matches themselves; elsewhere it is the screen's keys.
    Then come the open match's other commands, then every match, then
    Settings. A line about flags or deaths chosen from another screen
    goes to that screen first.
12. **Starting CS2 and recording have no key**, only palette lines
    ("Watch the picked death in CS2", "Record this match's clips"), so
    a slip of a finger cannot start the game.
13. **The three menus have no key of their own.** Whose flags, which
    kind and the speed are palette lines. A menu opened with the mouse
    takes the arrows and Enter, which the Kit gives it.
14. **Search is "contains", not fuzzy.** That is what the Kit's
    palette does. "mir" finds Mirage; "mrg" does not.
15. **Ctrl O opens the system's file window.** Where the system cannot
    show one, the app says so in a sentence on Matches and points to
    dropping the file.
16. **The sidebar gained Search and Keys**, each with its key beside
    it, so the two ways in are visible without knowing them. The line
    of hints under a list is now N, P, Space, Ctrl K and ?.
17. **Keys cannot be changed yet**, and nothing about them is kept in
    `settings.json`.

## Tests

In the engine: a skip moves whole seconds, keeps playing and stays
inside the round; faster and slower move one speed and stop at the
ends; a step in a list starts at the top, stops at both ends and comes
back from past the end.

In the app, its first tests, all over the table of keys: no key does
two things on one screen; every key is spelled the way GPUI reads
keys; every key is on the sheet and says what it does; every screen
has the keys that lead to the others.

The window itself was tried by hand in both looks, by sending every
key in the table and reading the screen: the list keys on Matches,
Review and Deaths, every replay key, the palette (typing, Enter, Esc,
a click beside it), the sheet, the sidebar fold, a look chosen through
the palette, and the keys again after a button or a menu had been
clicked.

## To try on your PC

1. Ctrl O: the file window has never opened on Windows.
2. The question mark, the brackets, the minus and the equals sign on
   your keyboard layout. They are bound as characters, which is right
   for a US layout and unproven for others.
3. Space after clicking a button. It played and paused here; a button
   that keeps the keyboard could take it on Windows.
4. Whether five seconds is the right skip.

## Not in this build

- Changing keys, and chords such as G then R.
- Tab moving through buttons on the screens that play the match. Tab
  shows the players there.
- Fuzzy search, and a palette that remembers what was used last.
- Keys for the three menus and for the Settings cards.
