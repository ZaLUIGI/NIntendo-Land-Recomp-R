# rust-nl

The part of the Nintendo Land port written in Rust. The workspace builds a
static library that the runtime links, and the game's recompiled code reaches it
through hooks bound in `configs/nintendoland.toml`.

## Crates

`nl-ffi` is the C interface. Its library is named `nl_core` and builds as a
static library and an rlib. It has the three native functions behind the hooks
of the Nintendo Land profile, which get the processor and memory of the thread
that reached the hooked address. They read and write that memory through
`nl-machine`, leave alone a range it refuses, and carry changed registers back.
`build.rs` runs cbindgen and writes `nl-ffi/include/nl_core.h`.

`nl-input` holds one reading of the GamePad as the game's read call fills it:
0xAC bytes, with helpers for the held buttons and the touch point. It also has a
text recording format with one line per change: the number of the read, a space,
then the sample in hex. A sample stays in force until the next line. Lines
starting with `#` are comments, and read numbers must go up.

`HostInput` turns a keyboard, a mouse and one SDL gamepad into that sample.
The left mouse button on the GamePad window is a touch on its screen. A press
shorter than the time between two reads still shows in one of them. Keys are
named by their place on a US keyboard:

| GamePad | keyboard |
| --- | --- |
| left stick | W A S D |
| right stick | arrow keys |
| d-pad up, left, down, right | T F G H |
| A, B, X, Y | space, left shift, E, Q |
| L, ZL, ZR, R | 1, 2, 3, 4 |
| stick clicks, left and right | V, M |
| plus | return or keypad enter |
| minus | backspace or tab |
| home | escape |

On a gamepad the buttons keep their places, so the bottom face button is B and
the right one A, and the analog triggers are ZL and ZR.

`Motion` works out how the GamePad is held. With nothing moving it, it lies flat
with its screen up. Holding the right mouse button and dragging up stands it
upright, about 300 pixels for a right angle, and dragging sideways turns it.
Letting go puts it back down. A gamepad with a gyroscope and an accelerometer
moves the GamePad with it.

It also holds one reading of a Wii Remote (0xF0 bytes) and
`remote_from_gamepad`, which turns a GamePad sample into what a remote held
sideways would report. The GamePad's d-pad and left stick directions become the
remote's directions turned a quarter (up gives right, down left, left up, right
down). A gives A, B gives 2, X gives B, Y gives 1, and plus, minus and home stay
as they are. The remote's pressed and released words come from the buttons held
in the previous sample. The device type, error and pointer bytes are zero and
the data format is 2, as the emulator reports them for a remote with no motion
source; acceleration is zero.

Online play (`nl-net` and `nl-online`) lives in the sibling `nl-online`
repository. This workspace builds offline by default; enable the optional
`online` feature on `nl-ffi` (`--features online`) when `nl-online` sits beside
this repository to turn on `NL_HOST`, `NL_JOIN` and `NL_PLAYERS`.

`nl-mii` works with Wii U Mii data and `nl-ffi` uses it for the Mii a player
sends to the lobby. It has the 96-byte
store record (`.ffsd` and `.cfsd` files, with the CRC-16 in the last two bytes),
a generator for new Miis from a seed, import from Mii Studio codes, loading and
saving Mii files in a folder, and `build_database`, which lays Miis out in the
3000 slots of the `FFL_ODB.dat` file the game reads its Miis from.

`nl-files` answers the console's file and save calls on folders of the host. A
title reads its own content, and writes only its saves and the storage beside
them.

`nl-guest` is what the console libraries share: the thread that makes a call,
the list of calls, and the C interface the runtime's `RustLibrary` binds them
by.

`nl-system` holds the small system libraries, which answer for a console that
is offline, in the foreground and without Wii Remotes. Its GamePad camera sees
black and its microphone hears silence. The alarms, the messages a title prints,
zlib, the serial and video registers and the GamePad readings are here too.

`nl-sound` is the sound library. It mixes the voices a title starts into frames
of 3 ms, lets the title change each one, and keeps them for the host to play.

`nl-coreinit` holds the coreinit library's state and all its calls: threads,
mutexes, events and message queues, the heaps, memory and time functions,
`OSDynLoad` stubs and the system settings. The runtime asks it for heaps and
thread structures through a few C functions.

`nl-gx2` holds the graphics library's state, all its calls, display lists and
surface copies.

