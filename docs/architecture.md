# Inside the Neo Geo MVS machine

Subsystem comparisons: [68000](m68k-parity.md), [Z80](z80-parity.md),
[display](mvs-video.md), [audio](mvs-audio.md), [calendar](mvs-calendar.md) and
[cabinet and storage](mvs-cabinet.md). See also [cartridge slots and firmware](mvs-slots.md).

The [SDK adapter](../src/adapter.rs) owns host callbacks. It
constructs a [`ProgramBus`](../src/mvs.rs) and starts a
[`Boot` machine](../src/mvs/board.rs). The [libretro export](../libretro/)
uses the same core. Device code does not call either frontend.

## From ZIP to reset vector

Resolve the [cartridge](mvs.md#cartridge-coverage) by its complete socket
layout. Validate the firmware separately. Assemble program words, fixed
and sprite graphics, sound program and sample regions once at load. Keep
immutable media separate from mutable bank selection. Reset reinstates the
boot mapping before the 68000 reads its stack pointer and PC.

A failed cartridge load is an error. Only an explicit no-content launch
selects the generated test machine. Never replace a missing device with
a recording, preloaded state or reference core.

## One interval on the motherboard

At normal speed a frame lasts **264 lines × 768 main cycles**: 202,752
cycles at 12 MHz for the 68000 and 67,584 at 4 MHz for the Z80. Use
integer guest clocks, not the rounded frontend refresh rate.

1. `Boot::advance` latches cabinet input before testing watchdog expiry.
   A watchdog reset clears encoder accumulators but retains this sample.
2. Run the 68000 to the line-16 and line-40 boundaries for video line zero
   and visible drawing, then to the end of the interval. Stop at raster deadlines
   and, for line-rendered displays, each visible scanline. A register write
   can shorten a run. Preserve instruction overshoot across deadlines.
3. Finish the [display](../src/mvs/video.rs) and [sound](../src/mvs/sound.rs)
   for this interval. Account for watchdog kicks, advance the frame origin
   and signal vblank.
4. Advance the [calendar](../src/mvs/calendar.rs).
   The adapter decides whether to present the image. A skipped presentation
   does not mean the CPUs stood still.

### Speculative display and sound

Both lanes use `retroflux-worker` with one outstanding job each. Keep
`Mode::Thread` even on a single CPU, as before. If spawning falls back to
inline execution, skip speculation and finish on the live machine instead.
A completed job is still outstanding until the board reclaims it.

The [renderer](../src/mvs/video/render.rs) can start a pass at line 80.
At display end it compares the copied inputs with the live latches, graphics,
palette and VRAM. Adopt pixels and sprite latches only for an unchanged,
uninterrupted display. A cancelled pass can supply scratch space, not pixels.

### Parallel sound without changing guest clocks

[SoundLane](../src/mvs/board/output.rs) can submit work at frame start,
after blanking at line 16 or at line 40, depending on earlier bus accesses.
It copies the Z80, YM, bus and stream state but shares immutable ROMs and
FM tables. The worker finishes the interval assuming no more 68000 accesses
to the sound board. If that holds, reclaim and use the result at frame end.
Otherwise the **first** such access waits for the result and discards it.
Continue from the untouched board, including its instruction overshoot. This rule
covers slot and SM1 switches and even a long crossing from work RAM into
Z80 RAM. Do not synchronize to a strobe that doesn't itself advance sound.

No job invokes the frontend or runs across a snapshot boundary. If creation
or communication fails, finish serially. The threads persist between frames.
Drop closes each queue and joins its thread before library unload.
Generated tests compare audio, positions and serialized state to serial
execution, including intervening commands, mapping changes, and worker loss.

### A sound write crosses both clocks

The main bus receives the 68000 access timestamp. Run the Z80 to the
converted target with the old command visible, then publish the new byte
and signal NMI when enabled. The Z80 bus owns its bank windows, command
read and reply. A timer crossing an I/O instruction is delivered after
that instruction completes. Reordering those events changed the first
[observed PCM differences](mvs.md#mvs-reset-probe).

Keep CPU-specific bus views and explicit interrupt lines. Don't recursively
enter the main CPU from a sound callback. Use `retroflux-cpu` for matching
decode and fixed-width arithmetic in the [68000](../src/m68k/alu.rs) and
[Z80](../src/z80/toolkit.rs). The processors own flags, exception entry,
bus effects and elapsed time. See [CPU reuse evidence](cpu-traces.md).

## What the host observes

- **Video:** the board produces 224 rows of XRGB8888 at the cartridge's
  width. Preserve the first skipped cartridge presentation, subsequent
  delivery and aspect ratio. Queries must not advance or redraw the guest.
- **Audio:** the [YM2610](../src/mvs/ym.rs) owns synthesis and timers.
  Use `retroflux-dsp` for matching PCM arithmetic, not chip timing.
  Preserve [interpolation order](reference.md#four-point-audio). At the
  requested 48 kHz, the wrapper delivers 811 stereo pairs per interval
  and reports 59.18 Hz and 47,994.98 samples/s.
- **Memory:** the system RAM channel is the 64 KiB 68000 work RAM in
  FBNeo's little-endian word backing. Check asymmetric byte writes. The
  separate 64 KiB backup RAM is persistent, not part of this comparison.

## Reset, saves and snapshots

A watchdog restart preserves work RAM. A host reset clears it and runs a
hidden interval with the last frame's contacts and motion. Both forget the
order of opposing directions. Neither is a cold power-on. Normal startup samples host
UTC; the [verification profile](reference.md#verification-controls) fixes
the initial calendar, then advances it from guest cycles.

Keep persistent bytes in host storage. Restore them before loading volatile
state into a fresh session. Preserve CPU carry, pending lines, device
phases, banking, input history and presentation state. Validate the entire
snapshot before installing it. Check both directions between native and
export against uninterrupted execution, not against opaque FBNeo states.
See the [lifecycle procedure](../suites/gameplay/README.md#mvs-lifecycle-probe).
