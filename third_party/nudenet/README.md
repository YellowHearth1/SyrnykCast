# NudeNet model

`320n.onnx` is the detector of [NudeNet](https://github.com/notAI-tech/NudeNet) v3.4 by notAI-tech, unchanged:
the release file `320n.onnx` (12 150 158 bytes, SHA-256
`c15d8273adad2d0a92f014cc69ab2d6c311a06777a55545f2c4eb46f51911f0f`), downloaded on 22.11.2026 from
<https://github.com/notAI-tech/NudeNet/releases> (the same file is in the `nudenet` 3.4.2 package on PyPI).

It is licensed under the **GNU Affero General Public License v3.0** (`LICENSE` here, from the repository's `v3` branch),
not under SyrnykCast's Apache-2.0 licence. SyrnykCast ships it as a separate file next to the program, never built into it,
and only reads it as data; the source of NudeNet is at the address above. SyrnykCast's own code is not covered by the
AGPL.

SyrnykCast copies the file into its data folder at start (`crates/syrnykcast/src/nudity.rs`, `install_bundled`), and
the nudity filter checks pictures in chat and in viewers' packs with it (В-454).
