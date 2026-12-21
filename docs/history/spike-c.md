# Spike C: can HLAE record a clip of a duel, and what does it cost?

Slice 8 records your deaths in the game itself, while CS2 is closed and
the PC is idle. Each death gets two clips over the same ticks: one from
your view and one from the view of the player who killed you. Before any
of that is built, this spike answers six questions that only a Windows PC
with CS2 can answer. It is done by hand, once, and takes about forty
minutes.

1. Does HLAE record CS2 demo playback at 120 frames a second on your PC?
2. Is capture frame by frame, so that a slower PC only takes longer, or
   in real time, so that a slower PC drops frames?
3. How long does one clip take, start of the game to finished file?
4. Can a command be scheduled at a demo tick, and how close to the tick
   does the recording start and stop?
5. Are the first frames clean when recording starts a second after a
   jump to a tick?
6. Can the view be put on a named player by a command, so that the same
   ticks are recorded once from your view and once from the killer's?

Since this was written the app does these steps itself: the Clips tab
has "Watch in CS2" and "Record this match's clips"
(`docs/history/slice-8.md`). Try those first. This page is for finding
out by hand which step fails when they do, and for the measurements the
app does not take yet.

Nothing here was run: the cloud box has no Windows and no CS2. The
commands are from the HLAE wiki as it stood in December 2026. Where a
step does not match what you see, say what you saw; that is a result.

## Safety

- Close FACEIT's anti-cheat first. Never run HLAE while it is open.
- Start CS2 only through HLAE's own launcher, with `-insecure` in its
  launch options. That keeps the game off VAC-secured servers, and it is
  how the recorder will always start it.
- Do not join a server from that game. Close it when you are done.

## Set up

1. Install HLAE from https://github.com/advancedfx/advancedfx/releases
   with its installer, and let it install FFmpeg when it offers to.
2. Pick a demo of a match you played and note its path. Pick a moment in
   it, such as a death of yours, and note the tick. The app's Aim view
   readout and the replay show where you are in a round; the demo's own
   tick is what `demo_gototick` takes, and the in-game demo bar shows it.
3. In HLAE: File, Launch CS2. Add `-insecure -novid -console` to the
   launch options and note the resolution you launch at.

## Record one clip at 120

In the game's console, with your own path and tick in place of the
examples (start two seconds before your moment):

```
playdemo "C:\path\to\your.dem"
demo_pause
demo_gototick 20000
mirv_streams record name "C:\csmango-spike-c\run120"
mirv_streams record fps 120
mirv_streams record screen enabled 1
mirv_streams settings add ffmpeg spikeC "-c:v libx264 -preset fast -crf 18 {QUOTE}{AFX_STREAM_PATH}\video.mp4{QUOTE}"
mirv_streams record screen settings spikeC
```

Then, with a stopwatch running from the first line to the second:

```
demo_resume; mirv_streams record start
mirv_streams record end; demo_pause
```

Let about ten seconds of the demo go by between the two.

If the FFmpeg preset line is refused, leave the two preset lines out.
HLAE then writes a folder of TGA pictures, which answers the same
questions with more disk.

## Record the same clip at 60

Repeat from `demo_gototick` with `run60` as the name and
`mirv_streams record fps 60`.

## Record the same moment from the killer's view

Every death is recorded twice, so the recorder has to choose whose eyes
the game looks through. These two commands are the ones the older game
used and were not checked against CS2; whether they work in a CS2 demo
is the question. Use the killer's name as the scoreboard shows it:

```
demo_gototick 20000
spec_player "the killer's name"
mirv_streams record name "C:\csmango-spike-c\run120-killer"
mirv_streams record fps 120
demo_resume; mirv_streams record start
mirv_streams record end; demo_pause
```

If the view is not through the player's eyes, try `spec_mode` with 1, 2
and 4 and say which number gives first person.

Then jump back and do the same with your own name and `run120-me`. Note
three things: whether the view went to the named player at all, whether
it stayed on the killer after you died (the game likes to move the view
when the watched player dies, and your own clip must stay on you for the
seconds after your death), and whether a name with spaces or odd
characters is accepted. If names fail, try `spec_player` with the
number the `status` command prints for that player.

## Schedule by tick

The recorder has to start and stop on its own. The wiki's CS2 page for
`mirv_cmd` points to the older game's page, so whether this works in CS2
is itself the question:

```
demo_gototick 20000
mirv_cmd clear
mirv_cmd addAtTick 20064 mirv_streams record start
mirv_cmd addAtTick 20704 mirv_streams record end
demo_resume
```

That asks for a ten second clip (640 ticks) starting one second after
the jump.

## What to send back

Paste into the project chat, for each of the runs:

- your GPU, CPU and the resolution;
- the stopwatch time, and how long the demo itself ran (ten seconds if
  capture is real time, and the stopwatch is longer if it is frame by
  frame);
- the video's length and frame count. With FFmpeg on the path:
  `ffprobe -v error -count_frames -select_streams v:0 -show_entries stream=nb_read_frames,r_frame_rate,duration "C:\csmango-spike-c\run120\...\video.mp4"`.
  Ten seconds at 120 should be 1,200 frames;
- whether the first frames show anything wrong: a frozen picture, a
  half-loaded map, missing players, a jump;
- for the scheduled run: whether it started and stopped on its own;
- for the two views: whether each clip shows the right player's view
  from the first frame to the last, and what your own clip shows after
  the death;
- anything HLAE or the console printed in red;
- how long CS2 took from the launcher to the demo playing.

One of the video files itself helps too, if you can attach it.

## What each answer decides

| Answer | Decides |
| --- | --- |
| 120 holds, frame by frame | Clips are 120 frames a second on any PC, and the planner only estimates time |
| Real time, and 120 drops frames | The planner lowers the rate toward 60 on a PC that cannot hold it |
| `mirv_cmd` schedules in CS2 | The recorder needs nothing installed in the game |
| It does not | The recorder uses CS Demo Manager's plugin, which reads a file of actions and has one build per CS2 version |
| Dirty first frames | Capture starts earlier than a second before the first kept frame, or the first frames are cut |
| The view follows a named player | Each death is two recordings of the same ticks in one launch, about twice the time and disk |
| It does not, or it leaves a dead player | The recorder sets the view another way (a camera fixed to the player through HLAE), or your clip ends at the death |
| Launch time | Whether clips of one match are batched into one launch, as planned, matters more or less |
