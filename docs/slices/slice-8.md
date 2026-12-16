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

`docs/spikes/spike-c.md` does the same steps by hand in the game's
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
