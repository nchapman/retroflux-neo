# Retroflux Neo — FBNeo arcade port

The project covers FBNeo arcade boards, including Neo Geo, Capcom CPS,
Sega, Konami, Cave and Toaplan. Organize coverage by hardware family and
driver variant, not by title count. Keep firmware, memory maps, controller
layouts and clock policies specific to the hardware that needs them.

See the [proposed architecture](docs/architecture.md) for machine boundaries,
CPU reuse decisions and implementation gates across the first families.

## First experiment: Neo Geo MVS

Match the pinned software FBNeo core, including its quirks, from cold boot
through a reviewed event. Follow [port verification](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/docs/port-verification.md).
The SDK and libretro export share the MVS machine. No content selects a
generated board self-test. Unsupported cartridges fail rather than falling
back to that test.

### MVS reset probe

With authorized files from the [two pilots](suites/gameplay/README.md),
run once for each parent. Use the reviewed parent and firmware hashes;
member CRC checks identify a layout, not a trusted archive.

```sh
mise exec -- cargo run --locked --release --features diagnostics --example mvs_reset -- "$PARENT" "$BIOS"
```

The diagnostic validates the complete parent and the three required board
members, assembles the 68000 program and checks reset SSP, PC and first fetch.
Both private parents reached the Europe/Asia v6 BIOS entry. It does **not**
execute that instruction, render a frame or run through the SDK adapters.
The separate `mvs::Boot::verification` diagnostic consumes that bus and
executes the BIOS. No game data is written.

The [first CPU comparisons](docs/cpu-traces.md) show that the guest CPUs
cannot be dropped in unchanged. The diagnostic now uses an arcade-specific
68000 fork with its own tests. It clocks 264 lines at 768 cycles per line,
models work and backup RAM, input wires, palette and video ports, IRQs,
the watchdog deadline and the ticking verification calendar. Watchdog
expiry restarts the devices without clearing work RAM or consuming a hidden
frame. A host reset clears work RAM and advances one hidden interval.
It renders the standard fixed and sprite layers in XRGB8888
and synthesizes YM2610 audio. The 4 MHz Z80 runs M1, including bank changes,
NMI, timers, ADPCM end flags and IRQ delivery.

For a focused offline check, replayed every recorded input of each frozen
pilot against the trusted reference with fresh directories. In a separate
process, advanced Rust from cold boot with those same P1 inputs. Compared
the complete 65,536-byte system RAM after each step, without injection of
any reference bytes into the guest:

| Pilot | Steps | RAM mismatches | 68000 PC/clock mismatches | Z80 PC/clock mismatches |
| --- | ---: | ---: | ---: | ---: |
| Metal Slug | 5,120 | 0 | 0 | 0 |
| Puzzle Bobble | 4,608 | 0 | 0 | 0 |

