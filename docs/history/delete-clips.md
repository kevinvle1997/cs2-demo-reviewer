# Deleting clips to save space

On December 24, 2026 you asked for an easy way to delete old clips to save
space, "like a trash can icon next to clips". This is that build.

**None of this has run on Windows.** It was tried on the cloud box with
stand-in clips made by FFmpeg.

## Where it is

- **Deaths & clips**: every death with a recorded clip has a trash can
  beside its film mark. One click deletes both views (yours and the
  killer's). The open row has a Delete button too. The trash can at the top
  deletes every clip of the match, after one more click to confirm.
- **Peeks**: a peek with a recorded clip has the same trash can. A peek that
  ended in your death is shown by that death's clip, so deleting one deletes
  the other; the open row says "shared with your death".
- **Settings > Clips > Disk space**: how many clips there are and how much
  disk they take, how many are over 30 days old, and Delete old and
  Delete all, each with a confirm that names the count and size.

## Calls made (Claude's, yours to change)

- One clip's trash deletes at once, with no confirm: a clip can be recorded
  again from the demo with Record clips. Deleting many asks first.
- Deleted means deleted, not moved to the Recycle Bin, since the point is
  the space.
- "Old" is by when the clip file was written, which is when it was
  recorded, not the match's date. 30 days is a constant
  (`OLD_CLIP_DAYS` in `csmango_feature_clips`).
- Nothing is deleted while CS2 records: the app says so and you try again.
- Deleted clips do not come back by themselves. A match is recorded by
  itself once, after it is imported; after that only Record clips makes
  its clips again (and it makes all of them).

## How it works

The Settings row and the confirm hold the very list of files that the
delete then removes (`ClipsToDelete`), so what was asked is what is done.
The store removes only `.mp4` files right in the clips folder, waits and
tries again a few times (Windows keeps a file that FFmpeg still reads
from being removed), and counts a clip as deleted only once the file is
seen gone. The clip player closes first when it shows, or reads ahead,
a clip being deleted. A clip that stays is counted and said.
