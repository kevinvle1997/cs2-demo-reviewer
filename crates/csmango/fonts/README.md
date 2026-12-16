# Fonts built into the app

The window names three typefaces, and the app carries them so that it
looks the same on a PC that has none of them installed. All three are
under the SIL Open Font License 1.1, which allows shipping them inside a
program as long as the licence travels with them. The three licence
texts are beside the fonts here, and `packaging/windows/Font licences.txt`
carries them in the folder a user unzips.

| Files | Typeface | Used for | Source |
| --- | --- | --- | --- |
| `DMSans-*.ttf` | DM Sans | Text | https://github.com/googlefonts/dm-fonts |
| `BricolageGrotesque-*.ttf` | Bricolage Grotesque | Headings | https://github.com/ateliertriay/bricolage |
| `IBMPlexMono-Regular.ttf` | IBM Plex Mono | Numbers | https://github.com/IBM/plex |

DM Sans and Bricolage Grotesque are published as one variable file each.
The text system loads fixed weights, so the four weights the styling
module uses (400, 500, 600, 700) were cut from the variable files with
fontTools' instancer. Nothing else
about them is changed. IBM Plex Mono is the published static file as it
is.

A weight the styling module starts to use needs its file here and its
line in `FONT_FILES` in `style.rs`.
