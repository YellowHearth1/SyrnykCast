# Third-party material

[Українською](THIRD-PARTY-NOTICES.uk.md)

## Drawings by BuffyHunter21

`art/` (originals), `web/assets/badges/` (32 and 64 px copies), `web/assets/syrnyk-*.png`, `docs/img/syrnyk-*.png`, the app
icons in `apps/`: the logo and role badges drawn by [BuffyHunter21](https://buffyhunter21.neocities.org/). Licence
CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>). Changes: the copies for the chat and the site's badges were
shrunk, the logo was cropped to its visible edge. The Android launcher icon and the site's maskable app icon (`web/assets/syrnyk-maskable-*.png`) add margins, a plate in the same outline under the logo and a cream background (25.12.2026, `art/tools/app-icon.py`); the drawing itself is unchanged. Notes lie next to them: `art/NOTICE`, `web/assets/badges/NOTICE`.

The Stand with Ukraine banner, `docs/img/stand-with-ukraine.webp` and `web/assets/blocked-support-ukraine.jpeg`, is drawn by BuffyHunter21 as
well, licence CC BY 4.0. Changes: scaled down and converted to WebP and JPEG.

## str0m

Video and sound between OBS and viewers are carried by the WebRTC library [str0m](https://github.com/algesten/str0m)
(a Cargo dependency of the `syrnyk-media` crate), licensed MIT or Apache-2.0 at your choice; SyrnykCast uses it under the
MIT licence. The library's code was not changed.

```text
Copyright 2022 Martin Algesten

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## Other Cargo dependencies

All crates the server is built from have permissive licences; the list of allowed ones is `deny.toml`, and
`cargo deny check licenses` checks it. `cargo deny list` prints the crates with the licence of each, and the full licence
text is in each crate's source code (the `~/.cargo/registry/src/*/<crate>-<version>/` folders, the `LICENSE*` files).

## Fixel

`web/assets/fonts/FixelText-*.woff2`: the [Fixel](https://github.com/MacPaw/Fixel) font, Copyright (c) 2023 MacPaw Way
Ltd., SIL Open Font License 1.1. The full licence text: [web/assets/fonts/OFL.txt](web/assets/fonts/OFL.txt). The files
were not changed.

## Ubuntu Sans

`web/assets/fonts/UbuntuSans-latin.woff2`, `UbuntuSans-cyrillic.woff2`, `UbuntuSans-cyrillic-ext.woff2`: the
[Ubuntu Sans](https://github.com/canonical/Ubuntu-Sans-fonts) font version 1.006, Copyright 2010, 2011 Canonical Ltd.,
Ubuntu Font Licence 1.0. The full licence text: [web/assets/fonts/UFL.txt](web/assets/fonts/UFL.txt). These are the web
subsets Canonical itself cut by alphabet (`webfont-subsets` in the release); the files were not changed, only renamed for
the address. The desktop and Android app carries the same three files and licence in `apps/syrnykcast-app/ui/fonts/`
(the check compares them with the site's). Ubuntu and Canonical are registered trademarks of Canonical Ltd.; the font's name is shown only as its name
in the font choice.

## Subscriber name fonts

`web/assets/fonts/names/*.woff2`: the fonts a channel subscriber may choose for their name in chat, each under the SIL
Open Font License 1.1 without a Reserved Font Name: [Caveat](https://github.com/googlefonts/caveat) (Copyright 2014 The
Caveat Project Authors), [Pacifico](https://github.com/googlefonts/Pacifico) (Copyright 2018 The Pacifico Project
Authors), [Unbounded](https://github.com/googlefonts/unbounded) (Copyright 2022 The Unbounded Project Authors),
[Jura](https://github.com/ossobuffo/jura) (Copyright 2019 The Jura Project Authors) and
[Montserrat Alternates](https://github.com/JulietaUla/Montserrat) (Copyright 2011 The Montserrat Project Authors). The
full licence text with all five notices: [web/assets/fonts/names/OFL.txt](web/assets/fonts/names/OFL.txt). These are the
web subsets by alphabet (Cyrillic and Latin) that Google Fonts serves; the files were not changed, only renamed.

## Material Design Icons

`web/assets/icons.svg` contains the outlines of 85 [Material Design Icons](https://github.com/Templarian/MaterialDesign-SVG)
by [Pictogrammers](https://pictogrammers.com), Apache License 2.0. Changes: the outlines were gathered into one sprite file,
and each icon got an `id` by its name. The licence text: <https://www.apache.org/licenses/LICENSE-2.0>.

## AMD FidelityFX Super Resolution 1

`web/assets/fsr.js`: sharper enlargement of recordings on the viewer's graphics card (В-734) following
[AMD FidelityFX Super Resolution 1](https://github.com/GPUOpen-Effects/FidelityFX-FSR) (`ffx-fsr/ffx_fsr1.h`,
v1.20210629): the EASU and RCAS passes were written anew in GLSL ES 3.0 for WebGL 2 with the reference implementation's
constants. MIT licence:

```
Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## A table for recognizing the muscovite language

`crates/syrnyk-core/src/language_trigrams.tsv`: counts of three-letter combinations in words in Ukrainian, Belarusian and
muscovite. The table's licence: CC BY-SA 4.0 (<https://creativecommons.org/licenses/by-sa/4.0/>). It was built by the
`crates/syrnyk-core/examples/train_language.rs` program from this open data:

- [Tatoeba](https://tatoeba.org) sentences in Ukrainian, Belarusian and muscovite, by Tatoeba contributors, CC BY 2.0 FR
  (<https://creativecommons.org/licenses/by/2.0/fr/>);
- [UniMorph Belarusian](https://github.com/unimorph/bel) word forms, CC BY-SA 3.0
  (<https://creativecommons.org/licenses/by-sa/3.0/>).

The project contains none of the sentences or word forms themselves, only the counted letter combinations.

## Unicode emoji and CLDR names

`web/assets/emoji-data.js` was generated by the `crates/syrnyk-core/examples/emoji_data.rs` program from Unicode
Consortium files: [emoji-test.txt](https://unicode.org/Public/emoji/latest/emoji-test.txt) version 18.0 (order, groups,
English names) and the Ukrainian [CLDR](https://github.com/unicode-org/cldr-json) annotations (`cldr-annotations-full`,
`cldr-annotations-derived-full`). Changes: emoji up to version 15.1 were kept, without skin tones, without the flags of
muscovy and of the regime in Belarus; each emoji has a name and up to four search words. Unicode License v3
(<https://www.unicode.org/license.txt>):

```text
UNICODE LICENSE V3

COPYRIGHT AND PERMISSION NOTICE

Copyright © 1991-2026 Unicode, Inc.

NOTICE TO USER: Carefully read the following legal agreement. BY
DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.

Permission is hereby granted, free of charge, to any person obtaining a
copy of data files and any associated documentation (the "Data Files") or
software and any associated documentation (the "Software") to deal in the
Data Files or Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, and/or sell
copies of the Data Files or Software, and to permit persons to whom the
Data Files or Software are furnished to do so, provided that either (a)
this copyright and permission notice appear with all copies of the Data
Files or Software, or (b) this copyright and permission notice appear in
associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
THIRD PARTY RIGHTS.

IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
FILES OR SOFTWARE.

Except as contained in this notice, the name of a copyright holder shall
not be used in advertising or otherwise to promote the sale, use or other
dealings in these Data Files or Software without prior written
authorization of the copyright holder.
```

## Alert jingles by Kenney

`web/assets/sounds/*.ogg`: 85 jingles from [Music Jingles](https://kenney.nl/assets/music-jingles) by Kenney Vleugels
([Kenney.nl](https://kenney.nl)), Creative Commons Zero (CC0 1.0, <https://creativecommons.org/publicdomain/zero/1.0/>).
The pack's own licence note lies next to them: `web/assets/sounds/LICENSE-kenney-music-jingles.txt`.

## Simple Icons

`web/assets/brands.svg`: brand logos from [Simple Icons](https://simpleicons.org), CC0 1.0
(<https://creativecommons.org/publicdomain/zero/1.0/>). The marks remain trademarks of their owners; they only show which
service a sign-in button leads to.

## Catppuccin

`crates/syrnyk-core/src/look.rs`: the colours of the four «Catppuccin» themes come from
[Catppuccin's palette](https://github.com/catppuccin/palette), MIT licence, Copyright (c) 2021 Catppuccin. Changes: in
Latte the muted text is subtext1 and mauve, red and green are a shade darker, and in Frappé the page, panels and buttons
use mantle, base and crust, so that text keeps the WCAG AA contrast.

## Gradle Wrapper

`apps/syrnykcast-android/gradlew`, `gradlew.bat` and `gradle/wrapper/gradle-wrapper.jar`: the wrapper of
[Gradle](https://gradle.org) 9.6.1, Copyright 2015 the original author or authors, Apache License 2.0 (the full text is
[LICENSE](LICENSE)). The JAR is the official build: its SHA-256 matches
<https://services.gradle.org/distributions/gradle-9.6.1-wrapper.jar.sha256>.

## NIST ACVP test vectors

`crates/syrnyk-msg/tests/vectors/*.json`: a reduced subset of the test vectors of NIST's
[ACVP-Server](https://github.com/usnistgov/ACVP-Server), a work of the National Institute of Standards and Technology.
What was taken, how it was reduced, and NIST's notice, kept in full as it asks, are in
[crates/syrnyk-msg/tests/vectors/README.md](crates/syrnyk-msg/tests/vectors/README.md).

## NudeNet (a separate file next to SyrnykCast)

The nudity filter (`crates/syrnykcast/src/nudity.rs`) uses the `320n.onnx` model from
[NudeNet](https://github.com/notAI-tech/NudeNet) v3.4 (by notAI-tech, licence **AGPL-3.0**). Since 22.11.2026, by the
owner's decision, the model file ships together with SyrnykCast: in `third_party/nudenet/` next to the text of its licence
(`third_party/nudenet/LICENSE`) and an explanation (`third_party/nudenet/README.md`), and in the container and the Arch
package in `/usr/share/syrnykcast/nudenet/`. It is a separate unchanged data file, not part of the program: SyrnykCast only
reads it, so the AGPL does not extend to SyrnykCast's code (Apache-2.0). At start-up the server copies the model into the
data folder only if its SHA-256 matches `c15d8273adad2d0a92f014cc69ab2d6c311a06777a55545f2c4eb46f51911f0f`. The image
preparation follows NudeNet's code (padding to a square, 320×320, RGB, division by 255); NudeNet's code was not copied.
