CsMango, slices 0 and 1
=======================

Nothing is installed. Unzip the folder anywhere and run from it.
Windows may ask before running an unsigned program: choose "More info",
then "Run anyway".

csmango.exe
    The window. It shows a test scene (ten dots over a stand-in radar
    image), this PC's processor threads, memory and free disk, and what a
    frame costs next to the budget it has to fit in.

Run Spike A.cmd
    The frame-time check. The window opens, measures for about 30 seconds,
    closes itself, and the report is shown and copied to the clipboard.
    Paste it into the project chat. Leave the window visible while it runs
    and close CS2 first, so the numbers are the app's own.

Parse a demo.cmd
    Drag one or more .dem files onto it. The worker prints each demo's map,
    game build, rounds, players and how long reading it took.

Import a demo.cmd
    Drag one or more .dem files onto it. The worker stores each demo in
    the library with its tables, reads them back, and prints what was
    stored, how large it is and how long each stage took. Dropping the
    same demo again reports that it is already there.

What the app writes, all under %LOCALAPPDATA%\CsMango:
    library\              stored demos and their tables, from the import
    logs\csmango.log      numbers only: this PC's size and frame times
    spike-a-report.txt    the last frame-time report
