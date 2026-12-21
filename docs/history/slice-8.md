# Slice 8, part 1: clips of your deaths, from both players' eyes

You asked on December 15, 2026 for a clip from your view and one from
the enemy's view on each of your deaths, recorded from the demo, next to
the replay (feature list row MC19), and then to build it now and test it
later. This is that build. It plans the clips, writes the recorder's
commands, starts CS2 through HLAE, gathers the files, and lists your
deaths in a Clips tab where each one plays the replay of the same
moment.

**Nothing in the recorder has run against CS2.** The cloud box that
built this has no Windows and no game. Planning, the command files and
the window are tested; the launch and what the game does with the
commands are written from HLAE's documentation and are yours to try.
"How to try it" below is the order to do that in, and "What is assumed"
is where it is most likely to go wrong.

## At the end of this slice you can

- Open a match you played, press **This is me** on yourself in Review,
  and find every death of yours in the **Clips** tab beside it.
- Click a death: the replay plays from where its clips start, and the
  Aim view shows the fight you lost.
- Press **Watch in CS2** to open the game on that moment through your
  own eyes, with nothing recorded. It is the same launch the recorder
  uses, so it is the first thing to try.
- Press **Record this match's clips**: CS2 opens, plays each death once
  from your eyes and once from the killer's, and closes. The clips are
  MP4 files in the `clips` folder of the data folder, and **My view**
  and **Killer's view** open them in your video player.

Screenshots are in the project files under `slice-8/` and not in the
repository, because they show Valve's radar art.

## How to try it

On the Windows PC, with CS2 installed through Steam and the game closed:

1. Close FACEIT's anti-cheat. Install HLAE from
   https://github.com/advancedfx/advancedfx/releases with its installer,
   and let it install FFmpeg when it offers to.
2. Drop a demo of a match you played on the window, open it, pick
   yourself in Review and press This is me.
3. In Clips, click a death, then **Watch in CS2**. The game should open
   without a server list (it runs with `-insecure`), load the demo, jump
   to a few seconds before the death and show your view.
4. Close the game. Press **Record this match's clips** and leave the PC
   alone until the game has closed by itself.
5. Say what happened at each step. If something fails, the sentence the
   app shows under the record button, and whatever the game's console
   printed in red, are the two things worth pasting.

If HLAE or CS2 is not found, their places can be written into
`settings.json` in the data folder, under `clips`: `hlae_folder` and
`game_folder` (the folder of `cs2.exe`).

## What is assumed

Each line is a guess that the first run confirms or refutes. They are in
the order the run meets them.

| Assumed | In | If it is wrong |
| --- | --- | --- |
| HLAE starts CS2 with its hook from the command line: `-customLoader -noGui -autoStart -hookDllPath <x64\AfxHookSource2.dll> -programPath <cs2.exe> -cmdLine "..."` | `hlae_arguments` | The game does not start, or starts without `mirv_` commands. The arguments change |
| Steam's folder is in the registry under `HKCU\Software\Valve\Steam`, and CS2 is in one of the libraries of `libraryfolders.vdf` | `recorder.rs` | "CsMango could not find CS2". Set `game_folder` |
| The game executes `+exec csmango/record` from `game\csgo\cfg` | `cfg_folder` | Nothing happens after the menu. The folder changes |
| A command scheduled with `mirv_cmd addAtTick` before `playdemo` survives the demo loading and fires at the demo's tick 16 | the entry file | The demo plays from its start and nothing is recorded. The run needs another way to wait for the demo |
| `mirv_cmd addAtTick` works in CS2 at all (the wiki's CS2 page only points to the older game's) | every pass file | Same. The fallback is CS Demo Manager's plugin |
| `demo_gototick` from a config file lands where asked and the demo keeps playing | pass and stop files | Clips of the wrong moment, or a paused game until the limit stops it |
| `spec_player "<name>"` puts a first-person view on that player during a demo, and the view stays on a dead player's body or killer in a watchable way | look files | Both clips show the same view. The view is set another way |
| `mirv_streams record name/fps/start/end` and an FFmpeg setting named in `mirv_streams settings add ffmpeg` write `video.mp4` under the take's folder | entry and look files | No files: "The game left no file for N". The recorder looks three folders deep for any MP4, so the exact folder does not matter |
| `mirv_cmd clear` inside a file that a scheduled command executed is safe | pass files | The second pass never starts: only your own views are recorded |
| Two seconds of demo after the last clip are enough for the encoder before `quit` | the last stop file | The last clip is cut short or missing |
| `tasklist` and `taskkill` are on the path and see `cs2.exe` | `recorder.rs` | The app waits for the limit, or cannot stop a hung game |

