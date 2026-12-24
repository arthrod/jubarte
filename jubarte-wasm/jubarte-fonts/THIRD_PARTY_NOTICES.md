# Third-party notices

This package ships font programs under the SIL Open Font License 1.1.
The licence text of each family is in its `fonts/OFL-<family>.txt` file.

| Files | Font | Copyright | Licence |
| --- | --- | --- | --- |
| `fonts/OFL-lato.txt` | Lato: `Lato-Regular.ttf`, `Lato-Bold.ttf`, `Lato-Italic.ttf`, `Lato-BoldItalic.ttf`, `Lato-Light.ttf` | Copyright (c) 2010-2014 by tyPoland Lukasz Dziedzic (team@latofonts.com) with Reserved Font Name "Lato" | OFL-1.1, text in `fonts/OFL-lato.txt` |
| `fonts/OFL-montserrat.txt` | Montserrat: `Montserrat-Regular.ttf`, `Montserrat-Bold.ttf`, `Montserrat-Italic.ttf`, `Montserrat-BoldItalic.ttf` | Copyright 2024 The Montserrat.Git Project Authors (https://github.com/JulietaUla/Montserrat.git) | OFL-1.1, text in `fonts/OFL-montserrat.txt` |
| `fonts/OFL-roboto.txt` | Roboto: `Roboto-Regular.ttf`, `Roboto-Bold.ttf`, `Roboto-Italic.ttf`, `Roboto-BoldItalic.ttf` | Copyright 2011 The Roboto Project Authors (https://github.com/googlefonts/roboto-classic) | OFL-1.1, text in `fonts/OFL-roboto.txt` |
| `fonts/OFL-notosansjp.txt` | Noto Sans JP: `NotoSansJP-Regular.ttf`, `NotoSansJP-Bold.ttf`, `NotoSansJP-Light.ttf` | Copyright 2014-2021 Adobe (http://www.adobe.com/), with Reserved Font Name 'Source' | OFL-1.1, text in `fonts/OFL-notosansjp.txt` |
| `fonts/OFL-notoserifjp.txt` | Noto Serif JP: `NotoSerifJP-Regular.ttf`, `NotoSerifJP-Bold.ttf` | Copyright 2012 Google Inc. All Rights Reserved. | OFL-1.1, text in `fonts/OFL-notoserifjp.txt` |
| `fonts/OFL-notosanstc.txt` | Noto Sans TC: `NotoSansTC-Regular.ttf`, `NotoSansTC-Bold.ttf` | Copyright 2014-2021 Adobe (http://www.adobe.com/), with Reserved Font Name 'Source' | OFL-1.1, text in `fonts/OFL-notosanstc.txt` |

## Sources

- Lato: https://github.com/google/fonts/tree/main/ofl/lato
- Montserrat: https://github.com/google/fonts/tree/main/ofl/montserrat
- Roboto: https://github.com/google/fonts/tree/main/ofl/roboto
- Noto Sans JP: https://github.com/google/fonts/tree/main/ofl/notosansjp
- Noto Serif JP: https://github.com/google/fonts/tree/main/ofl/notoserifjp
- Noto Sans TC: https://github.com/google/fonts/tree/main/ofl/notosanstc

Every font above was taken from the `google/fonts` repository, under the
SIL Open Font License 1.1. The variable fonts were pinned to the weights
this pack ships, and the hinting was dropped; no glyph was removed.

The font programs are a build output: `build_fonts.py` makes them from
the pinned google/fonts sources (`fonts.lock.json` says which commit,
and what every face is made of), and they are not in git. The licence
text of each family is in git, and travels with the programs it covers.

The code in this package (the manifest, the loader and the documentation)
is Jandira's, under the Apache License 2.0. See [LICENSE](LICENSE) and
[NOTICE](NOTICE).
