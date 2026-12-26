CsMango
=======

Nothing is installed. Unzip the folder anywhere and run from it.
Windows may ask before running an unsigned program: choose "More info",
then "Run anyway".

csmango.exe
    The window. A rail of icons on the far left leads around it:
    Matches, Focus and Activity at the top, Search and Settings at the
    foot. Beside it, a panel shows the open match as a card (map,
    score, how much of it you have judged), its screens, and the newest
    other matches to switch to. The button at the rail's foot, or
    Ctrl B, folds the panel away. Settings has a tab for each of its
    cards.

    Matches is the opening page. Drop one or more .dem files anywhere
    on the window and each one is imported in the background: the page
    lists what is waiting and which stage the current demo is in, then
    the match itself with its map and score. Click a match to open it.

    An open match fills the panel: Review, Deaths & clips, Scoreboard
    and Notes, with how many flags and deaths there are.

    Review and Deaths show the match from above on most of the window:
    one dot per player with the name beside it, your own dot ringed,
    smokes, fires, flashes, grenades in the air, the bomb, how many are
    alive on each side and the last kills. Under the map is one row to
    move it: the bar to scrub through the round with marks for each
    death and the bomb, previous and next round, play and pause, a
    square for every round (click one to go there; a dot over it means
    a flag of the list is in that round), the players button and the
    speed. Tab or the players button lays both teams over the map with
    weapon, armor, money and health.

    Review lists the moments of the match that are worth a second
    look, the gravest five first, with "Show N more" for the rest. It
    flags deaths nobody traded, flashes that blinded a teammate, flashes
    and HE grenades that did nothing, dying in the same spot to the same
    angle again, and four things about aim: whiffed the duel, shot
    while moving, spray drifted off, and crosshair far from the enemy.
    Click a flag and the replay plays from five seconds before it, with
    what was measured written under the flag. N goes to the next flag
    and P to the one before. The thumbs, or R and W, say whether a flag
    was right or wrong: those answers are what the flags get tuned with.
    The two menus over the list pick whose flags and which kind; with a
    player picked, "This is me" makes the list open on your own flags
    from then on. Under Review in the panel, Positioning, Utility and
    Aim show the flags on that topic alone. The button at the right of
    the menus shows one flag at a time instead of the list.

    When the moment on show is a fight, the Aim view opens under the
    map: how far the crosshair was from the enemy's head, your speed
    with each bullet on it, the keys held, and the spray. "Replay
    slowly" plays the fight again at a quarter speed.

    Deaths lists every death of yours in the open match, once you have
    picked yourself in Review and pressed "This is me". Click a death to
    play the replay of it. "Watch in CS2" opens the game on that moment,
    and "Record clips" makes two videos of each death, one from your
    eyes and one from the killer's. Both need Steam open, CS2 closed,
    FACEIT's anti-cheat closed, and HLAE installed
    (github.com/advancedfx/advancedfx/releases). Recording has not been
    tried on a real PC yet: docs/history/slice-8.md in the repository
    says what to try and in which order. Clips are kept in the clips
    folder below.

    Scoreboard shows kills, deaths, assists, damage a round, headshots
    and KAST.

    Settings holds the look (the system's, Mango Cream or Mango Night),
    this PC's processor threads, memory and free disk, and what a frame
    costs next to the budget it has to fit in, with the frame-time
    check.

    Everything can be done from the keyboard. Ctrl K (or Ctrl P) opens
    a search over every command and every match: type a few letters,
    move with the arrows and press Enter. The question mark shows every
    key. The ones worth knowing first:

      1 to 5         Matches, Review, Deaths, Scoreboard, Settings
      Ctrl B         fold or unfold the panel
      Ctrl O         pick demo files to add
      J K, or arrows down and up a list
      Enter          open the match, or play the moment again
      N P            next and previous flag or death
      R W            the flag was right, or wrong
      A F T          every flag, one at a time, next topic
      Space          play or pause
      Left Right     five seconds back or on; with Shift, a round
      , .            one tick back or on
      [ ] Home       previous round, next round, start of the round
      - =            slower, faster
      Tab            the players over the map
      Esc            close what lies over the screen

    The keys with a letter or a number rest while the search is open,
    so typing there is only typing.

    A match imported with an earlier build has to be dropped on the
    window again before it opens.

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
    copied to the clipboard. Leave the window visible while it runs and
    close CS2 first, so the numbers are the app's own.

Update CsMango.cmd
    Fetches the newest build of main that GitHub made and puts it in
    this folder: it says which build you have, what changed since, closes
    CsMango, swaps the files and opens CsMango again. Settings, Updates
    in the app has a button that does the same, and shows which build
    this copy is. Nothing under %LOCALAPPDATA%\CsMango is touched.
    The new build is copied and checked beside the old one first, and
    if a file cannot be swapped the old build is put back whole. The
    build it replaces is kept in the previous-build folder here until
    the next update.
    GitHub only hands out builds to a signed-in account, so the first
    run needs to sign in: it uses the GitHub CLI (gh) if it is signed
    in, and otherwise asks once for a fine-grained token (Actions and Contents
    read-only on this repository), opens the page that makes one, and
    keeps it encrypted for your Windows account in
    %LOCALAPPDATA%\CsMango\github-token.txt.

Go back one build.cmd
    Puts back the build that the last update replaced, for when a new
    build is worse than the one before. Run it again to return to the
    newer one. If the older build then says that a newer CsMango has
    used this library, the newer build changed how the list of matches
    is kept: return to the newer one. Nothing is lost either way.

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

csmango.pdb, csmango_worker.pdb
    What a crash report needs to say which code led to the crash. Each
    goes with the program of the same name and the same build, in the
    same folder. Without them CsMango runs as before, and a crash is
    still written to logs\failures.txt, but only with the place where
    it ended.

What the app writes, all under %LOCALAPPDATA%\CsMango:
    library\              stored demos and their tables, from the import
    index.sqlite          the list of matches and imports. If it is deleted,
                          every match comes back from the library with the
                          day it was added, and the folders the app watches
                          are looked through again. An import that was
                          still waiting has to be added again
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
    logs\failures.txt     what went wrong, in words: a crash, or what the
                          worker said as it failed
    logs\recorder-run-*   the last five recordings, step by step: what the
                          app asked of Windows, Steam, HLAE and FFmpeg, and
                          what each answered. Folders are written as names
                          (<data>, <steam>) and players as numbers, to keep
                          your name out of it. recorder-try-* are the runs
                          that ended before the game was started
    spike-a-report.txt    the last frame-time report
