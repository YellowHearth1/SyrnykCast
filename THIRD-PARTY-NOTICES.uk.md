# Сторонні матеріали

[English](THIRD-PARTY-NOTICES.md)

## Малюнки BuffyHunter21

`art/` (оригінали), `web/assets/badges/` (копії 32 і 64 px), `web/assets/syrnyk-*.png`, `docs/img/syrnyk-*.png`, значки застосунків у `apps/` —
логотип і значки ролей, які намалювала [BuffyHunter21](https://buffyhunter21.neocities.org/). Ліцензія
CC BY 4.0 (<https://creativecommons.org/licenses/by/4.0/>). Зміни: копії для чату й значків сайту зменшено,
логотип обрізано по видимому краю. Значок застосунку Android і значок сайту як застосунку (`web/assets/syrnyk-maskable-*.png`) мають поля, тарілку з таким самим контуром під логотипом і кремове тло (25.12.2026, `art/tools/app-icon.py`); сам малюнок не змінено. Примітки лежать поруч: `art/NOTICE`, `web/assets/badges/NOTICE`.

Банер «Stand with Ukraine», `docs/img/stand-with-ukraine.webp` і `web/assets/blocked-support-ukraine.jpeg`, теж намалювала BuffyHunter21,
ліцензія CC BY 4.0. Зміни: розмір зменшено, збережено у WebP і JPEG.

## str0m

Відео й звук між OBS і глядачами передає бібліотека WebRTC [str0m](https://github.com/algesten/str0m)
(залежність Cargo крейта `syrnyk-media`), ліцензія MIT або Apache-2.0 на вибір;
SyrnykCast користується нею за ліцензією MIT. Код бібліотеки не змінювався.

```text
Copyright 2022 Martin Algesten

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

## Інші залежності Cargo

Усі крейти, з яких збирається сервер, мають дозвільні ліцензії; перелік дозволених — `deny.toml`,
перевіряє його `cargo deny check licenses`. Перелік крейтів із ліцензією кожного друкує
`cargo deny list`, а повний текст ліцензії лежить у вихідному коді кожного крейта (теки
`~/.cargo/registry/src/*/<крейт>-<версія>/`, файли `LICENSE*`).

## Fixel

`web/assets/fonts/FixelText-*.woff2` — шрифт [Fixel](https://github.com/MacPaw/Fixel), Copyright (c) 2023 MacPaw Way Ltd.,
SIL Open Font License 1.1. Повний текст ліцензії: [web/assets/fonts/OFL.txt](web/assets/fonts/OFL.txt). Файли не змінювалися.

## Ubuntu Sans

`web/assets/fonts/UbuntuSans-latin.woff2`, `UbuntuSans-cyrillic.woff2`, `UbuntuSans-cyrillic-ext.woff2` — шрифт
[Ubuntu Sans](https://github.com/canonical/Ubuntu-Sans-fonts) версії 1.006, Copyright 2010, 2011 Canonical Ltd.,
Ubuntu Font Licence 1.0. Повний текст ліцензії: [web/assets/fonts/UFL.txt](web/assets/fonts/UFL.txt). Це вебнабори, які
Canonical сама нарізала по абетках (`webfont-subsets` у випуску), файли не змінювалися, лише перейменовані для адреси.
Ubuntu і Canonical — зареєстровані торгові марки Canonical Ltd.; назва шрифту показується лише як його назва у виборі шрифтів.

## Шрифти імен передплатників

`web/assets/fonts/names/*.woff2` — шрифти, які передплатник каналу може вибрати для свого імені в чаті, кожен за SIL Open
Font License 1.1 без зарезервованої назви: [Caveat](https://github.com/googlefonts/caveat) (Copyright 2014 The Caveat
Project Authors), [Pacifico](https://github.com/googlefonts/Pacifico) (Copyright 2018 The Pacifico Project Authors),
[Unbounded](https://github.com/googlefonts/unbounded) (Copyright 2022 The Unbounded Project Authors),
[Jura](https://github.com/ossobuffo/jura) (Copyright 2019 The Jura Project Authors) і
[Montserrat Alternates](https://github.com/JulietaUla/Montserrat) (Copyright 2011 The Montserrat Project Authors). Повний
текст ліцензії з усіма п'ятьма примітками: [web/assets/fonts/names/OFL.txt](web/assets/fonts/names/OFL.txt). Це вебнабори
за абетками (кирилиця й латиниця), які віддає Google Fonts; файли не змінювалися, лише перейменовані.

## Material Design Icons

`web/assets/icons.svg` містить контури 85 іконок [Material Design Icons](https://github.com/Templarian/MaterialDesign-SVG)
від [Pictogrammers](https://pictogrammers.com), Apache License 2.0. Зміни: контури зібрано в один файл-спрайт, кожна іконка отримала `id` за своєю назвою.
Текст ліцензії: <https://www.apache.org/licenses/LICENSE-2.0>.

## AMD FidelityFX Super Resolution 1

`web/assets/fsr.js` — чіткіше збільшення записів на відеокарті глядача (В-734) за підходом
[AMD FidelityFX Super Resolution 1](https://github.com/GPUOpen-Effects/FidelityFX-FSR) (`ffx-fsr/ffx_fsr1.h`,
v1.20210629): проходи EASU і RCAS написано заново мовою GLSL ES 3.0 для WebGL 2 з константами еталонної реалізації. Ліцензія MIT:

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

## Таблиця для розпізнавання московської мови

`crates/syrnyk-core/src/language_trigrams.tsv` — кількість трилітерних сполучень у словах українською, білоруською
й московською. Ліцензія таблиці: CC BY-SA 4.0 (<https://creativecommons.org/licenses/by-sa/4.0/>). Її побудовано
програмою `crates/syrnyk-core/examples/train_language.rs` з таких відкритих даних:

- речення [Tatoeba](https://tatoeba.org) українською, білоруською й московською, автори — учасники Tatoeba,
  CC BY 2.0 FR (<https://creativecommons.org/licenses/by/2.0/fr/>);
- словоформи [UniMorph Belarusian](https://github.com/unimorph/bel), CC BY-SA 3.0
  (<https://creativecommons.org/licenses/by-sa/3.0/>).

Самих речень і словоформ у проєкті немає, лише підраховані сполучення літер.

## Емоджі Unicode і назви CLDR

`web/assets/emoji-data.js` згенеровано програмою `crates/syrnyk-core/examples/emoji_data.rs` з файлів Unicode Consortium:
[emoji-test.txt](https://unicode.org/Public/emoji/latest/emoji-test.txt) версії 18.0 (порядок, групи, англійські назви) і
українських анотацій [CLDR](https://github.com/unicode-org/cldr-json) (`cldr-annotations-full`, `cldr-annotations-derived-full`).
Зміни: лишилися емоджі до версії 15.1 без відтінків шкіри, без прапорів московії й режиму в Білорусі; на кожне емоджі —
назва й до чотирьох слів для пошуку. Ліцензія Unicode License v3 (<https://www.unicode.org/license.txt>):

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

## Джингли сповіщень від Kenney

`web/assets/sounds/*.ogg`: 85 джинглів із набору [Music Jingles](https://kenney.nl/assets/music-jingles) Кенні Флеґелса
(Kenney Vleugels, [Kenney.nl](https://kenney.nl)), ліцензія Creative Commons Zero (CC0 1.0,
<https://creativecommons.org/publicdomain/zero/1.0/deed.uk>). Примітка набору про ліцензію лежить поруч:
`web/assets/sounds/LICENSE-kenney-music-jingles.txt`.

## Simple Icons

`web/assets/brands.svg`: логотипи сервісів із [Simple Icons](https://simpleicons.org), CC0 1.0
(<https://creativecommons.org/publicdomain/zero/1.0/deed.uk>). Знаки лишаються торговельними марками їхніх власників і
лише показують, до якого сервісу веде кнопка входу.


## Catppuccin

`crates/syrnyk-core/src/look.rs`: кольори чотирьох тем «Catppuccin» узято з
[палітри Catppuccin](https://github.com/catppuccin/palette), ліцензія MIT, Copyright (c) 2021 Catppuccin. Зміни: у Latte
приглушений текст — subtext1, а бузковий, червоний і зелений на відтінок темніші, а у Frappé сторінка, панелі й кнопки
мають кольори mantle, base і crust, щоб текст тримав контраст WCAG AA.
## Gradle Wrapper

`apps/syrnykcast-android/gradlew`, `gradlew.bat` і `gradle/wrapper/gradle-wrapper.jar`: обгортка
[Gradle](https://gradle.org) 9.6.1, Copyright 2015 the original author or authors, Apache License 2.0 (повний текст —
[LICENSE](LICENSE)). JAR — офіційна збірка: його SHA-256 збігається з
<https://services.gradle.org/distributions/gradle-9.6.1-wrapper.jar.sha256>.

## Тестові вектори NIST ACVP

`crates/syrnyk-msg/tests/vectors/*.json`: зменшена вибірка тестових векторів
[ACVP-Server](https://github.com/usnistgov/ACVP-Server) Національного інституту стандартів і технологій США (NIST). Що
взято, як зменшено, і повне повідомлення NIST, збережене, як воно просить, — у
[crates/syrnyk-msg/tests/vectors/README.md](crates/syrnyk-msg/tests/vectors/README.md).

## NudeNet (окремий файл поруч із SyrnykCast)

Фільтр оголеного тіла (`crates/syrnykcast/src/nudity.rs`) використовує модель `320n.onnx` з
[NudeNet](https://github.com/notAI-tech/NudeNet) v3.4 (автор — notAI-tech, ліцензія **AGPL-3.0**). З 22.11.2026 за
рішенням власника файл моделі постачається разом із SyrnykCast — у `third_party/nudenet/` поруч із
текстом його ліцензії (`third_party/nudenet/LICENSE`) і поясненням (`third_party/nudenet/README.md`), у контейнері й
пакунку Arch — у `/usr/share/syrnykcast/nudenet/`. Це окремий незмінений файл даних, а не частина програми: SyrnykCast
лише читає його, тож на код SyrnykCast (Apache-2.0) AGPL не поширюється. Під час запуску сервер копіює модель у теку даних,
лише якщо SHA-256 збігається з `c15d8273adad2d0a92f014cc69ab2d6c311a06777a55545f2c4eb46f51911f0f`. Підготовку
картинки зроблено за кодом NudeNet (доповнення до квадрата, 320×320, RGB, ділення на 255); код NudeNet не копіювався.
