# Fonts built into the app

Settings > Appearance > Font picks one of five sets of three typefaces:
one for text, one for headings and one for numbers that line up. The app
carries every one of them so that it looks the same on a PC that has
none of them installed. All of them are under the SIL Open Font License
1.1, which allows shipping them inside a program as long as the licence
travels with them. The licence texts are beside the fonts here
(`OFL-*.txt`), and `packaging/windows/Font licences.txt` carries them in
the folder a user unzips.

| Choice | Text | Headings | Numbers |
| --- | --- | --- | --- |
| Figtree (the default) | Figtree | Outfit | JetBrains Mono |
| Geist | Geist | Geist | Geist Mono |
| Barlow | Barlow | Barlow Semi Condensed | JetBrains Mono |
| Pixel | Figtree | Pixelify Sans | JetBrains Mono |
| DM Sans (the first look) | DM Sans | Bricolage Grotesque | IBM Plex Mono |

| Files | Typeface | Source |
| --- | --- | --- |
| `Figtree-*.ttf` | Figtree | https://github.com/erikdkennedy/figtree |
| `Outfit-*.ttf` | Outfit | https://github.com/Outfitio/Outfit-Fonts |
| `Geist-*.ttf`, `GeistMono-Regular.ttf` | Geist, Geist Mono | https://github.com/vercel/geist-font |
| `Barlow-*.ttf`, `BarlowSemiCondensed-*.ttf` | Barlow, Barlow Semi Condensed | https://github.com/jpt/barlow |
| `PixelifySans-*.ttf` | Pixelify Sans | https://github.com/eifetx/Pixelify-Sans |
| `JetBrainsMono-Regular.ttf` | JetBrains Mono | https://github.com/JetBrains/JetBrainsMono |
| `DMSans-*.ttf` | DM Sans | https://github.com/googlefonts/dm-fonts |
| `BricolageGrotesque-*.ttf` | Bricolage Grotesque | https://github.com/ateliertriay/bricolage |
| `IBMPlexMono-Regular.ttf` | IBM Plex Mono | https://github.com/IBM/plex |

Figtree, Outfit, Geist, Geist Mono, Pixelify Sans, JetBrains Mono, DM
Sans and Bricolage Grotesque are published as one variable file each
(taken from https://github.com/google/fonts). The text system loads
fixed weights, so the weights the styling module uses (400 to 700 for
text, 500 to 700 for headings, 400 for numbers) were cut from the
variable files with fontTools' instancer
(`fonttools varLib.instancer <file> wght=<weight> --update-name-table`).
Nothing else about them is changed. Barlow, Barlow Semi Condensed and
IBM Plex Mono are the published static files as they are.

A weight or typeface the styling module starts to use needs its file
here and its line in `FONT_FILES` in `style.rs`.
