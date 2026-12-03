# Embedded fonts

| File | Source | Licence |
|---|---|---|
| Inter-Regular.ttf, Inter-SemiBold.ttf | Inter 4.1, `extras/ttf` from https://github.com/rsms/inter/releases/tag/v4.1 | SIL OFL 1.1 (Inter-OFL.txt) |
| JetBrainsMono-Regular.ttf | JetBrains Mono 2.304, `fonts/ttf` from https://github.com/JetBrains/JetBrainsMono/releases/tag/v2.304 | SIL OFL 1.1 (JetBrainsMono-OFL.txt) |

Each file is subset with fontTools to drop the Private Use Area (U+E000-F8FF), because the
Phosphor icon font uses those code points and egui picks the first font that has a glyph:

    pyftsubset <original>.ttf --unicodes="U+0000-DFFF,U+F900-FFFF" --layout-features='*' \
      --glyph-names --name-IDs='*' --name-legacy --name-languages='*' --notdef-outline \
      --output-file=<name>.ttf

Neither font has a Reserved Font Name, so the subset keeps its name.
