# Nintendo Land Recomp

Static recompiler, Rust runtime, and native PC port toolkit for Wii U
executables (`.rpx`, `.rpl`), built on
[BlackLineInteractive/nWiiURecomp](https://github.com/BlackLineInteractive/nWiiURecomp).

This repository holds the offline game recomp, runtime, and renderer. Online
multiplayer (`nl-net` and `nl-online`) lives in the sibling `nl-online`
repository and plugs in through an optional Cargo feature on `nl-ffi`.

**Looking for developers.** The game runs, but there is more work left than one
person can do. If you know Rust, graphics, Wii U internals or netcode, or just
have different hardware to test on, see [Help wanted](#help-wanted).

| | |
| --- | --- |
| ![Luigi's Ghost Mansion](docs/images/luigi.jpg) | ![Mario Chase](docs/images/mario-chase.jpg) |
| ![Pikmin Adventure](docs/images/pikmin.jpg) | ![Metroid Blast](docs/images/metroid.jpg) |
| ![The Legend of Zelda: Battle Quest](docs/images/zelda.jpg) | ![Animal Crossing: Sweet Day](docs/images/sweet-day.jpg) |

Pictures taken from this port. Nintendo Land belongs to Nintendo; this project is
not connected to or approved by Nintendo.

## Current status

- Recompiles game PowerPC code to native Rust modules (`nl-recompiler`,
  `nl-ppc`) with no instruction interpreter in the hot path.
- Runs Nintendo Land (USA, v0) natively on Windows without Cemu, with TV and
  GamePad windows, SDL3 audio, keyboard/mouse/controller input, GamePad motion
  (right-drag or controller gyro), and persistent saves.
- Renders through SDL_GPU (Vulkan backend) with shader translation, pack
  loading, layered/array/cube textures, signed block decompression, and
  bind-time texture/sampler descriptor snapshots (`nl-surface`, `nl-shader`,
  `nl-draw`, `nl-gx2`, `nl-render`).
- Starts and plays rounds of the six multiplayer attractions: Zelda, Pikmin,
  Metroid, Mario Chase, Luigi and Animal Crossing. On an RTX 4060 laptop they
  run at about 60 frames per second.
- Draws extra pictures between game frames for monitors above 60 Hz, and renders
  the TV and GamePad pictures at 50% to 800% of their original size.
- Implements core Cafe OS services, thread scheduling, heaps, sync primitives,
  filesystem/saves, audio, and system libraries in Rust (`nl-kernel`,
  `nl-coreinit`, `nl-files`, `nl-sound`, `nl-system`, `nl-mii`, `nl-input`).
- Per-game facts (title fingerprint, entry point, hooks, `[whole_code]`
  sections) live only in [`configs/`](configs/).

## Help wanted

These are the open jobs. Pick one, or bring your own.

| Area | What is needed |
| --- | --- |
| Testing | AMD and Intel graphics, older processors, monitors from 60 to 300 Hz, all kinds of controllers |
| Smoothness | In calm scenes about 5 of 100 frames still take longer than 20 ms; finding out why (`nl-kernel`, `nl-draw`) |
| Render targets | Every cubemap face and mip level is a texture of its own; layered textures would save about 300 of them when an attraction starts (`nl-render`) |
| Shaders | About 32 shaders do not translate yet, so what they draw is missing (`nl-shader`) |
| Online play | Keeping several PCs in step, then lobbies and reconnecting |
| Other regions | The European and Japanese versions need profiles of their own in `configs/`, and should be able to play with the US version |
| Controllers | Gyro aiming on real hardware, and full rounds with three to five players |
| Settings | A menu inside the game for what `settings.toml` does today, plus window size and monitor choice |
| Platforms | Linux first, then macOS and Android |
| Renderer | Direct Vulkan and Direct3D 12 backends, after the SDL_GPU one is finished |

### How to help

1. Open an issue that says what you want to work on, so two people do not do the
   same job.
2. Fork the repository, work on a branch and open a pull request. Small ones are
   easier to review.
3. Write new code in Rust. Run the tests and `clippy` as shown in
   [Building and testing](#building-and-testing).
4. For a bug, include your graphics card, driver version, the attraction, the
   steps and the text the program printed.

You need your own legally dumped copy of the game. Do not post game files, keys,
saves or generated code in issues or pull requests, and do not ask for them.

## Project layout

```text
.
├── configs/         Per-game TOML profiles
├── nWiiUAnalyzer/   Manifest schema and Ghidra export script
├── nWiiURecomp/     Build and tests of the command line programs
├── nWiiURuntime/    Build of the Rust core and of a recompiled title
├── rust-nl/         Rust workspace (default offline build)
│   ├── nl-analyzer  RPX/RPL parser and control-flow analyzer
│   ├── nl-coreinit  Heaps, mutexes, events, queues, threads, time, Yaz0
│   ├── nl-draw      Draw translation, descriptor snapshots, display loop
│   ├── nl-ffi       C ABI (nl_core) and optional `online` feature hook
│   ├── nl-files     Content, MLC and save storage
│   ├── nl-guest     Shared guest memory/console traits and FFI types
│   ├── nl-gx2       GX2 registers, display lists, surfaces, state validation
│   ├── nl-input     GamePad/remote samples, motion, recording and playback
│   ├── nl-kernel    Thread scheduler, alarms and callbacks
│   ├── nl-machine   Guest memory, native block dispatch, interpreter
│   ├── nl-mii       Store data, generator, Mii Studio import and database
│   ├── nl-ppc       PowerPC instruction semantics for generated code
│   ├── nl-recompiler Rust code generator for recompiled blocks
│   ├── nl-render    SDL_GPU renderer, texture cache, audio and windowing
│   ├── nl-settings  Reader and writer of settings.toml
│   ├── nl-shader    Latte shader translator, pack format and program IDs
│   ├── nl-sound     AX voice mixing and frame protection
│   ├── nl-surface   Surface layout, tiling, format decoding and copies
│   ├── nl-system    Small Cafe OS libraries (VPAD, KPAD, alarms, proc, zlib)
│   ├── nl-title     Puts a title together, runs it and reports how it ended
│   └── nl-tools     Shader extraction and packs, project generator
└── tools/           Build and packaging helpers
```

## Online multiplayer split

Online play is separated into the sibling `nl-online` repository:

```text
<parent>/
  nWiiURecomp/   # this repository (offline by default)
  nl-online/     # nl-net (TCP lobby/protocol) and nl-online (lockstep driver)
```

Without `--features online`, `rust-nl` builds and tests completely offline with
no dependency on `nl-online`. When `nl-online` sits beside this repository,
build or test `nl-ffi` with `--features online` to enable `NL_HOST`, `NL_JOIN`,
and `NL_PLAYERS`.

## Building and testing

### Requirements

- Windows (x64), Visual Studio 2022 C++ Build Tools, LLVM/Clang, CMake 3.20+,
  Ninja, Git, Vulkan SDK, and Rust (stable).
- A processor with AVX2 to run recompiled code (Intel Haswell, AMD Excavator or
  later).
- [vcpkg](https://github.com/microsoft/vcpkg) with `x64-windows` packages
  (`zlib`, `sdl3`, `pkgconf`, and `openssl` if building Cemu host tools).
- No copyrighted game files, keys, or generated dumps are stored in this repo.

### Rust workspace

```sh
cargo test --manifest-path rust-nl/Cargo.toml --workspace
cargo clippy --manifest-path rust-nl/Cargo.toml --workspace --all-targets -- -D warnings
```

To test the optional online integration (requires `../nl-online`):

```sh
cargo test --manifest-path rust-nl/Cargo.toml -p nl-ffi --features online
```

### Runtime, command line programs and tests

```sh
cmake -S . -B build-nl -G Ninja -DCMAKE_BUILD_TYPE=Release -DNWIIU_NL_CORE=ON
cmake --build build-nl -j 4
ctest --test-dir build-nl --output-on-failure
```

Pass the vcpkg toolchain file and `PKG_CONFIG_PATH` pointing to your `shaderc`
pkg-config file when configuring on Windows.

All of the source is Rust. CMake calls cargo for the libraries and for
`nwiiu-analyze`, `nwiiu-recompile` and `nwiiu-run`, and uses Clang to link the
recompiled game. `ctest` runs the tests of the programs; `cargo test` runs all
others.

## Usage

```sh
# 1. Analyze an RPX into a JSON manifest
./build-nl/nWiiUAnalyzer/nwiiu-analyze --config configs/nintendoland.toml \
  /path/to/code/Lunch.rpx build/nintendoland.json

# 2. Extract and build a shader pack from your own decrypted game dump
./build-nl/nWiiURecomp/nwiiu-recompile shader-extract \
  --content /path/to/content --out shaders/corpus.raw
./build-nl/nWiiURecomp/nwiiu-recompile shader-build \
  --corpus shaders/corpus.raw --out shaders/shaders.pack

# 3. Emit a standalone recompiled project
./build-nl/nWiiURecomp/nwiiu-recompile --config configs/nintendoland.toml \
  /path/to/code/Lunch.rpx export/nintendoland

# 4. Run the native executable
./build-port/recomp/nintendoland-native.exe /path/to/code/Lunch.rpx \
  --window --shader-pack shaders/shaders.pack --save-root ./save
```

The game writes a list of the effects it draws beside the shader pack, as
`shaders.pipelines`, and prepares them in the background at the next start. That
keeps scenes from stuttering when they first appear. The file can be deleted.

### Controls

- The first controller is the GamePad. Each further one is a Wii Remote, for up
  to five players. The keyboard and mouse belong to player 1; `keyboard_player`
  under `[controls]` in `settings.toml` gives them to another player.
- F3 steps through the frame rate counter: off, on, and with details.
- F4 moves the GamePad picture: own window, corner of the TV, or swapped.

Every button can be changed in `settings.toml`. A line takes one or more inputs
with commas between them, and `""` leaves a button without any. Lines that are
missing keep what the tables show.

| GamePad | `[gamepad_keys]` | `[gamepad_buttons]` |
| --- | --- | --- |
| `a`, `b`, `x`, `y` | space, left shift, f, v | east, south, north, west |
| `l`, `r`, `zl`, `zr` | z, c, q, e | left/right shoulder, left/right trigger |
| `plus`, `minus`, `home` | enter, tab, escape | start, back, guide |
| `up`, `left`, `down`, `right` | i, j, k, l | d-pad up, ... |
| `left_stick_up`, ... | w, a, s, d | left stick up, ... |
| `right_stick_up`, ... | up arrow, ... | right stick up, ... |
| `left_stick_press`, `right_stick_press` | left ctrl, m | left/right stick press |
| `touch`, `tilt`, `turn_sideways` | mouse left, mouse right, r | |
| `shoot`, `free_mouse` | mouse left, left alt | right trigger, |
| `climb`, `dive` | | right shoulder, left shoulder |

| Wii Remote | `[remote_keys]` | `[remote_buttons]` |
| --- | --- | --- |
| `one`, `two` | q, space | west, south |
| `a`, `b` | e, f | east, north and right trigger |
| `plus`, `minus`, `home` | enter, tab, escape | start, back, guide |
| `up`, `left`, `down`, `right` | w, a, s, d and the arrows | d-pad and left stick |
| `point_up`, ... | the mouse on the TV picture | both sticks |

Where a game has the GamePad's player look around through it, the mouse looks
around without a button held, and `free_mouse` gives it back for menus. On a
controller without motion sensors the right stick does the same. `shoot` fires;
with a bow, hold it to draw and let go to shoot. `climb` and `dive` stand in for
the right stick in games that steer with it.

```toml
[gamepad_keys]
zr = "space, mouse back"
a = "enter"

[remote_buttons]
two = "right trigger"
```

Keys go by their letter, digit or symbol, or by a name such as `left ctrl`,
`page up`, `keypad 5` or `mouse middle`; [`names.rs`](rust-nl/nl-input/src/names.rs)
has all of them.

### Resolution

```toml
[graphics]
render_scale_percent = 200
gamepad_render_scale_percent = 100
```

Both take 50 to 800, where 100 is the size the Wii U used. High values need a lot
of graphics memory: at 400, Luigi's Ghost Mansion takes about 7 GB and runs at
about 54 frames per second on an RTX 4060 laptop. Nothing above 400 has been
tested yet.

### Environment variables

| Variable | Effect |
| --- | --- |
| `NL_GAMEPAD_RECORD=<file>` | Records GamePad input samples |
| `NL_GAMEPAD_PLAY=<file>` | Replays recorded GamePad input samples |
| `NL_NAME=<name>` | Local player name (`Player` by default) |
| `NL_MII=<file>` | Optional `.ffsd`/`.cfsd` Mii file |
| `NL_TRACE` | Prints frame, input and online status every 600 frames |

See [`rust-nl/README.md`](rust-nl/README.md) for Rust workspace details.

## Adding a game

Start from [`configs/generic.toml`](configs/generic.toml), run `nwiiu-analyze`
to get the SHA-256 fingerprint and entry point, and fill in `[target]`:

| Key | Effect |
| --- | --- |
| `project_name` | Human-readable title and default target prefix |
| `target_prefix` | Generated CMake target prefix (`<prefix>-native`) |
| `rust_core` | Links `rust-nl` (`nl_core`) and enables `nl_*` hooks |
| `[target]` | `sha256`, `entry_point`, `title_id`, `title_version` |
| `[port]` | `fullscreen`, `gamepad_window`, `controllers` |
| `[hle_hooks]` | Guest block address to native routine hook table |
| `[whole_code]` | Address ranges where thread turns never yield |
| `[lock_first]` | A mutex that the lock call returning to one address takes before its own |
| `[sideways_remote]` | `address` of a word and its `values` while Wii Remotes are held sideways |

`nWiiUAnalyzer/Ghidra/ExportWiiUProfile.java` can generate a starting profile
and symbol CSV from Ghidra with GhidraRPXLoader.

## Credits

- [nWiiURecomp](https://github.com/BlackLineInteractive/nWiiURecomp) — upstream static recompiler and runtime foundation.
- [PS2Recomp](https://github.com/ran-j/PS2Recomp), [N64Recomp](https://github.com/N64Recomp/N64Recomp), [NWiiRecomp](https://github.com/BlackLineInteractive/NWiiRecomp) — static recompilation references.
- [Decaf-emu](https://github.com/decaf-emu/decaf-emu), [Cemu](https://github.com/cemu-project/Cemu), [Dolphin](https://github.com/dolphin-emu/dolphin), [WiiUBrew](https://wiiubrew.org/wiki/Hardware/GX2), [CafeGLSL](https://github.com/Exzap/CafeGLSL), [GhidraRPXLoader](https://github.com/decaf-emu/GhidraRPXLoader) — Wii U hardware, OS, and shader documentation.

## License

Licensed under the **GNU General Public License v3.0**. See
[LICENSE](LICENSE) for details.
Upstream portions © 2026 Volodymyr Vovchok (BlackLine Interactive).
