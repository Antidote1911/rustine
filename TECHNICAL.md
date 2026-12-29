# Rustine: technical documentation

**English** | [Français](TECHNICAL.fr.md) | [Back to the introduction](README.md)

A studio that creates patches for **Linux and Windows**. It runs on both, in English or French (*Info > Preferences*), and
produces one standalone executable per platform.
Projects are `.rustine` files and skins `.rustineskin` files.

**[Manual](docs/manual.html)**: every module explained, with fifteen example projects, in English and French. Also in the studio: *Info > Manual*.

## Good to know

- Patches are all Rust: one standalone file, with no Qt and no library to install. The studio uses Qt 6 for its window; its engine is in Rust and contains the patch templates and the manual.
- Patches need **Windows 10 or later**, because of the Rust standard library.
- Regular expressions use `fancy-regex`, with the same results as PCRE2 on common patterns. Refused when the patch is created: recursion and subroutine calls (`(?R)`, `(?1)`, `(?&name)`), `(?|…)`, verbs (`(*SKIP)`, `(*UTF)`…), `\X` and PCRE-only properties (`\p{Xan}`). Three differences stay silent: `\w` does not match digits such as `²`, `a{1, 2}` with a space is not a repetition, and `$` does not stand between `\r` and `\n` (so `\r?$` leaves the `\r` in place).
- The studio language follows the system at first, language and theme change at once, and Ctrl+wheel zooms the preview.

## Download

