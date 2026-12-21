# Deeper UX: know you, Up next, repeats, verdicts, the flag on the map

On December 21, 2026 you asked for deeper UX ideas. The ideas doc
("CsMango: deeper UX ideas") ranked nineteen; you picked **1, 2, 7, 9
and 10**. This is that build.

**None of this has run on Windows.** It was built and tried on the
cloud box, in a window drawn in software.

## At the end of this build you can

- **Never press This is me (1).** At the start, and each time the list
  of matches changes, the app takes you to be the Steam account that
  last signed in on this PC (Steam's `config/loginusers.vdf`, the
  `MostRecent` entry, else the latest `Timestamp`). Without Steam, it
  takes the one player who is in every demo you imported (two matches or
  more). Matches says "Reviewing as darkness01, the account signed in to
  Steam. Not you?". **Not you?** forgets the guess and the app never
  guesses again; This is me still works as before.
- **Open on Up next (2).** Matches leads with one card: the newest match
  with flags of yours not judged yet, its result from your side, "8
  flags to look at", and **Start review**. Once every flag is judged it
  says "All caught up". When a match is imported while the app runs, a
  note in the bottom right corner says "Mirage is ready. 8 flags to look
  at." with **Review**, over every screen, for 20 seconds.
- **See repeats as one (7).** The queue puts flags of a kind together
  (the kind with the gravest flag first) and, inside a kind, the place
  it happened most first. The kind's header says "2 at CT Spawn" and has
  **Mark all** (all my mistake, all not on me). Rows say where it
  happened instead of your name over and over.
- **Judge in plain words (9).** The buttons read **My mistake** (R) and
  **Not on me** (W). After a verdict a line says what you said, with
  **Undo** (Ctrl Z). After "Not on me" it asks **Why?**: Teammate's job,
  Info play, Save round, The flag is wrong. After three "the flag is
  wrong" on one kind it offers **Loosen it**, which opens Settings on
  Thresholds.
- **See the flag on the map (10).** Picking a flag zooms the map to
  where its players move (up to 2.5x), fades everyone it is not about
  and names only them and you, draws a line from the enemy in the fight
  to the player, and for the untraded flags a ring at the rule's
  distance (750 u) with a line to the nearest teammate and its live
  distance. The moment loops from the lead-in to 1.5 s after the flag.
  **L** turns the loop off, **Z** the zoom; both show as buttons by the
  speed while a flag's moment is on the map.

## Calls made (all Claude's, change any)

1. Steam first, then "in every match". Several accounts (a smurf) are
   not handled yet: the guess is one account.
2. `CSMANGO_STEAM_FOLDER` names another Steam folder to read sign-ins
   from. It exists for tests and screenshots on a PC without Steam.
3. A guess is kept in settings with how it was found (`me_found`), so
   the line can say how. Pressing This is me clears that.
4. Up next counts your flags not judged, as the table's Reviewed column
   does. Before you are known it shows the newest match.
5. The ready note lasts 20 seconds and never pops up at start, only for
   a match that is new while the app runs.
6. Every flag now carries where it happened, as evidence ("Place: CT
   Spawn."), added by the rule runner. That changes every stored
   match's rule stamps, so stored matches catch up in the background
   once, as after a rule change. Callouts are spaced for reading ("CT
   Spawn", not "CTSpawn").
7. The queue order is now a kind at a time. Within a kind the order is
   the gravest first at each place, places by how often.
8. Verdict keys stay R and W. The reason is kept beside the verdict in
   `judgments.json` (`reason`), and older files read as before.
9. Three "the flag is wrong" on one kind before the offer to loosen it.
10. The spotlight shows while the replay is inside the flag's moment:
    zoom, fading and marks go away when you play or scrub out of it.
    Zoom is instant (no animation).
11. The ring and teammate line show only for flags that measured the
    nearest teammate (the untraded flags). The teammate distance on the
    map is the live flat distance at that frame; the tile keeps the
    rule's own number at the death.

## What to check on Windows

- Matches says "Reviewing as <your Steam name>" on first start.
- The ready note shows when CS2's replays folder brings a new match.
- Zoom and lines draw crisply at your display scale.
