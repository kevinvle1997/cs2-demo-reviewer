CsMango, slices 0 to 3
=======================

Nothing is installed. Unzip the folder anywhere and run from it.
Windows may ask before running an unsigned program: choose "More info",
then "Run anyway".

csmango.exe
    The window. Drop one or more .dem files anywhere on it and each one
    is imported in the background: the left panel lists what is waiting
    and which stage the current demo is in, then the match itself with
    its map and score. Click a match to open it. The middle of the
    window replays it from above: one dot per player, play and pause,
    five speeds, a bar to scrub through the round, and buttons for the
    previous and next round. Around the radar: marks under the bar for
    each death and the bomb, the last kills over the corner, smokes,
    fires, flashes, grenades in the air and the bomb on the map, and
    under it both teams with weapon, armor, money and health. The
    Scoreboard button shows kills, deaths, assists, damage a round,
    headshots and KAST.

    Under the library is the review queue: the moments of the open
    match that are worth a second look, the gravest first. For now it
    flags deaths nobody traded, flashes that blinded a teammate, flashes
    and HE grenades that did nothing, and dying in the same spot to the
    same angle again. Click a flag and the replay plays from five
    seconds before it, with what was measured written under the flag.
    N goes to the next flag and P to the one before. The two buttons at
    the top step through the players and the kinds of flag; with a
    player picked, "This is me" makes the queue open on your own flags
    from then on. Flags are also the violet squares under the bar.

    Four flags are about aim: whiffed the duel, shot while moving,
    spray drifted off, and crosshair far from the enemy. Click one, or
    a death nobody traded, and the Aim view under the replay shows that
    fight: how far the crosshair was from the enemy's head, your speed
    with each bullet on it, the keys held, and the spray. The comma and
    the full stop step one tick back and on, and "Replay at 0.25x"
    plays the fight again slowly. Press R if a flag was right and W if
    it was wrong: those answers are what the flags get tuned with. With
    a player picked, the queue also shows how many of their bullets
    were fired standing still and how many landed.

    A match imported with an earlier build has to be dropped on the
    window again before it opens.

    The Clips tab beside Review lists every death of yours in the open
    match, once you have picked yourself in Review and pressed "This is
    me". Click a death to play the replay of it. "Watch in CS2" opens
    the game on that moment, and "Record this match's clips" makes two
    videos of each death, one from your eyes and one from the killer's.
    Both need CS2 closed, FACEIT's anti-cheat closed, and HLAE installed
    (github.com/advancedfx/advancedfx/releases). Recording has not been
    tried on a real PC yet: docs/slices/slice-8.md in the repository
    says what to try and in which order. Clips are kept in the clips
    folder below.

    The right side still shows this PC's
    processor threads, memory and free disk, and what a frame costs next
    to the budget it has to fit in.

    A demo that cannot be imported stays in the list with the reason.
    "Clear failed imports" removes those lines.

    Radar pictures are not shipped. The first time a match is opened
    the app downloads them once from the awpy-data project on GitHub
    (3 MB, all maps) and keeps them in the maps folder below. Until they
    arrive, or without internet, the replay draws on a plain grid. A
    picture you put there yourself as <map name>.png is never replaced.

Run Spike A.cmd
    The frame-time check. The window opens with the test scene, measures
    for about 30 seconds, closes itself, and the report is shown and
    copied to the clipboard. Paste it into the project chat. Leave the
    window visible while it runs and close CS2 first, so the numbers are
    the app's own.

Parse a demo.cmd
    Drag one or more .dem files onto it. The worker prints each demo's map,
    game build, rounds, players and how long reading it took.

Import a demo.cmd
    Drag one or more .dem files onto it. The worker stores each demo in
    the library with its tables, reads them back, and prints what was
    stored, how large it is and how long each stage took. Dropping the
    same demo again reports that it is already there. The window finds
    demos imported this way the next time it starts.

csmango_worker.exe
    The program that reads demos. The window starts it for every import
    and stops it if it hangs, so keep it in the same folder as
    csmango.exe.

What the app writes, all under %LOCALAPPDATA%\CsMango:
    library\              stored demos and their tables, from the import
    index.sqlite          the list of matches and imports; safe to delete,
                          it is rebuilt from the library
    maps\                 radar images, one per map
    settings.json         which player you are, and how clips are cut
    judgments.json        the flags you said were right or wrong
    clips\                recorded clips, one MP4 file each
    recording\            a demo unpacked for the game while its clips
                          are recorded; emptied when the app starts
    csmango.lock          held while the window is open, so that only
                          one window uses the library at a time
    logs\csmango.log      numbers only: this PC's size, frame times,
                          how long imports and opening a match took
    spike-a-report.txt    the last frame-time report
