# Third-party parts

| Part | Where | License |
|---|---|---|
| libxm, ported to Rust | `crates/rustine-music` | [WTFPL](licenses/libxm.txt) |
| Terminus glyphs | `font8x16.bin`, in every patch | SIL OFL 1.1 |
| Adwaita Mono glyphs | `pro_font.bin`, in every patch | [SIL OFL 1.1](licenses/adwaita-mono.txt) |
| Qt 6 | the studio window; its libraries come with the AppImage and the Windows version, never with a patch | [LGPL v3](licenses/qt-LGPL-3.0.txt) |
| libc++, libunwind, winpthreads | with the Windows studio | Apache 2.0 with LLVM exception, MIT |

The Qt source code is at <https://download.qt.io/official_releases/qt/>. The Qt libraries are separate files, which you can replace.

Rust crates are listed in `Cargo.lock`. Their licenses are all compatible with the GPL v3: MIT, Apache 2.0, BSD, ISC, Zlib, Unlicense and Unicode 3.0.
`cargo tree -p rustine --format '{p} {l}'` prints them.