`nl-machine` holds the game's memory and runs its code: the native blocks, the
handlers for imports and an interpreter for the rest, built on the instructions
of `nl-ppc`. The runtime's `GuestMemory` and `Executor` are thin C++ classes
over it. A refused access or instruction reaches C++ as a `GuestFault`. It also
has the native replacement of the titles' Yaz0 decoder.

`nl-surface` knows how the console lays out pictures in memory. It works out the
size and place of every mip level, finds a pixel in its tiles, and decodes a
surface into rows that `nl-render` uploads. It also copies one surface into
another.

`nl-shader` reads the console's shader programs. It turns vertex and pixel
shaders into GLSL and compiles that to SPIR-V with the shaderc library. The
build finds shaderc through `NWIIU_SHADERC_LIB_DIR`, which CMake sets, or else
`VULKAN_SDK`; C++ programs that link `nl_core` link shaderc themselves. It also
reads the fetch shader, which says where each vertex attribute comes from, and
converts those attributes into the words a vertex shader gets. It reads and
writes the pack file of translated shaders too, and works out the id a program
is found by there.

`nl-draw` is the display behind the game's GX2 calls. `nl-gx2` tells it of
each event, and it copies out of the graphics state what a draw needs, so that
nothing stays borrowed while it reads the game's memory. It finds the shaders
the game points at in the pack, reads the indices, vertices, textures and
uniform blocks from the game's memory, makes lists out of strips, fans and
quads, works out blending, depth and targets from the GX2 state, and gives the
work to `nl-render`. It also handles clears, copies and scan-out, paces the
sound and counts what had to be left out. The runtime's `Gx2RenderBridge` is a
thin C++ class over `nl-draw/include/nl_draw.h`: it passes the renderer's own
shaders in, and makes the title's sound frames when asked.

`nl-kernel` shares one host thread between the console's three cores. It picks
the thread that runs next: each core gives its turn to its most important ready
thread, and the main thread never leaves core 1. It knows what each thread waits
for, when alarms go off and which thread runs a callback. A turn does not end in
code that the game profile lists under `[whole_code]`. It also keeps the
processor state of each thread and runs the turns, using `nl-machine` to execute
them, `nl-coreinit` for the clock and `nl-sound` around the audio callbacks. It
writes what changed to the title's memory. The runtime's `Machine` is a thin
C++ class over `nl-kernel/include/nl_kernel.h`, so every build of the runtime
links this workspace. A turn that stops the title is handed back to C++, which
makes the stop report or lets an exception through.

`nl-ppc` is what recompiled game code is made of: the state of a processor core,
the game's memory, and one function for each instruction. The functions are
inlined into the code that calls them. It has no dependencies, because every
file of game code is compiled against it. It also keeps the list of
instructions that a host changed after loading the title, whose blocks do not
run.

`nl-recompiler` writes that code. It turns the blocks that the analyzer found
into Rust files: a function for each block, one call for each instruction, and a
dispatcher that runs block after block until it meets an address in another
file. `fixtures/instructions.rs` has every instruction once. Its unit test
writes that file again when the output changes, and the runtime's
`recompiled_code_test` compares each instruction with the interpreter.

`nl-analyzer` is the program analyzer. It reads a game profile and an RPX,
finds the functions and their basic blocks, writes the manifest and lays the
program out in guest memory with `nl-machine`, with its imports, branch
overrides and the processor's start values. Its binary is `nwiiu-analyze`;
without `--config` or `--any-title` it accepts only the build in
`configs/analyze-default.toml`. The runtime and the interpreter runner still
call the C++ analyzer in `nWiiUAnalyzer`.

`nl-tools` is `nwiiu-recompile`. It looks through a game's content folder for
shaders, inside Yaz0 and SARC files and the GFD, SHARC-FB, model and particle
containers, translates them with `nl-shader` into a pack, and writes the project
of a recompiled game: the code through `nl-recompiler`, the runner, the module
and the CMake file. Without `--config` it uses the profile in
`configs/analyze-default.toml`. The `core-hooks` feature, which CMake turns on
with `NWIIU_NL_CORE`, lets a profile bind the core's hooks. CMake builds both
programs with cargo and copies them into the build folder.