`docs/history/spike-c.md` does the same steps by hand in the game's
console. It is the way to find which line failed when a run does.

## How it is built

**The trigger list** (`clips.rs` in the engine) says what is recorded
without being asked, one line each: every death of yours, and the
whiffed duel flag. A flag on a death shares the death's clip, because a
clip belongs to a moment and not to a finding.

**The planner** (`plan_clips`) is a pure function from the match's
model, the flags, the player and the clip settings to a list of clip
requests. Each request names the round, what it hangs on (a kill's place
among its round's kills, never a tick), whose eyes, and the first and
last tick. A death gives two requests over the same ticks.

**The passes** (`recording_passes`) deal the clips into runs through the
demo. Two clips of the same ticks cannot be recorded in one run forwards,
so your views are the first pass and the killers' the second. Within a
pass the recorder skips ahead to a clip more than three seconds away and
plays on to a nearer one.

**The recorder** is a driver behind `RecorderDriver`. The HLAE one
(`csmango_driver_os`) writes one small config file per step, so that
every command the game runs at a tick is a bare `exec` and no name or
path is quoted inside another command. It starts HLAE, waits for
`cs2.exe` to appear and to go, stops the game past its time limit, and
moves each take's MP4 to the clip's own name.

**The clips feature** (`csmango_feature_clips`) plans a stored match for
the player you said you are, turns the plan into the list's lines, and
runs the recorder. The plan reads the whole match, ticks and all, since
a clip's length follows the duel; that is the same read the rules use.

**The window** has a Clips tab beside Review. The store thread plans,
unpacks the demo, and hands a run to a thread of its own that reports
back when the game has closed.

## The calls made here

All of these are proposals until you have tried it.

1. **Every death of yours is recorded**, not only whiffed duels. Your
   first clip decision named lost duels with missed shots; "when I die"
   reads wider. The whiffed duel trigger stays in the list and shares
   the death's clip. Either trigger can be switched off in
   `settings.json` (`clips.triggers_off`).
2. **Both views cover the same ticks**, so they can later be shown side
   by side.
3. **Length.** A clip starts three seconds before the duel began, never
   less than four seconds and never more than twelve before the death,
   and ends two seconds after it. These are the defaults proposed with
   MC15. On the pro demo the median duel lasts a third of a second, so
   five clips in six are exactly six seconds long.
4. **A clip stays inside its round.**
5. **120 frames a second**, x264 at quality 18. A setting
   (`clips.frames_per_second`).
6. **The recorder starts when you press the button.** Running by itself
   when CS2 closes and the PC is idle is not built yet.
7. **It refuses to start while CS2 is open**, and never stops a game it
   did not start except past its own time limit.
8. **The time limit** is three minutes for the launch plus twenty times
   the clips' length. Past it the game is stopped and finished clips
   are kept.
9. **A player whose name holds a quote or a semicolon is skipped**, and
   the run says so. Naming players by their slot is the fix once the
   game's own numbering is known.
10. **Clips open in your video player.** The player panel with fades and
    slow motion is not built yet.
11. **A clip's file is named by match, player, round, kill and view**,
    so recording again replaces it and a re-decode does not orphan it.
12. **The demo is unpacked** into the `recording` folder of the data
    folder for a run and removed after it. The recorder is asked
    whether it can start before anything is unpacked, so a refused run
    leaves nothing behind. A demo unpacked for Watch in CS2 stays until
    the app next starts, because the game is still playing it.
13. **No stored table was added.** The plan is worked out when the Clips
    tab asks, from the stored match.

## Measured

Release build, 4-core cloud box, the pro demo (HLTV Inferno, 23 rounds):
the player marked as "me" died 15 times, which plans 29 clips (one death
has no killer) and 177 seconds of video. Of 126 lost duels in the match,
21 lasted over a second from first sight or first bullet to the death.

Recording time, file sizes and what a run costs on a real PC are not
known.

## Tests

- `tests/clips.rs` in the engine: fourteen tests of the planner (both
  views over the same ticks, the least and the most before a death, the
  round's edges, a death nobody dealt, a flag sharing a death's clip, a
  trigger switched off), the trigger list's promises, file names, the
  passes, the time limit, the checks before a run, and settings from an
  older file.
- `tests/recorder.rs` in the OS driver: the config files line by line,
  a name that would break a command, the watch files, HLAE's arguments,
  and reading Steam's folder, its libraries and the task list.
- `tests/clips.rs` in the clips feature: planning a stored match,
  the list's lines and wording, a run against a recorder double, and
  refusing while the game is open without unpacking a demo.
- The replay feature: going to a moment shows its fight without a flag.

## Not in this part

- Recording by itself when CS2 closes and the PC is idle, the pause when
  you come back, and the persisted queue of runs.
- A check of each clip's frame count, and the disk cap.
- The clip player panel: fades, slow motion, the two views side by side.
- Installing HLAE and FFmpeg on demand, and CS2's own `startmovie` as a
  fallback.
- A settings page. The clip settings are in `settings.json`.
- Log events for recording runs.

## Done when

The spec's test for this slice: you drop a match you played, leave the
PC with CS2 closed, and come back to clips of your deaths. This part is
done when a run you start by hand leaves both views of each death as
files that play, and the replay of each opens from the same list.

# Part 2: set up, record by itself, play inside the app

You asked on December 19, 2026 how to see the recordings and how to
bake recording into the app, and picked "Build all three now": one-click
setup, recording by itself after an import, and a player inside the app
with both views side by side. Like part 1, **none of it has run on
Windows or against CS2**; the cloud box tried the player with test
videos made by FFmpeg.

## What you can do now

- **Set up recording.** Until recording is set up, the Clips screen
  shows one button, **Set up recording**. It downloads HLAE's portable
  zip (the newest release on GitHub) and FFmpeg (BtbN's Windows build),
  and keeps them in `tools\hlae` in the data folder, FFmpeg at
  `tools\hlae\ffmpeg\bin\ffmpeg.exe`, where HLAE looks for it. Nothing
  is installed in Program Files and no installer runs. While it works
  the button reads "Downloading HLAE and FFmpeg"; at the end a sentence
  says whether it worked. Pressing it again replaces the copy whole.
- **Record by itself.** Each match imported after this is queued
  (`clip_queue.json` in the data folder). Every 30 seconds the app
  looks: when the queue holds a match, recording is set up, you have
  said who you are, CS2 is not running and the PC has had no key press
  or mouse move for 5 minutes, it records the first match's clips as
  **Record clips** would. Under the Clips heading a line says what the
  queue waits for, such as "1 match waits to be recorded once CS2 is
  closed." Settings file keys: `clips.record_by_itself` (on) and
  `clips.idle_minutes` (5).
- **Play here.** A death whose clip is recorded has **Play here**: both
  clips play side by side over the map, yours on the left and the
  killer's on the right, on one clock. Play or pause (Space), a frame
  back or on (`,` and `.`), from the start, and 0.25x, 0.5x or 1x.
  Escape or the cross closes it. **My view** and **Killer's view** still
  open the files in your own video player.

## How to try it on Windows

1. Open the Clips screen of any match and press **Set up recording**.
   Report the sentence that follows, and whether
   `%LOCALAPPDATA%\CsMango\tools\hlae\HLAE.exe` is there.
2. Press **Watch in CS2** on a death (part 1, step 1). This is the
   first launch through the downloaded HLAE.
3. Press **Record clips**, wait for CS2 to close, then **Play here** on
   a death. Say whether both views play, and how smooth.
4. Import a new demo, close CS2 and leave the PC alone for 5 minutes.
   Report whether CS2 opened by itself and the clips appeared.

## What is assumed

| # | Assumption | If it is wrong |
|---|---|---|
| P1 | HLAE's GitHub release has a portable zip whose name starts with `hlae` and ends with `.zip`, holding `HLAE.exe` | Setup says it could not download; set `clips.hlae_folder` to an HLAE installed by hand |
| P2 | HLAE finds FFmpeg at `ffmpeg\bin\ffmpeg.exe` inside its own folder | Recording gives no MP4; FFmpeg would need to be named in HLAE's settings |
| P3 | `GetLastInputInfo` is a fair measure of "the PC is left alone" | Recording starts while you watch a film without touching the mouse |
| P4 | A queued match is tried once: it leaves the queue after a run, whether or not every clip came out | A failed run is not retried by itself; **Record clips** still is |
| P5 | Clips read back at 384 x 216, 30 frames a second, held in memory (about 60 MB a view for a 6 s clip) | Pictures look soft at full size; the numbers are constants in `video.rs` |

## The calls made here

All are Claude's proposals until you review them.

1. HLAE and FFmpeg go in the app's own data folder, not Program Files:
   no administrator rights, and removing the app removes them.
2. The newest HLAE release is fetched each time, not a pinned version:
   CS2 updates often break older HLAE builds.
3. FFmpeg is BtbN's GPL build for Windows, a widely used build that is
   published as a plain zip at a fixed address. Only `ffmpeg.exe` is
   kept.
4. A setup writes into `hlae.new` and swaps it in whole, so a failed
   download leaves the last good copy.
5. The app looks every 30 seconds; a run waits for 5 idle minutes.
6. Recording by itself is on by default, as you asked for recording
   after import. Only matches imported after this build are queued.
7. Once a run has started it is not stopped when you come back; it ends
   when CS2 closes, as any run does.
8. The player decodes through the same FFmpeg, as raw frames over a
   pipe, so the app needs no video library of its own.
9. Clips are read whole into memory, small, so stepping back a frame is
   instant. The clip's sound is not played.
10. The player takes the map's place while open; the Aim view stays
    under it, so the fight's numbers are beside the video.

## Tests

- Engine: `recorder_setup.rs` (which archive and files are kept, a
  failed download installs nothing), `auto_record.rs` (each fact that
  holds a run back, in order, and the line it gives), `clip_clock.rs`
  (speeds, the end, frames still being read, steps).
- OS driver: `tools.rs` (a setup replaces the last copy whole, names
  that climb out of the folder are dropped, a clip read back at the size
  and rate asked, a file that is not a clip gives no frames; the last
  two need FFmpeg on the path and pass without it).

# Finding the clips (December 19, 2026)

You could not find the clip controls on Windows: Settings had no
recording section, and nothing in the sidebar said "clips". The controls
were all on the Deaths screen (it was called Clips before the declutter).
Two changes make them easier to reach:

- **Settings has a Clips card, first.** It holds **Set up recording**
  (or "Ready" once HLAE and FFmpeg are there), **Record by itself** with
  On and Off (it writes `clips.record_by_itself`), and a line that says
  where the clips are: open a match, go to Deaths & clips (key 3), **Record
  clips** over the list, pick a death, **Play here**. The palette has
  "Settings: Clips". The Deaths screen keeps its own buttons.
- **The sidebar entry reads "Deaths & clips"**, and so does the palette's
  "Go to Deaths & clips", so typing "clip" finds it.

Calls made here, Claude's proposal: the card goes first in Settings
because recording needs a one-time setup there; the idle time stays a
settings-file value (5 minutes) shown in the sentence, not a slider.

# CS2 stopped with "Failed to connect with local Steam Client process" (December 19, 2026)

Your first real recording run on Windows stopped there. The cause: the
recorder started CS2 through HLAE's custom loader, which starts
`cs2.exe` directly. When Steam starts a game it hands it the app ID in
environment variables; without them the game cannot find the Steam
client and quits. HLAE's own CS2 launcher (`hlae/LaunchCs2.cs` in
advancedfx) sets `SteamPath`, `SteamClientLaunch=1`, `SteamGameId=730`,
`SteamAppId=730` and `SteamOverlayGameId=730`; the custom loader sets
none of them. CsMango now sets the same five on HLAE, which passes its
environment on to the game.

Steam itself also has to be open and signed in. Record clips and Watch
in CS2 now check for `steam.exe` first and, when it is not running, say
"Steam is not open" instead of starting a game that would quit.

# Stretch 4:3 clips to wide (December 19, 2026)

You play stretched 4:3 and want clips to look like your game. CS2
renders 4:3 and your screen stretches it, so HLAE records 4:3. Settings,
Clips has a new switch, **Stretch 4:3 to wide** (off until you turn it
on; settings key `clips.stretch_to_wide`). When on, FFmpeg widens every
frame to 16:9 at its own height before encoding
(`-vf scale=trunc(ih*16/9/2)*2:ih,setsar=1`): 1280x960 becomes
1706x960. A frame that is already 16:9 keeps its size. Clips already
recorded are not changed. Your other video settings (resolution,
quality) come from your own CS2 config, which CsMango does not touch.

# No black bars, and a full-screen player (December 20, 2026)

You asked for FFmpeg to get rid of the black bars by itself, and for the
in-app player to go full screen with one view at a time.

- **Fill 16:9, on by default.** This replaces the stretch switch above.
  A stretched 4:3 game records either as a 4:3 frame or as 4:3 between
  black bars in a 16:9 frame. After each recording run, FFmpeg's
  `cropdetect` reads the whole clip and finds the bars (anything at or
  below 24 of 255 brightness, kept only when a bar is at least 2% of the
  frame). The clip is then re-encoded with the same x264 settings, cut
  free of the bars and widened to 16:9 at its own height. A clip that
  already fills 16:9 is not touched, a wider one is never squeezed, and a
  clip that cannot be filled is kept as recorded. Settings key
  `clips.fill_wide`, switch "Fill 16:9" in Settings, Clips.
- **Full screen.** The player's new button, or **F** on Deaths & clips,
  puts the window in full screen with the player over everything, one
  view at a time. **Tab** or the two buttons at the top switch between
  your view and the killer's. **Esc** or **F** comes back. In full screen
  the clips are read again at 640x360 (the side-by-side player reads
  384x216), which keeps both views of a six-second clip at about 330 MB.

- **No demo bar in clips.** Before each take the recorder runs
  `mirv_panorama panelStyle panelId=HudDemoController opacity=0`, which
  makes CS2's demo playback bar see-through (HLAE 0.37.6 and newer).
  Watch in CS2 keeps the bar.

Calls made here, Claude's proposal: the 2% and 24-of-255 thresholds, the
640x360 full-screen size, and Tab for the view switch.

# Sharper clips in the app, and N / P in full screen (December 21, 2026)

You said the clips looked very low quality in the app, and asked for a key
to go to the next clip in full screen.

- **Sharper.** The player used to read each clip at 384x216 side by side
  and 640x360 in full screen, as raw pixels, to keep memory down. It now
  reads at 1280x720 side by side and 1920x1080 in full screen, and keeps
  each frame as a JPEG (FFmpeg `image2pipe` with `mjpeg`, quality 3 of 31)
  instead of raw pixels. A 1080p frame is about 100 KB as JPEG against
  8 MB raw, so a six-second clip at 30 fps stays around 20 MB a view.
  The recorded files themselves never changed: only what the app shows.
- **N and P in full screen.** In full screen, **N** plays the next death
  that has a clip and **P** the one before, without leaving full screen.
  The view you were on (yours or the killer's) carries over. Outside full
  screen N and P move through the list as before.

Checked headless with FFmpeg test clips: both sizes play, N and P step
through clips in full screen, and the app stayed under 400 MB.

Calls made here, Claude's proposal: 720p and 1080p, JPEG quality 3, and
N / P skipping deaths with no clip.
