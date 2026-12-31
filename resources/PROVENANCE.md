# Font provenance

The guest's only fonts. They reach the guest as declared module resources
(`fonts/NotoSans-Regular.ttf`, `fonts/NotoSans-Bold.ttf` in `build.rs`);
the guest never reads system fonts.

| Item | Value |
|---|---|
| Source | Official Noto Fonts release `NotoSans-v2.015`, repository `notofonts/latin-greek-cyrillic` |
| Archive | `https://github.com/notofonts/latin-greek-cyrillic/releases/download/NotoSans-v2.015/NotoSans-v2.015.zip` |
| Archive SHA-256 | `0c34df072a3fa7efbb7cbf34950e1f971a4447cffe365d3a359e2d4089b958f5` |
| `NotoSans-Regular.ttf` | archive path `NotoSans/unhinted/ttf/NotoSans-Regular.ttf`, 431,364 bytes, SHA-256 `f3961a9cde016d41a4879aecda1474d3a36d6bf54fa0e4643de029cc2248b0e8` |
| `NotoSans-Bold.ttf` | archive path `NotoSans/unhinted/ttf/NotoSans-Bold.ttf`, 432,376 bytes, SHA-256 `87cb2d84472a7d66da659ee47b6cdb9552326e8c128245231f191b6ac72529d9` |
| `OFL.txt` | archive path `OFL.txt`, 4,396 bytes, SHA-256 `cee9892f9f0cc8fe882c9e9537ee6a89621d86ee7ceaf70b02e2b2b1c25c061a` |
| Licence | SIL Open Font License 1.1 (`OFL.txt`, copied unchanged) |

The unhinted TrueType files were chosen: rasterizing does not use hinting,
and they are the smallest complete Latin/Greek/Cyrillic build.