`nl-render` is the window side on SDL. It draws what the game asks of GX2 with
SDL's GPU API on Vulkan, reads the keyboard, mouse and gamepad from the
windows' events, and plays the TV's sound, resampled to 48 kHz stereo. Its C
interface in `nl-render/include/nl_render.h`, which cbindgen writes, is what the
runtime's renderer test drives. It links SDL 3 through
Rust's `raw-dylib` on Windows, so building it needs no SDL files; running
anything that draws needs an `SDL3.dll` built with Vulkan (vcpkg's `sdl3[vulkan]`).

## Building

The runtime's CMake runs `cargo build --release` for `nl-ffi` and `nl-ppc` and
links `target/release/nl_core`. It calls `rustc` itself for each file of game
code, so a change in `nl-ppc` compiles the whole game again. It needs `cargo`
and `rustc` on the PATH. `NWIIU_NL_CORE` adds the
game's hooks and the renderer; `tools/build-port.ps1` turns it on for a profile
with `rust_core = true`.

To run the unit tests by hand:

```bash
cd rust-nl
cargo test
```

## Hooks

| name | where the Nintendo Land profile binds it |
| --- | --- |
| `nl_frame_tick` | the start of the game's end-of-frame routine, the one that calls `GX2SwapScanBuffers` |
| `nl_vpad_hook` | where the game's only `VPADRead` call returns |
| `nl_padscore_hook` | where the game's only `KPADReadEx` call returns |

`nl_frame_tick` counts frames. `nl_vpad_hook` counts the game's GamePad reads and
keeps the latest sample, taking it from the reader object the game passes in
`r31`. `nl_padscore_hook` counts the Wii Remote reads of each channel, taking the
slot from `r31` and the first slot from `r30`; the slots are 0xF08 bytes apart.
The state lives in `nl-ffi/src/session.rs`.

## Environment

The core reads these when the first hook runs.

| variable | effect |
| --- | --- |
| `NL_GAMEPAD_RECORD=<file>` | creates the file and writes the GamePad into it in the recording format, one line each time a read returns a sample different from the one before. If the file cannot be created or written, the core prints a message and stops recording |
| `NL_GAMEPAD_PLAY=<file>` | reads a recording. From the first read it names, each GamePad read gets the sample in force: the core writes it into the game's sample buffer, clears the reader's error word and sets the sample count to 1. Earlier reads are left as the game got them. A file that cannot be read or parsed is reported and ignored |
| `NL_TRACE` | any value turns on a line on stderr every 600 frames with the frame number, the GamePad read count, the Wii Remote read count of each channel, the held buttons, the touch point, and the online role, seat and play frame. It also prints a line when online play starts |
| `NL_HOST=<ip:port>` | hosts an online session on that address |
| `NL_JOIN=<ip:port>` | joins the session at that address. The connection is tried in the background once a second for up to a minute |
| `NL_NAME=<name>` | the player's name, `Player` if not set |
| `NL_MII=<file>` | a `.ffsd` or `.cfsd` file with the player's Mii. Without it, or if it cannot be loaded, the Mii is drawn from the name |
| `NL_PLAYERS=<n>` | host only, 2 to 5, default 2: play starts when that many players are in |

With neither `NL_HOST` nor `NL_JOIN` the core stays offline. If both are set, or
an address or player count is bad, or the host cannot bind, the core prints a
message and stays offline.

A read that `NL_GAMEPAD_PLAY` supplies is not written by `NL_GAMEPAD_RECORD`.

## Online play

Every machine runs the whole game. Each one's own player drives its emulated
GamePad; the core turns that player's GamePad sample into what their seat needs
(the sample itself for seat 0, `remote_from_gamepad` of it for a remote seat).
Play starts when the host has enough players; the first GamePad read after that
is frame 0. On the GamePad read for frame `G` the core sends the local sample
for frame `G + 3` (and, on frame 0, for frames 0 to 2 as well), then waits up to
five seconds for frame `G`. It writes the GamePad sample of seat 0 over the
game's first sample, clears the reader's error word and sets the sample count to
1. Each Wii Remote read does the same for the seat of its channel (channel
0 is seat 1) when the frame has a sample of the right size for it. Reads before
play starts are left as they are.

If a frame does not arrive in time, the connection closes, or the host refuses
the player, the core prints a line and goes offline for the rest of the run, and
the game reads its own devices again. When a client leaves, the host goes on
and its frames no longer have that seat, so that remote is left as the game
read it.
