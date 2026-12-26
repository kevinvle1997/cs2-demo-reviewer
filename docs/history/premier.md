# Premier downloads

CsMango finds your new Premier and Competitive matches through Steam,
downloads their demos from Valve and imports them, with no click. You asked
for it ("yes to both", with the FACEIT list), and earlier chose the route:
a helper that uses the Steam app already running on your PC, so CsMango
never holds your Steam password, and the share-code chain to reach past the
last eight matches.

## How a look goes

1. **The last eight.** The Steam helper,
   [boiler-writter](https://github.com/akiver/boiler-writter) (MIT, the one
   CS Demo Manager uses), asks CS2's game coordinator for your recent
   matches and writes the answer to a file. CsMango reads that protobuf
   message itself (`game_coordinator.rs`); no protobuf crate is added.
2. **Further back, if you give three things.** A Steam Web API key, your
   game authentication code and one share code. CsMango asks
   `ICSGOPlayers_730/GetNextMatchSharingCode` for the code after the newest
   one it knows, up to 60 a look, and asks the helper for each match the
   last eight don't hold. The next look goes on from the newest code.
3. **Each new match.** Its demo address is checked (`replayN.valve.net`,
   `/730/<numbers>.dem.bz2`, nothing else), downloaded over plain http as
   Valve serves it, and saved to `downloads/premier` in the data folder
   under Valve's own file name. The import queue takes it from there, and
   the file is deleted once the import is done.
4. **What is settled** is kept in `premier.json`: downloaded, Wingman (four
   players or fewer, skipped) or no demo. A match whose demo isn't up yet
   waits up to a day; past 30 days Valve has deleted it.

## When it looks

60 seconds after start, 5 minutes after CS2 closes, then every 3 hours, or
every 20 minutes while a demo is still waiting. Only with CS2 closed and
Steam open: the game coordinator answers one client at a time, and Steam
shows your friends that you are in CS2 for the few seconds the helper runs.
**Look now** in Settings > Premier looks at once.

## Calls made (Claude's, all easy to change)

- Competitive matches come with Premier: the game coordinator lists both
  and nothing in its answer tells them apart reliably.
- The helper is downloaded from npm (`@akiver/boiler-writter` 1.7.0, the
  package CS Demo Manager installs) when you press **Set up**, not shipped
  in the build.
- The key, the code and the share code are kept in `settings.json` on your
  PC and sent only to `api.steampowered.com`. They never reach a log.
- A record that doesn't read is set aside and a new one started; the worst
  case is a demo downloaded twice, which the import recognises.

## Not checked yet

The helper has never run against a real Steam: the cloud box has no Steam
and no CS2. The tests run against hand-written answers in the formats the
helper and the Web API document. Steam's real answers, the replay host's
compression and the helper's exit codes on Windows need one look on your
PC.
