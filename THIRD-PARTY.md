# Third-party parts

Rustine is a Rust port of [Nopi](https://github.com/Antidote1911/nopi-patcher), GPL v3.

| Part | Where | License |
|---|---|---|
| libxm, ported to Rust | `crates/rustine-music` | [WTFPL](licenses/libxm.txt) |
| Terminus glyphs | `font8x16.bin`, in every patch | SIL OFL 1.1 |
| Adwaita Mono glyphs | `pro_font.bin`, in every patch | [SIL OFL 1.1](licenses/adwaita-mono.txt) |
| Ubuntu Light, Hack, Noto Emoji, emoji-icon-font, egui icons | the studio, through egui | [UFL](licenses/egui-UFL.txt), [MIT / Bitstream Vera](licenses/egui-Hack-Regular.txt), [OFL](licenses/egui-OFL.txt), [MIT](licenses/egui-emoji-icon-font-mit-license.txt), [icons](licenses/egui-egui-icons.txt) |

Rust crates are listed in `Cargo.lock`. Their licenses are all compatible with the GPL v3: MIT, Apache 2.0, BSD, ISC, Zlib, Unlicense and Unicode 3.0.
`cargo tree -p rustine --format '{p} {l}'` prints them.
