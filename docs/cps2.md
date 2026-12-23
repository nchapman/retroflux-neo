# CPS-2 board and device comparisons

> Historical arcade work. For current scope and coverage see [Neo Geo MVS](mvs.md#cartridge-coverage).

These probes exercise devices and a generated program, not a game boot.
See the [reference baselines](capcom-baselines.md).

## CPS-2 dual-CPU board diagnostic

The [raster board](../src/cps/raster_board.rs) runs a generated, linear 68000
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
with the [pinned library](../retroflux.toml) in an empty working directory.
Select the `avsp` descriptor for display geometry only, not its game
initializer. Initialize the library, sound and timers; call `CpsInit`
with CPS-2, 64 KiB main, 64 KiB packed graphics, 128 KiB Z80 and
128 KiB samples. Supply the [generated main program](../src/cps/raster_board/tests.rs)
in little-endian words, packed graphics filled with 0xee (raw pen 1),
the [Z80 program](../src/cps/qsound/board/tests.rs) and the generated sample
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

## CPS-2 video probe

The [Rust renderer](../src/cps/video/cps2.rs) takes scroll RAM, register
snapshots, object RAM and a palette. It owns the delayed sprite list.
Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps::video::`.
The two boards share scroll spans and object tile geometry, not layer
priority, ROM layouts, object order or coordinate wrapping.

In a private diagnostic host on macOS arm64, repeat the
[reference runs](capcom-baselines.md#cps-2-and-cps-3-reference-baselines). Independently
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

The [video controller](../src/cps/video/cps2/controller.rs) drives the
renderer inputs from mapped byte accesses. It issues absolute deadlines
within the 197,886-cycle frame. The caller is responsible for instruction
overshoot. Check the generated [controller tests](../src/cps/video/cps2/controller/tests.rs)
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

## CPS-2 EEPROM probe

The [serial device](../src/cps/eeprom.rs) consumes port 0x40 writes and drives
bit zero of port 0x21. Start with 128 erased bytes, or supply a full image
at power-on. Compare with the pinned `eeprom.o` configured as in
`cps_run.cpp`, no backing file. Write, read past the last bit, erase and
read back all 64 addresses. Vary clock holds, malformed commands and reset
positions. Comparing output and all 128 bytes after **each** of 50,874
port writes or resets found no differences. This tests the device, not
the 68000 bus or the candidate's disk path.

## CPS-2 QSound probe

Both CPS-2 parents use the DL-1425 sound path, not the CPS-1 YM2151 and
OKI pair. Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps::qsound::`.
The [register test](../src/cps/qsound/tests.rs) exercises all 16 PCM voices,
three ADPCM voices, feedback, delays, both DSP modes, filter changes,
clipping and muting. The device runs at 60 MHz / 2,496; synchronize writes
and status reads against 134,160 sound CPU cycles per 805-pair block.

An isolated comparison on macOS arm64 with the [pinned FBNeo objects](reference.md)
(`qs_c.o`, `burn_sound.o`) matched all 30,800 status reads and 11,270
stereo pairs directly. To reproduce, attach the generated 128 KiB sample
region, initialize four-point interpolation at 48 kHz, unity gains, then
call `QscNewFrame` for each of 14 blocks. Supply the test cycle count
to `ZetTotalCycles` at each poll, read status before and after the listed
writes and finish with `QscUpdate(805)`. The Rust test keeps checksums
of the two streams per block. These are device inputs, not a recording.
The [sound board probe](../src/cps/qsound/board/tests.rs) runs the 8 MHz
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