The CPU positions are an additional diagnostic using a separate local
relink of the same build objects with a read-only clock and PC observer.
Compared RAM and video against the pinned binary itself. A private harness
compared BLAKE3 of Lab's canonical video (width, height, presentation count
and RGBA) at every step. It modeled FBNeo's startup buffer reallocation as
an empty first presentation, then converted the board raster on each step:
zero differences for Metal Slug (304×224) and Puzzle Bobble (320×224).
The same diagnostic matched BLAKE3 of all 811 signed stereo pairs per
step against the pinned binary: zero PCM differences on either route.
ADPCM completion and timer ordering both mattered. With synthesis but
premature timer delivery, the first PCM differences were Metal Slug 2,673
and Puzzle Bobble 906. Dispatching the timer after the crossing I/O
instruction, then reloading from its completion, resolved both.
Separately, [Lab compared the export](suites/gameplay/README.md#rust-candidate-replay)
including delivery and AV metadata. Use the verification option only for
the patched build; regular loads sample host UTC at startup.

### Additional parent layouts

The [frozen diagnostics](suites/gameplay/diagnostics/frozen.md#rust-candidate-results)
exercise standard MVS program banking, multi-socket assembly, and the
extended CPS-1 graphics layouts. MVS saves the active bank in former
zero padding. The first Blazing Star run stopped at step 262 on watchdog
expiry; replay now continues through step 6,384. The board test covers
the strict eight-frame threshold and distinguishes host reset from an
internal restart.

Standard CPS-1 supports mixed byte and word graphics banks, star planes,
FM-only sound and the four-way cabinet gate. The latter saves its prior
axis with the board. For vertical displays the raw capture remains 384 × 224
with 3:4 aspect; this checks the libretro payload, not frontend rotation.

### CPS-1 main board

`cps::ProgramBus::load` validates the Final Fight and Street Fighter II
parents, including present optional PLDs. Both private archives passed:
`reset_fetch` returned SSP/PC `00ff1000/0005e7ac` for Final Fight and
`00000000/0000040e` for Street Fighter II. Do not apply the MVS stack
check to these boards.

For a board-only comparison, pass the loaded program to `cps::Boot::new`.
For each cold boot, compare `system_ram()` after each `advance` with
FBNeo's system memory after the corresponding step. Use the pinned
verification build, default DIPs, no firmware, fresh save and system
directories, 100% CPU speed, native refresh, fixed skip 0, 48 kHz sound
and patched sets disabled. Leave the cabinet untouched for this probe.

| Parent | Steps | Steps RAM changed | RAM differences | Nonuniform images | Video differences |
| --- | ---: | ---: | ---: | ---: | ---: |
| Final Fight | 5,120 | 5,018 | 0 | 5,080 | 0 |
| Street Fighter II | 5,120 | 5,037 | 0 | 5,025 | 0 |

The private probe compared every byte of work RAM and every presented
image. Step 1 has no video callback. For steps 2–5,120, normalize
`screen()` from XRGB8888 to Lab's 384 × 224 RGBA capture with opaque
alpha. The oracle reports 4:3, 59.63 Hz and 805 stereo pairs per frame
(48,002.15 Hz). Compare every `audio()` pair as little-endian signed
16-bit PCM, including step 1. The final YM2151 + OKI mix matched the
pinned core on all 5,120 steps of each parent (3,396 non-silent frames
in Final Fight, 4,152 in Street Fighter II). Both channels were identical
on these boots; synthetic tests exercise separate panning. This does
**not** establish gameplay parity. Each parent ran in a
fresh process without a player; neither counts as a route.

A separate observer-only relink captured the sound CPU clock, PC,
MSM6295 busy flags and the stereo buffer between OKI rendering and
YM2151 mixing. Across the same 5,120 steps per game, the Rust clocks,
PCs, flags and `adpcm()` samples matched on every step, including 2,486
non-silent OKI frames in Final Fight and 3,964 in Street Fighter II.
Use default linear sample interpolation. Each 805-sample mono block
must equal both reference channels before FM. This diagnostic relink
is **not** the pinned oracle for gameplay or mixed audio.

### CPS-1 adapter and reset probe

Use the [pinned oracle](retroflux.toml), default DIPs and the five
[reference settings](suites/gameplay/presets/cps1.json) for both. Each
parent is self-contained: no firmware, RTC or battery storage.

| Parent | SHA-256 of private archive | Classic pad (P1 and P2) |
| --- | --- | --- |
| `ffight` | `a7cc8894488ee126851ee1f45eccb99e6da96f63b5bbd31689adaf08f7a37eab` | B attack, A jump, Y special |
| `sf2` | `4abbfccd30caf163f18064bf8c27b2780f370d67d34ee802999dcbb7e6436a30` | Y/X/L punches, B/A/R kicks (weak to strong); L2/R2 triple punch/kick |

Use D-pad, Select for coin and Start for each player. The SDK descriptors
are static; they name pad positions, not the buttons on every cabinet.
The Lab preset contains only Final Fight. After reviewing the model pilot,
we recorded Street Fighter II separately. Both [frozen gameplay routes](suites/gameplay/diagnostics/frozen.md)
matched the Rust export on video, audio, AV and system RAM.

On both parents the pinned FBNeo build vs native, and Rust export vs
native, matched each step on video, audio, AV and system RAM for 5,120
untouched steps, warm reset and 5,120 further steps. Compare RAM immediately
after reset, too. Reset consumes one hidden interval, not a new power-on.
Final Fight previously diverged on audio at step 2,441 after reset: two
YM2151 deadlines fell in the same terminal Z80 T-state. The timer test
covers this without game data.

In a separate probe, cold-reload both Rust hosts at steps 0, 1, 131,
2,370, 2,440, 3,000 and 4,133 and exchange 327,680-byte snapshots.
Compare with an uninterrupted machine through step 5,120 and exchange
again immediately after reset. Both parents matched, including another
5,120 steps of native/export continuation. Corrupt states were rejected;
the native state remained unchanged, and the libretro host retired its
session. Do not load FBNeo snapshots into Rust.

### CPS-2 and CPS-3 reference baselines

The [pinned RTC build](retroflux.toml), default DIPs, Classic pads and the
same five [options as CPS-1](suites/gameplay/presets/cps1.json) booted
each parent in isolation, without external firmware. These tests use
**no player inputs**. They are neither gameplay nor Rust parity. Short
names and controls follow `capcom/d_cps2.cpp`, `cps3/d_cps3.cpp` and
`burner/libretro/retro_input.cpp` at [the reference revision](docs/reference.md).

| Parent | Europe revision | SHA-256 of private archive | Classic pad |
| --- | --- | --- | --- |
| `avsp` | 940520 | `071eec705cb1f9fed8c5f54684e5946e4a1502006b4511575a42134ff5197aec` | Y attack, B jump, A shot; 3 players |
| `sfa3` | 980904 | `48b1bc6f4ea7553b5331d22bdf040cff4ffd867ef6c9220faf6cf1f7799cc3ce` | SF layout |
| `redearth` | 961121 | `26beb691702dc9b31303a9bc021dfe4421a064b4a15bf7a421c37459717856f4` | SF layout |
| `sfiii3` | 990608 | `8b9a0002654f289e37f58c3e26bb4111fde105e75a0834c80fa2e660f4b116d8` | SF layout |

Select inserts a credit; Start and D-pad per player. SF layout: two players,
Y/X/L punches and B/A/R kicks in increasing strength. Both CPS-3 parents
contain a 512 KiB BIOS. SHA-256 of the uncompressed firmware:

- `redearth`: `237c6a50268dcbaae2d21fb577e94f385a54a9064a051d4e7f1c20417f6bba9b`
- `sfiii3`: `17a2364368d57f816f1c04b984df88b44e02225201dc5c8478964319585a3d3f`

Run twice in separate processes with one parent and fresh empty system and
save directories per launch. With the pinned SDK, collect `Capture` video,
audio and AV plus the entire libretro system RAM every step. Run 5,120
steps, call reset, run another 5,120. Both launches matched at every
step for every parent. Step one had no video payload; keep the step.
CPS-2 exposes 65,536 bytes of system RAM and 805 stereo pairs per step;
CPS-3 exposes 524,288 bytes and 806 pairs. Alien vs. Predator stayed
silent throughout; the others produced nonzero samples.

| Parent | Distinct video payloads cold / reset | SHA-256 of 10,240 step records |
| --- | ---: | --- |
| `avsp` | 1,603 / 1,605 | `c06ff1092b494e586fd5bd3701495fd323b2eae12832a9bea930ca2123095954` |
| `sfa3` | 3,391 / 3,265 | `96f1a8fddd9ce7d3abc956c3736f15a7439c8e68b8281aac1758d07d58a5592a` |
| `redearth` | 3,172 / 3,174 | `674f6354de56286e77815b9fe8b39ae1c8ee88d30a4b015aa04d09cdd653d590` |
| `sfiii3` | 2,895 / 2,898 | `494437dec3d9b9273498a599a4019c9316dc2535578bb25df6c417ab4b258148` |

Each step record concatenates four raw BLAKE3 digests in the order above.
Hash present AV as byte 1 followed by the metadata, absent AV as empty.
These diagnostic hashes are not Lab locks.

**Do not reuse saves for cold recording.** Each core session reported zero
libretro save RAM bytes. After 256 steps, reset and 256 more steps, close
the session: CPS-2 saved 128 bytes per game and CPS-3 saved 512. Relaunch
with just that save directory restored. For each parent, two independent
chains produced identical saves and identical relaunch traces, but the
relaunch differed from cold boot. Keep this as a separate persistence test.

### Capcom device media

The diagnostics feature exposes `cps::raster_board::Media` and
`cps3::Media`. Both take the parent ZIP with `Media::load` and attach it
to a generated test program with `media.power_on(program, configuration)`.
Neither selects nor executes a game's main program. The layout ID names
the device regions only. These are **not** additional playable catalog entries.

Private checks validated each of the ten CPS-2/3 locks and recording
content IDs, then ran the associated device regions for 64 frames, resetting
before frame 33. On CPS-2 a 68000 loop incremented work RAM with interrupts
masked; every board produced 384 × 224 and 805 stereo pairs per step and
visited six or seven distinct end-of-frame Z80 PCs. On CPS-3 the SH-2
requested a 256-color DMA from the beginning of the interleaved region and
started the looping voice from the generated board test, then spun with
interrupts masked. Every layout completed two transfers and produced nonzero
PCM in all 64 frames. These are execution checks, not oracle comparisons.

### CPS-2 dual-CPU board diagnostic

The [raster board](src/cps/raster_board.rs) runs a generated, linear 68000
program from its reset vectors. It drives both interrupt handlers, video
RAM, palette strobe, sprite list, beam reads, and the low-byte mailbox.
The sound CPU runs its own bank and DSP test. Neither processor takes
state from an oracle. Run:

```sh
mise exec -- cargo test --release --locked --lib --features diagnostics cps::raster_board::
```

**No game boot or gameplay claim.** This is the hardware path for test
programs, not a parent loader or an SDK/export game mode. It assumes
default digital volume with no service adjustments. The first four
frames use the initial double gain. A separate small program reads the
cabinet and writes the last EEPROM word over the serial bus.

To reproduce the independent macOS arm64 comparison, use a private host
with the [pinned library](retroflux.toml) in an empty working directory.
Select the `avsp` descriptor for display geometry only, not its game
initializer. Initialize the library, sound and timers; call `CpsInit`
with CPS-2, 64 KiB main, 64 KiB packed graphics, 128 KiB Z80 and
128 KiB samples. Supply the [generated main program](src/cps/raster_board/tests.rs)
in little-endian words, packed graphics filled with 0xee (raw pen 1),
the [Z80 program](src/cps/qsound/board/tests.rs) and the generated sample
pattern. Call `CpsRunInit`, then `Cps2Frame` 64 times with frame numbers
1–64 and reset asserted only at 33. Use 100% CPU speed, all layers
and objects, XRGB8888, 48 kHz and four-point interpolation.

The direct comparison matched all 64 frames: 63 nonblank, 64 with
nonzero sound. Each record has five little-endian u32s (68000 PC and
frame cycles including overshoot, Z80 PC and frame cycles including
overshoot, object bank), 384 × 224 little-endian XRGB words, 805 signed
16-bit stereo pairs, 64 KiB of work RAM, then both 4 KiB Z80 RAM pages
(shared first). The Rust test checks the concatenated records against
BLAKE3 `96ffe0e24db1986a240be21e7ef0c766e0ecaf8f57ef89b0452d255ecaee6d1c`.
This is not a Lab lock. No game images or recordings enter this probe.

### CPS-2 video probe

The [Rust renderer](src/cps/video/cps2.rs) takes scroll RAM, register
snapshots, object RAM and a palette. It owns the delayed sprite list.
Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps::video::`.
The two boards share scroll spans and object tile geometry, not layer
priority, ROM layouts, object order or coordinate wrapping.

In a private diagnostic host on macOS arm64, repeat the
[reference runs](#cps-2-and-cps-3-reference-baselines) above. Independently
load the graphics from the parent ZIP in Rust. For a decoded comparison,
invert FBNeo's packed pens and reverse each group of eight. Observe
`CpsRam90`, the inactive 8 KiB object table, `CpsSaveFrg[0]`, the
`CpsSaveReg` slices and `nRasterline` after each step. Supply the raw
`CpsSavePal` latch and the live page mask at register 0x70 to Rust.
Check all 2,048 visible colors against `CpsPal` (index XOR 15), then
compare every rendered RGB pixel with the SDK capture. Keep the Rust
object latch across warm reset. The first step of each phase had no
video presentation. No frames or device data are bundled.

| Parent | Decoded pens | Palette checks (frames) | Presented cold + reset | Differences |
| --- | ---: | ---: | ---: | ---: |
| `avsp` | 25,165,824 | 10,240 | 5,119 + 5,119 | 0 |
| `sfa3` | 67,108,864 | 10,240 | 5,119 + 5,119 | 0 |

Neither trace exercised a visible raster split. Splits, malformed
intervals and priority ties have generated tests. These are isolated
graphics comparisons with reference-driven register and memory inputs,
not a Rust board boot, bus-timing check or gameplay comparison.

The [video controller](src/cps/video/cps2/controller.rs) drives the
renderer inputs from mapped byte accesses. It issues absolute deadlines
within the 197,886-cycle frame. The caller is responsible for instruction
overshoot. Check the generated [controller tests](src/cps/video/cps2/controller/tests.rs)
against `CpsRunRasterFrame(2)` in the pinned `cps_run.cpp`. Use an
isolated clock that reaches each requested deadline exactly. Sample the
two line counters and beam position at each CPU boundary and interrupt.
Mark register bytes 17 and 21 with the accumulated IRQ levels and the
frame-local run count respectively; check the markers at each split.

For frames `f` from 0 through 127, reset before 0 and 64, set the X latch
to `f` and write the two vertical registers and horizontal register:

- `(17 × f) % 262`, `0x8000 | ((13 × f) % 37 + 1)`, and `59 × f`
  (horizontal zero instead on multiples of seven).
- From frame 64 on, every thirteenth run boundary `n` (one-based), after
  sampling, write `0x8000 | ((n + f) % 17)` to register `n % 3`
  (vertical 0, vertical 1, horizontal).

All 34,465 run boundaries, 1,195 interrupts (125 level 2, 1,067 level 4,
three level 6) and 928 interval records matched. This exercises visible
splits without any game input or CPU instruction execution.

### CPS-2 EEPROM probe

The [serial device](src/cps/eeprom.rs) consumes port 0x40 writes and drives
bit zero of port 0x21. Start with 128 erased bytes, or supply a full image
at power-on. Compare with the pinned `eeprom.o` configured as in
`cps_run.cpp`, no backing file. Write, read past the last bit, erase and
read back all 64 addresses. Vary clock holds, malformed commands and reset
positions. Comparing output and all 128 bytes after **each** of 50,874
port writes or resets found no differences. This tests the device, not
the 68000 bus or the candidate's disk path.

### CPS-2 QSound probe

Both CPS-2 parents use the DL-1425 sound path, not the CPS-1 YM2151 and
OKI pair. Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps::qsound::`.
The [register test](src/cps/qsound/tests.rs) exercises all 16 PCM voices,
three ADPCM voices, feedback, delays, both DSP modes, filter changes,
clipping and muting. The device runs at 60 MHz / 2,496; synchronize writes
and status reads against 134,160 sound CPU cycles per 805-pair block.

An isolated comparison on macOS arm64 with the [pinned FBNeo objects](docs/reference.md)
(`qs_c.o`, `burn_sound.o`) matched all 30,800 status reads and 11,270
stereo pairs directly. To reproduce, attach the generated 128 KiB sample
region, initialize four-point interpolation at 48 kHz, unity gains, then
call `QscNewFrame` for each of 14 blocks. Supply the test cycle count
to `ZetTotalCycles` at each poll, read status before and after the listed
writes and finish with `QscUpdate(805)`. The Rust test keeps checksums
of the two streams per block. These are device inputs, not a recording.
The [sound board probe](src/cps/qsound/board/tests.rs) runs the 8 MHz
Z80 with four evenly spaced main-clock synchronization points per frame.
Link the same isolated observer with the pinned Z80, timer, `qs` and
`qs_z` objects. Use zeroed 4 KiB shared and private pages, unity gain,
`QsndNewFrame`, four `QsndSyncZ80` calls and `QsndEndFrame`. Reset the
Z80 and call `QsndReset` before the first frame and halfway through.
Compare PC, elapsed cycles and three mailbox bytes at every checkpoint,
then all stereo pairs and both complete pages at every frame end.

| Sound program | Frames incl. restart | Checkpoints | Stereo pairs | Differences |
| --- | ---: | ---: | ---: | ---: |
| Generated timer, bank and PCM test | 32 | 128 | 25,760 | 0 |
| Alien vs. Predator | 10,240 | 40,960 | 8,243,200 | 0 |
| Street Fighter Alpha 3 | 10,240 | 40,960 | 8,243,200 | 0 |

For the parent tests use `SoundRoms::load` for Rust and independently
assemble the reference sound regions in driver order, reversing the
bytes in each sample word. With no commands from the main CPU **both
parent runs were silent**. Only the generated program tests audible
output here. No machine boot or gameplay claim for either title.

### CPS-3 SH-2 board comparison

The [SH-2 instruction interpreter](src/cps3/sh2.rs) executes generated
instructions from vectors at zero. The [diagnostic board](src/cps3/board.rs)
uses the existing sound, video, configuration and cabinet devices.
**Not a game loader or an adapter.** The CPU executes canonical integer,
divide, multiply/accumulate, transfer, control and exception instructions.
The [on-chip subsystem](src/cps3/sh2/on_chip.rs) adds the free-running
and watchdog timers, vectored interrupts and two DMA channels. The
[bus tests](src/cps3/board/tests/memory.rs) exercise mixed-width RAM,
score controls, sound mirrors and width-specific register side effects.
The 58,176-byte transaction trace matched isolated pinned handlers across
eight address mirrors and all eight character banks (BLAKE3
`5f2cdc825b286bcce1d011b82f2c8ea769ef9604377d34009f00a8e4d9b2ec08`).
Graphics flash returns the reference's fixed ID; CD ports remain stubs.
Cache and unrelated internal registers remain unsupported.
The diagnostic deliberately rejects reserved words and undocumented aliases
even where FBNeo dispatches a NOP or ignores bits. This is not parity on
arbitrary instruction streams.

```sh
mise exec -- cargo test --release --locked --lib --features diagnostics cps3::
```

**On-chip probe.** The [register trace](src/cps3/board/tests/on_chip.rs)
matched isolated FBNeo `sh2.cpp` handlers at `88e7f4a5` (Clang `-O2 -fwrapv`),
BLAKE3 `e677d4fae56080c7dbac56314456c1d9a67dc646c0a48a74db77a377f8c53cd6`.
For each of 256 cases zero the core and extension, disable SCI link, use
512 bytes of big-endian work RAM and apply the test's `sh2_internal_w`
sequence. Sweep all FRT clocks and DMA sizes and address modes. For 128
steps charge the extra cycles, run the `Sh2Run` watchdog and DMA checks,
charge one base cycle and run the FRT check. Every fourth step append the
nine `sh2_internal_r` results in test order, internal level and vector
(zero when inactive), all little-endian u32s. Append raw RAM after each case.
This checks event logic, not reference instruction dispatch. A separate
Rust program exercises delayed IRQ entry, all three sources and reset.

As in the pin, priority ties favor FRT, DMA0, DMA1, then interval WDT;
the internal vector wins an external tie. Clearing CHCR alone does not
refresh the IRQ latch. External FRT clock and capture have no input and
watchdog mode does not reset the machine. Diagnostic reset cold-clears
WDT and DREQ too, unlike the upstream CPU-only reset. A 64-bit clock
tracks retired cycles across frames; 32-bit reference wrap is not tested.

**Instruction probe.** The [sweep](src/cps3/sh2/tests.rs) tries all 65,536
words, resetting CPU registers but retaining memory between instructions.
For the independent comparison use the pinned `sh2.cpp` handlers, dispatch
and cycle charges in isolation (Clang, `-O2 -fwrapv`, no busy-loop hacks).
Initialize 2,048 big-endian bus longwords at 0x02000000 and registers as in
the test. Write each word at offset 4096, including rejected encodings.
Select the reference's non-NOP IDs plus 0x0009, excluding noncanonical
aliases in groups 0 and 4 (unused bits must be zero). Enter each selected
handler with PC advanced two bytes, no pending delay or IRQ and one base
cycle. Compare little-endian u32s: opcode, cycles, masked destination PC,
slot address or zero, SR, PR, VBR, GBR, MACH, MACL, R0–R15. Append the final
2,048 longwords. All 53,752 records and final RAM matched BLAKE3
`126395f7d03d2cb00b4c16ce970331cc17e59756d877111653ac0c0874e2803c`.
This tests one operand context per encoding, not every input or an intact
reference core. Separate tests exercise signed limits, aliases between
registers, delayed control transfers, trap vectors and fault paths.

The board runs four absolute deadlines within 419,533 cycles. IRQ10
fires every third interleave across frame boundaries and on DMA
completion. Palette DMA interrupts a slice, runs a further 2,500 cycles,
clears busy and asserts IRQ10. A sync call still retires an instruction
if the deadline has already passed. IRQ12 follows the fourth interleave.
The CPU can carry a delay slot and a pending interrupt across frames.
The [tests](src/cps3/board/tests.rs) include an initial countdown variant:
its first DMA crosses the last deadline, finishing the frame at 421,795
cycles. Both variants match again after the next interval.

**Independent reference.** Use the [pinned](docs/reference.md) macOS
arm64 library for CPU and sound with a private host compiling the same
revision's `cps3run.cpp`. Select the Red Earth descriptor only for
geometry; don't call a game initializer. Map the generated 64 KiB ROM
as numeric longwords at zero, main RAM at 02000000, score RAM at
05040000, the driver's default word handlers and the sound word ports.
Use the test's 64 KiB sample pattern, zeroed configuration, all layers,
RGB565, 59.59 Hz and 806 stereo pairs. Run `cps3Frame` 32 times, resetting
the CPU from the test vectors and clearing volatile RAM, DMA and divider
state before frames one and seventeen. Keep EEPROM and PCM across reset.

Both programs matched on all 32 steps, each with 16 distinct images and
32 audible frames. Each 700,068-byte record holds little-endian u32 PC,
frame cycles and palette transfer count, 512 KiB main RAM, 384 × 224
RGB565 words, signed stereo pairs and the entire 512-byte EEPROM.
BLAKE3 of the 32 records in order:

- Immediate transfer: `c4cfd6738105ab9d3c463efb5bd89c9d54c46afee47c55ea205b09722ba5c579`.
- Late transfer: `8d1bd9fc9af007e02ccc37c2a75cad061473970ac67ef983a7f54c78eec26110`.

Six further release runs per program on M4 Max took 1.48–1.64 ms/frame
(range of means for `advance` alone, checking each record outside the
timer). There was no prior SH-2 implementation to benchmark against.
This measures a tight diagnostic loop, not gameplay performance or parity.

### CPS-3 peripheral probes

Red Earth (`redearth`, Europe 961121) and Street Fighter III: Third Strike
(`sfiii3`, Europe 990608) are distinct 384×224 parents. Both reach the
same CPS-3 device handlers. The isolated tests below cover word access, DMA, drawing and sound,
separately from the generated SH-2 board. Neither game boots in Rust yet.
It is not in the default build or advertised by the core.

Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps3::`.
The generated vectors in [the tests](src/cps3/tests.rs) matched isolated
[FBNeo device calls](docs/reference.md) on macOS arm64:

- PCM: ten successive blocks of 806 stereo pairs, including simultaneous
  voice clipping, a warm reset, repeated key writes and silence. The
  refresh truncates to 59.59 Hz; the internal sample budget uses whole
  Hz (631 samples at 59 Hz). Hash signed samples in output order.
- Palette: all 65,536 input words, direct and with eight DMA fade settings.
  Compare both guest words and RGB565 output. Direct writes replicate
  the green high bit; DMA does not. Transfers change colors immediately
  but request 2,500 SH-2 cycles before IRQ10.
- Character RAM: one list in bank six selects the substitution table,
  then exercises raw (including an unaligned longword source), six-bit
  and eight-bit expansion. Compare three 4 KiB spans in guest byte order.
  The reference asserts IRQ10 for each command without running the CPU
  between them; the diagnostic reports the asserted line once per list.

For an independent comparison, feed the test data and register writes to
`cps3SndWriteWord` / `cps3SndUpdate` with 48 kHz selected, and separately
to `cps3VidWriteWord` / `cps3WriteWord` with RGB565 packing. Read
`RamPal` in guest word order, `Cps3CurPal` in display order and
`RamCRam` in guest byte order before computing the test checksums.
These are component checks, not frozen routes or proof of gameplay.

### CPS-3 cabinet and configuration

The six-button [cabinet ports](src/cps3/io.rs) accept lines after
opposing-direction filtering. P1 kicks run backwards on the auxiliary
port; P2 strong kick shares the system word with credits and starts.
[Tests](src/cps3/tests.rs) use isolated register transactions, not a
game or a player. At the [reference revision](docs/reference.md),
compare the four active-low input words with `cps3ReadWord`. For each
of 64 EEPROM addresses, select, read, write, read the previous latch,
select via the mirror, then read again. The 320 read observations and
512 disk bytes give checksums `be5c85a4` and `34883715` respectively.
Only the first 128 bytes are mapped; retain the rest unchanged.

**Disk probe, not a game boot.** Run each parent in the pinned host
for 256 steps, reset, then 256 more steps. Closing the reference wrote
a 512-byte image, changing 36 bytes from zero on Red Earth and 42 on
Third Strike. Rust did not generate those game writes. Relaunch with
the saved image, then repeat separately with byte `i` set to
`(47 × i + 13) mod 256`. In both cases, before any normal step:

1. Compare all 64 selections and data reads to
   `Devices::with_configuration` using the same image.
2. Reset both, compare all 64 again, then close the reference and
   compare its whole file to `Devices::configuration`.

All four comparisons matched before and after reset, including all
disk bytes. Default DIPs 0x53 and 0x03 both clear the high bytes at
file offsets 0x23 and 0x53 on reset. Only the generated image changed
there. The host loads the file **after** driver initialization, so do
not apply that reset to newly imported bytes until the next reset.

### CPS-3 display comparison

The [standard-width renderer](src/cps3/video.rs) and list DMA are available
with `diagnostics`, not through an adapter. Use the default buffered sprite
DIP and all layers. The [generated fixture](src/cps3/video/tests.rs)
checks eight RGB565 frames against isolated `DrvCps3Draw` calls at the
[pinned revision](docs/reference.md). Write the same pattern to the
reference video regions, using guest byte order for character data and
`cps3VidWriteWord` for palette writes. Pulse `040c0082` from 9 to 8 to
copy the listed objects and global offsets. Changing their live RAM
without another pulse does not move objects. Map and scanline scroll,
full-screen zoom and the unscaled score overlay update immediately.
Test shadow pens, local and group flips, both score banks and the final
zero-zoom read of the previous origin. Run:

```sh
mise exec -- cargo test --release --locked --lib --features diagnostics cps3::video::
```

**Renderer only.** For the two [private reference baselines](#cps-2-and-cps-3-reference-baselines)
a separate host observed the video regions after each FBNeo step.
Use `cps3Scan` in read mode for Sprite RAM, Sprite List, Video REG,
the first eight Video REG_BUF words, Char ROM (score plane), Sprite ROM
(character RAM), `ss_bank_base` and `ss_pal_base`. Convert each character
longword to big-endian bytes. Supply the resolved `Cps3CurPal` entries,
not the raw color RAM. Keep the Rust display across reset. Compare each
384×224 image expanded to RGBA against the SDK capture, including the
geometry and single-presentation header. Each phase had 5,120 steps;
step one had no payload. Distinct counts below exclude that step.

| Parent | Distinct images cold / reset | Zoom values per phase | Compared images | Differing pixels |
| --- | ---: | ---: | ---: | ---: |
| Red Earth | 3,171 / 3,173 | 84 | 10,238 | 0 |
| Third Strike | 2,894 / 2,897 | 57 | 10,238 | 0 |

This tests how the renderer interprets video memory, **not** whether Rust
produces that memory from power-on. It is not a frozen gameplay route.

### Metal Slug pilot handoff

- **This pilot only:** Neo Geo MVS, one slot, P1 digital, Metal Slug parent. Exclude
  AES, CD, other boards, clones, other regions, UniBIOS, linked/multi-slot
  cabinets, unusual peripherals, multiplayer, cheats and ROM patches. Port
  maintainer reviews scope and pin changes; independent replay reviewer pending.
- **Reference:** libretro/FBNeo `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`
  plus the [published calendar patch](docs/reference.md#private-verification-build).
  [Source map and license constraints](docs/reference.md). [Private build pin](retroflux.toml)
  for macOS arm64 only; no redistribution.
- **Start:** Europe/Asia v6 MVS BIOS, clean storage, card disabled, default
  DIPs, Classic P1, P2 idle. [Preset](suites/gameplay/presets/mvs.json)
  requests normal CPU speed, native refresh, no fixed skip, 48 kHz audio.
  In verification only, start the RTC at 2018-06-01 00:00:00 (Friday),
  then tick from emulated cycles. No initial save state. Confirm the BIOS
  selection and resolved settings before acceptance.
- **Step:** frame 0 is loaded, before input. One Lab step is one `retro_run`.
  Track the input latch, 12 MHz 68000 cycles and synchronized 4 MHz Z80,
  raster/vblank IRQs, sprite/fix output and YM2610 drain. `NeoFrame` budgets
  from 15625 / 264 Hz and carries CPU excess cycles into the next frame.
  Check actual presentation (driver declares 304×224, 4:3), duplicates and
  stereo sample counts. The wrapper rounds an audio segment per step and
  reports its rate using the core's centi-Hz timing, not necessarily 48000.
- **Suite:** `mvs-pilot-04` is a private diagnostic, not the proposed
  `mvs-v1` acceptance suite. Mission 1, bridge contact and respawn verified. [Setup, generation, review and replay](suites/gameplay/README.md).
  Reuse an approved lock if supplied; never regenerate a missing asset.
- **Oracle and gap:** reference self-run: 1 matched, 0 differing, 0 blocked
  through frame 5,120 (video, audio, AV timing/geometry and system RAM).
  Rust export: also 1 matched, 0 differing, 0 blocked on the same channels.
- **Integration:** [Cross-restore](suites/gameplay/README.md#mvs-lifecycle-probe)
  matched an uninterrupted machine through both pilots, including separate
  disk-backed SRAM. Reset matched FBNeo and both Rust adapters through a
  second full replay. Invalid snapshots are rejected. Never compare opaque
  states between emulators. See [timing results](suites/gameplay/README.md#mvs-gameplay-timing).
- **Next test:** reuse the frozen MVS and CPS-1 inputs for
  regression checks. The model did not defeat an enemy and
  advance past the bridge crate; that coverage remains open.