The [Releases](https://github.com/Antidote1911/rustine/releases) page offers:

| File | For |
|---|---|
| `Rustine-…-x86_64.AppImage` | Linux x86-64, glibc 2.35 or later; make it executable |
| `Rustine-…-windows-x64-setup.exe` | Windows 10 or later: installs without administrator rights, with an optional desktop icon and Start menu entry |
| `Rustine-…-windows-x64-portable.zip` | Windows, nothing to install: unzip it, everything stays in the folder |

The programs are not signed: Windows may show a warning the first time. `sha256sum --check SHA256SUMS` checks the downloads.
Qt comes with the studio in these three files.

## Build

You need Rust 1.99 or later with the `x86_64-unknown-linux-musl` and `x86_64-pc-windows-gnu` targets, and MinGW-w64 for the Windows patches. The studio window needs CMake, Ninja, a C++20 compiler and Qt 6.5 or later (`qt6-base` and `qt6-svg` on Arch). `QT_DIR=folder ./build.sh` picks another Qt than the system one.

```sh
rustup target add x86_64-unknown-linux-musl x86_64-pc-windows-gnu
./build.sh            # target/release/rustine
./build.sh test run   # then test and start; ./build.sh --help for the rest
./build.sh install    # into ~/.local
./build.sh windows    # the studio for Windows, with Qt, in dist/windows
```

For Windows and for the AppImage, `studio/qt.sh` downloads the official Qt into `target/qt`, with `aqt` or `uv`. The Windows build also downloads llvm-mingw and needs the `x86_64-pc-windows-gnullvm` target.

The tests use Wine, upx, xvfb and qemu-user when they are present. With qemu-user, they check that a Linux patch works on a processor without AVX.

## The studio

Everything is in one window:

- **Patch Script**: the modules, in the order they run. Double-click to edit, drag to move, trash to remove, Ctrl+Z to undo. An arrow in the margin shows each jump of an *Event*.
- **Center**: the patch window, edited in place. **Look**: its appearance.
- **Output**: music, icon, platforms, protection and compression.
- **Checks**: what prevents the patch from being created, updated live (double-click: edit the module), and the created patches.

## Patch window

The central panel is a visual editor: it shows the patch exactly as it will be.

- **Nine presets** are available. Neon, Ember, Matrix and Overdrive use retro rendering. Pro Light, Pro Dark, Inferno, Industrial and Sakura use modern rendering.
- **Inferno** features a horned demon under a red eclipse and a winged ruby. **Overdrive** pairs a pixel art city at night with a winged lightning bolt. **Sakura** features Mount Fuji, cherry blossoms and a floral crest. These three presets replace the project's background and logo with their own images. Press Ctrl+Z to restore the previous look.
- **Rendering** lets you choose *Retro* or *Modern* independently of the background effect and title bars. Both projects and skins remember the choice.
- In *Modern* mode, adjust corner radius, shadow strength, padding in the information and log panel, and button spacing. Small blocks limit padding and gaps to keep text readable.
- **Background effects**: stars, embers, snow... and seven Amiga / Atari ST demo effects, computed without a graphics card (`crates/rustine-render`): electronic city, vector valley, tunnel, blobs, morphing, rotozoom, checkered ball.
- **Texts**: click to edit in place, *Tab* moves to the next one. The *About* message is opened by its button.
- **Blocks**: drag to move, pull the edges to resize, arrow keys to adjust, *Del* to hide.
  They snap to each other, unless *Alt* is held. The information and the buttons cannot be hidden.
- **Window size**: pull its right edge, bottom edge or corner (360 x 300 to 1200 x 900); the blocks follow.
- **Colors, background effect, pictures** (background and logo) in the *Look* panel. Ctrl+Z undoes.
- **Pictures → Export preset images** creates a `Rustine-skins` folder with the six PNGs from the illustrated presets. Each background and transparent logo is a separate file without text or animated effects. Edit the PNG in Photoshop, GIMP or another editor, then load it with *Background* or *Logo*. Subsequent exports use numbered folders to preserve your edits.
  For larger edits, download the [six high-resolution originals](https://github.com/Antidote1911/rustine/releases/download/v0.5.0/Rustine-skins-HD.zip).
- **My skins**: saves the look, pictures included, to a `.rustineskin` file to reuse or share.

### Studio tools

- **Welcome** lists recent projects and nine templates. Clear *Show at startup* to open the studio directly. The *View* menu opens the welcome screen, switches the studio theme and lets you customize keyboard shortcuts.
- **Selection** displays coordinates and dimensions. Lock a block to prevent moving or resizing it. Ctrl+click multiple blocks and choose *Arrange* to align them. Distribution requires at least three blocks and enough space along the selected axis.
- **Duplicate** adds a static, noninteractive graphic copy. Each skin supports up to 26 copies. Delete frees a slot. Zoom ranges from 50 to 200% without affecting resolution. To sample a color, choose a target in *Eyedropper* and click the preview. Esc cancels.
- **Layers** lists items from front to back. Select an item to move it up or down, rename it, change its visibility or lock it. Buttons stay in front. The information panel and buttons remain visible. Saving applies all layer changes together.
- **Font library** in modern mode lists installed fonts and previews TTF or OTF files before saving. Nominal size ranges from 8 to 16 px and weight from 100 to 900. Unavailable weights may be simulated. The library stores local file paths. Removing an entry leaves the file intact. The studio embeds fixed-cell glyphs with Adwaita Mono fallback for missing characters. Check that the font license allows embedding. The original font file stays on the creator’s machine.
- **Progress bar** appears in the *Log* tab while the patch runs. It shows the current operation and advances module by module, and also inside long modules: each pattern of a search and replace, each file of a *Find Next File* loop. Choose top or bottom, a solid, striped or segmented style, the height from 2 to 24 px, the fill and track colors, and whether to show the operation, the percentage, both or nothing. The text is hidden first, then the bar, if the panel is too small. It ends on *Done* or *Failed* in the patch language. Works in retro and modern rendering.
- **Customize buttons** sets the label, symbol, color, fill and dimensions of each of the four main buttons. *Auto* uses available space. Empty labels and confirmations follow the system language, supporting English, French, German and Spanish. The log, the progress bar and the terminal questions follow this language too. Project content stays as you wrote it, and errors reported by the operating system are shown as is. For an English log on Linux, run the patch with `LC_ALL=C`.
- Set *Hover*, *Pressed* and *Disabled* colors per button. Right-click a swatch to restore its automatic color. Check *Preview disabled buttons* in the interactive preview to inspect that state.
- **Colors → Gradient** sets the angle (0° right, 90° down). Add intermediate stops and edit each color, position and opacity. Transparency reveals the panel color or the background image when overlay is enabled. The window itself stays opaque.
- **Project → Project versions** restores one of the ten most recent local versions saved before overwriting a project at the same path. Ctrl+Z reverses the selection. File backups with the `.bak` extension are independent.
- **Project → New from template** starts an empty project with a preset skin and editable sample text.
- **My skins → Skin gallery** lists built-in and personal skins. Search by name or category, filter by style or origin, and mark favorites. Use *Category* to assign a group or clear it with an empty name. Categories and favorites stay local. Personal skins can be imported and renamed. Import keeps the original and numbers duplicate names.
- **Grid (8 px)** shows snapping points. Hold Alt to temporarily disable snapping.
- **Export PNG** saves the current frame at native resolution without editor overlays.
- **Try preview** opens an animated mockup. Choose the system language, English, French, German or Spanish. Labels, confirmations and the sample log change immediately. Custom text and the project remain unchanged. No modules run.
- **Ctrl+Z and Ctrl+Y** navigate project edits across committed text, skins and the module list. History retains up to 40 steps, fewer for large projects.

## Patch protection

The **Protect patch (Ed25519)** box in the *Output* panel is optional, like UPX, and can be combined with it. It brings together:

- **Ed25519 signature**: one key pair per patch; the public key is embedded and the whole file is signed. At startup, the patch reads its own bytes back and **refuses to run if a single one has changed** (target bytes, texts, icon, code).
- **Script encryption** (ChaCha20 + position masking + chained diffusion fed by the plaintext): target files and byte patterns can no longer be read in a hex editor or with `strings`, and no byte can be decrypted without all the previous ones.
- **Sneaky anti-debugging** (Linux `TracerPid`, Windows `IsDebuggerPresent`): under a debugger, the patch opens but its script is silently emptied. It changes nothing, with no message and no integrity error.
- **SHA-256 checksum** shown in *Checks*, to publish so that users can confirm they have the original.

Known limits: this is **detection**, not prevention. It holds up against a hex editor or a resource editor; a determined reverse engineer can defeat these checks, since the code ends up running on their machine.

## Modules

| Module | Purpose |
|---|---|
| Offset Patch | bytes at fixed positions (file, VA or RVA; PE and ELF), file comparison, size and CRC32 |
| Search & Replace Patch | patterns with `??` wildcards, every occurrence or the nth, generated by comparison |
| Text Patch | text or regular expression, encoding and line endings preserved |
| Attached File | extracts a file to the chosen destination, then runs it if needed |
| Attached Folder | extracts a whole folder, with its subfolders |
| Set Folder | finds a folder (path, system folder, registry, question) and keeps it in a variable |
| File Check | existence, write access, size, CRC32, MD5, signature |
| Registry Patch / Check / Get Registry Paths | registry, Windows only |
| Event | depending on the result of the previous module: stop, or go to another module; the jump follows its target when the list changes; a loop with no way out is refused |
| Delete File, Move File | deletes, renames or moves a file |
| File Time | copies the dates of one file to another |
| Find Next File | puts one file after another in a variable; with *Event*, a loop |
| Log Message | writes to the patch log |
| Check Windows Version | version, edition, processor; fails on Linux |
| Loader | launches a program and modifies it in memory, without touching the file |

Variables in paths: those of the system (`%windir%`, `%HOME%`...), those of *Get Registry Paths* and *Set Folder*, and
`%rustine_last_file%`, `%rustine_last_path%`, `%rustine_cmd_var%`.

### Patch already applied

When it opens, the patch inspects the files without writing or asking anything, and says so if it is already applied, partially applied, or if some files
have changed since. Run again when already applied, it does nothing and ends with "ALREADY APPLIED, NOTHING TO DO" (exit code 0).
When in doubt it says nothing: several copies patched in folders chosen by hand, text to type, `.bak` backups deleted for a text patch, more than 1 GB to read.
A patch that starts a program always runs.

### Destination of attached files

*Attached File* and *Attached Folder* export to the patcher's folder, next to a target, to a system folder (AppData, Documents, Desktop... and their Linux
equivalents), to the folder of a variable, to a folder chosen by the user (a single question for all the files), or to a free path.
Subfolders are created if needed. An unknown variable in the path makes the module fail.

If the file already exists, the patch can ask, overwrite, keep the existing file, export under another name (`file (1).txt`), or overwrite only if the
content is different. For a folder, the question is asked only once.

*Set Folder* tries its entries in order and keeps the first one that exists and contains the expected file, for example `game.exe`. Otherwise it can
ask for the folder. The other modules then use `%game%/mods/x.pak`. If it fails, *Event* takes over.

## Simulating

`/simulate` opens the patch in simulation mode: the *Patch* button becomes *Simulate* and nothing is written. The log ends with the list of files added,
modified and deleted, folders created, and what is not simulated: programs started, registry, dates. Write access to the folders is checked, unless the
patch still has to ask for administrator rights. With `/silent`, the list is printed in the terminal.

In the studio, **Project → Simulate on a folder** (Ctrl+F9) tries the current project on a folder, with the Linux patch.

## Restoring

The patch's **Restore** button puts modified files back from their most recent `.bak` backup, then removes the backup.
Added files are removed if they have not changed. The patch always backs up a file before touching it. The registry is not restored.

If the restore fails halfway (access denied, disk full, locked file, cancellation), everything is put back as it was and the backups stay: you can try
again. What can't be restored, such as a file changed since or a missing backup, is reported and does not prevent the rest. During the operation,
`*.rustine-undo` copies take some space next to the files; they would only remain after a power failure.

Folders created by the patch are removed if they are empty. To recognize them, as well as the added files, the patch leaves a hidden
`.rustine-added` file in the destination folder. Restore removes it.

The patch remembers the folders and files chosen by the user: Restore does not ask again, and also removes the files exported with *select exportpath*.
If several copies of the program were patched, it asks which one to restore. These paths stay on the computer, in `~/.local/share/rustine` or
`%LOCALAPPDATA%\rustine`, and are erased after the restore. A patch rebuilt with other modules has its own memory.

A deleted or moved file goes back to its place, unless it was moved in a loop.

## Loader

The *Loader* module stops the program at its entry point, changes the bytes (pattern or RVA address) in the program or in one of its
libraries, then lets it go. Anything still missing is searched for during the chosen delay: compressed program, library loaded late.
If some bytes are never found, the program continues and the loader reports the failure.

The *No window* option below the patch window turns it into a true loader: the script runs at once and all arguments go to the program.
Windows: 32 and 64-bit programs. Linux: ELF programs, with permission to use `ptrace` (denied if `kernel.yama.ptrace_scope` is 2 or 3).

## Icon

The *Icon* box in the *Output* panel accepts .ico, .png, .svg... On Windows it applies to the file and the window, on Linux to the window only.

## Protecting a patch

In **Output**, check **Protect patch (Ed25519)** before creating the patch with F9. The box is unchecked on first launch.
The studio remembers this choice independently of compression and of the `.rustine` project. Patches already created are left unchanged.

The studio generates one key per executable. Only the public key is embedded in the template. After adding the icon, the optional compression and the project,
the studio signs the whole and wipes the private key from memory. Any later change to the file invalidates the signature.
The patch checks the bytes before reading the project or asking for administrator rights. On failure, it refuses both patching and restoring and returns code 1.

**To distribute the patch**, select the created file in **Checks** and copy its SHA-256 checksum with **Ctrl+C** or the context menu.
Publish this checksum on a trusted channel. Before running the file, the recipient can compare it with the output of `sha256sum patch` on Linux
or `Get-FileHash .\patch.exe -Algorithm SHA256` in PowerShell. Every new build has its own checksum.

This external comparison detects a complete replacement of the program, its verifier included. The embedded signature does not certify the publisher's identity and does not itself encrypt the content.

## Command line

Patch: `/silent`, `/restore`, `/overwrite`, `/startupworkdir <folder>`, `/setvar <value>`, `/mute`, `/simulate`, `/log <file>`, and `/console` on Linux
(also with `--`). Exit code 0 if everything succeeded.

`/log` writes the log to a file at the end, replacing the file if it exists. In the window, the *Log* tab offers *Copy* and *Save*. The text starts with the
patch name, the date, the system and the Rustine version. It contains file paths, so often the user name: read it before posting it. A patch in loader mode ignores `/log`.

Creator: `rustine --build-linux patch --build-windows patch.exe project.rustine`

On the command line, add `--protect` to enable protection. The creator writes the checksums of the signed files to standard output.

```sh
rustine --protect --build-linux patch --build-windows patch.exe project.rustine > SHA256SUMS
sha256sum --check SHA256SUMS
```

## Publishing a version

The number is in `Cargo.toml` (`[workspace.package]`). After the commit, push the tag with the same number, such as `v0.1.0`:
GitHub Actions builds, tests on Linux and Windows, then publishes the files. Locally, `packaging/appimage.sh` and `packaging/windows.sh` make the same ones in `dist/`.

## Layout

- `crates/rustine-core`: engine, model, restore, simulation, patch format
- `crates/rustine-render`: the patch window, drawn in software, shared by the patches and the studio
- `crates/rustine-music`: XM, MOD and S3M player
- `crates/rustine-stub`: the patch (X11 or Win32)
- `crates/rustine`: the studio engine and its command line
- `studio`: the studio window (C++, Qt 6), which calls that engine through `studio/src/bridge.h`

GPL v3. See [THIRD-PARTY.md](THIRD-PARTY.md) for the other parts.
