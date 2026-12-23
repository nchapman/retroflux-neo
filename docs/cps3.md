# CPS-3 processor, board and device comparisons

> Historical arcade work. For current scope and coverage see [Neo Geo MVS](mvs.md#cartridge-coverage).

These probes exercise devices and a generated program, not a game boot.
See the [reference baselines](capcom-baselines.md).

## CPS-3 SH-2 board comparison

The [SH-2 instruction interpreter](../src/cps3/sh2.rs) executes generated
instructions from vectors at zero. The [diagnostic board](../src/cps3/board.rs)
uses the existing sound, video, configuration and cabinet devices.
**Not a game loader or an adapter.** The CPU executes canonical integer,
divide, multiply/accumulate, transfer, control and exception instructions.
The [on-chip subsystem](../src/cps3/sh2/on_chip.rs) adds the free-running
and watchdog timers, vectored interrupts and two DMA channels. The
[bus tests](../src/cps3/board/tests/memory.rs) exercise mixed-width RAM,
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

**On-chip probe.** The [register trace](../src/cps3/board/tests/on_chip.rs)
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

**Instruction probe.** The [sweep](../src/cps3/sh2/tests.rs) tries all 65,536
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
The [tests](../src/cps3/board/tests.rs) include an initial countdown variant:
its first DMA crosses the last deadline, finishing the frame at 421,795
cycles. Both variants match again after the next interval.

**Independent reference.** Use the [pinned](reference.md) macOS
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

## CPS-3 peripheral probes

Red Earth (`redearth`, Europe 961121) and Street Fighter III: Third Strike
(`sfiii3`, Europe 990608) are distinct 384×224 parents. Both reach the
same CPS-3 device handlers. The isolated tests below cover word access, DMA, drawing and sound,
separately from the generated SH-2 board. Neither game boots in Rust yet.
It is not in the default build or advertised by the core.

Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps3::`.
The generated vectors in [the tests](../src/cps3/tests.rs) matched isolated
[FBNeo device calls](reference.md) on macOS arm64:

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

## CPS-3 cabinet and configuration

The six-button [cabinet ports](../src/cps3/io.rs) accept lines after
opposing-direction filtering. P1 kicks run backwards on the auxiliary
port; P2 strong kick shares the system word with credits and starts.
[Tests](../src/cps3/tests.rs) use isolated register transactions, not a
game or a player. At the [reference revision](reference.md),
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

## CPS-3 display comparison

The [standard-width renderer](../src/cps3/video.rs) and list DMA are available
with `diagnostics`, not through an adapter. Use the default buffered sprite
DIP and all layers. The [generated fixture](../src/cps3/video/tests.rs)
checks eight RGB565 frames against isolated `DrvCps3Draw` calls at the
[pinned revision](reference.md). Write the same pattern to the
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

**Renderer only.** For the two [private reference baselines](capcom-baselines.md#cps-2-and-cps-3-reference-baselines)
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
