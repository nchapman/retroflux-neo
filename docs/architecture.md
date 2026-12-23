# Proposed architecture for the FBNeo arcade port

**One core, one machine per loaded board, two games per family to start.**
Keep the native SDK and libretro entry points in this repository. Share the
loader and actual devices, not a universal machine loop. Start with MVS and
use CPS-1 as the first independent test of the design. The [board diagnostics](../PLAN.md#mvs-reset-probe) now execute the
MVS and CPS-1 main and sound processors. Both boards run through the SDK
and export; both original pairs match frozen play. See the [CPS-1 lifecycle results](../PLAN.md#cps-1-adapter-and-reset-probe). The [roadmap](../ROADMAP.md) tracks reference coverage,
not Rust support.

## Parallel subsystem ports

Choose a unit that can be exercised end to end: the instruction set of a
CPU, the complete signal path of a chip, a board scheduler and its bus,
or a family of cartridge layouts. Use pinned init, run, reset and state
paths to list required behavior and explicit exclusions. A recording tells
us what was exercised, not what to implement.

1. The lead defines the boundary first: register and memory ownership, bus
   widths and byte order, cycle accounting, interrupts, reset and errors.
   Agree on a runnable integration target and what it will observe.
2. Assign independent agents non-overlapping modules and their tests. Give
   each the source pin, relevant notices, interface and verification target.
   Reserve shared dispatch, host wiring and final integration for one owner.
   Reuse checked `retroflux-cpu` decoders and arithmetic where they fit;
   don't invent a shared scheduler just to parallelize two boards.
3. Run through the real board path as soon as interfaces connect. Use small
   tests for boundaries and compare the whole subsystem against the pinned
   implementation. A generated CPU program or chip register sequence can
   exercise more than a game. Use the first difference to focus investigation,
   not to set a ceiling on implementation.
4. Hand off what is **ported** (behavior and exclusions), **integrated**
   (actual caller and build mode) and **verified** (stimulus, reference,
   observations, first difference or digest). Report game boot, controlled
   play and formal acceptance separately. Reference-fed renderer memory
   verifies drawing, not whether the CPU produced that memory.

For example, the [SH-2 port](../PLAN.md#cps-3-sh-2-board-comparison) splits
ALU and transfers from control and exception dispatch. The instruction sweep
checks handlers; the board programs check their interaction with IRQ and DMA
deadlines. Neither requires a recording or demonstrates a game boot.

## Where to draw the boundaries

```text
native session  ─┐
                 ├─ Core (SDK adapter, negotiated AV, reusable output buffers)
libretro export ─┘     │
                       ├─ load: catalog → verified members → board constructor
                       └─ run: one active Machine
                                ├─ Mvs    → 68000, Z80, YM2610, video, RTC
                                ├─ Cps    → 68000, Z80, CPS video, sound variant
                                ├─ Cps3   → SH-2, DMA, CPS-3 video and sound
                                └─ …      → other board-specific combinations
```

Use modules in the existing Rust crate first. Keep the no-content fixture as
its own variant. Like `retroflux-genesis` at `4713de3` (`src/lib.rs`,
`Hardware`), use an enum of boxed machines. Match at load, frame, reset,
observation and state boundaries, not on every instruction or pixel.
No global current driver, shared mutable device registry or runtime plugin ABI.

| Proposed home | Owns | Does not own |
| --- | --- | --- |
| `src/lib.rs` | SDK options, input polling, storage borrows, AV negotiation, presentation | Guest time or board registers |
| `src/catalog/` | Reviewed set descriptors, cabinet wiring, ROM requirements and typed board configurations | Mutable game state or per-title frame code |
| `src/media/` | Bounded archive reads, member validation and region assembly | Machine behavior or directory searches |
| `src/boards/mvs/`, `src/boards/cps/`, … | Address maps, arbitration, clocks, latches, IRQ ordering, rendering and mixing | Host APIs or other boards' defaults |
| `src/devices/` | Reusable CPU and chip models with explicit state | Board selection, host audio or SDK callbacks |

Build only the modules needed by the next running board. Keep a feature local
until another board needs the same behavior. **A new title normally adds data;
a new machine adds a scheduling and wiring implementation.** If a title needs
special hardware, name and test the circuit or board revision, not the title.

## Why these machines are different

Source references below are relative to [FBNeo `88e7f4a5`, `src/`](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src).
The [verification patch](reference.md#private-verification-build) changes the
initial calendar, not the frame algorithm. `burn/burnint.h` (`BurnDriver`)
combines set metadata, inputs, display geometry and function pointers;
`burn/burn.cpp` selects the active driver's entry points. Preserve the
separation between registration and execution, not the global callbacks.

| Driver under `burn/drv/` | Evidence and consequence |
| --- | --- |
| `neogeo/neo_run.cpp` — `NeoFrame`, `SendSoundCommand`, `NeoScan` | Raster IRQs can move the next execution boundary. Sound command writes synchronize the Z80 before updating the latch. Preserve both CPUs' excess cycles, partial video and calendar timing. Metal Slug and Puzzle Bobble even have different visible widths (304 and 320). |
| `capcom/cps_config.cpp`, `cps_run.cpp`, `cps_rw.cpp`, `cps_mem.cpp` | Model CPS-1/2 as a family with validated register maps, graphics banking and distinct frame paths. Plain CPS-1 starts at vblank and runs four slices; raster CPS-1 and CPS-2 use `CpsRunRasterFrame`. Capture register and sprite latches at the correct boundary. Standard CPS-1 sound and QSound are separate configurations, including access-time synchronization. |
| `cps3/cps3run.cpp` — `cps3Frame`, `cps3Scan` | SH-2, DMA completion, IRQ10/12, EEPROM and its own sound and video paths. Not a third flag on the CPS-1/2 machine. |
| `sega/sys16_run.cpp` — `System16AFrame`, `System16BFrame` | Even related boards differ in interleave and auxiliary processors. Reuse chips, not an MVS-derived two-CPU schedule. |
| `pre90s/d_pacman.cpp` — `DrvFrame` | A single Z80, programmable interrupt vector and buffered Namco sound need neither a 68000 nor a sound CPU. Use this as a check against making either mandatory. |

A family is a working hypothesis about shared hardware. Check init, maps,
frame, sound and scan paths before grouping titles. Neither a common company
nor a shared driver file is sufficient. The [first pairs](../ROADMAP.md#first-pairs)
are probes for these decisions, not an exhaustive compatibility matrix.

## Load once; resolve by contents

Start with self-contained parent ZIPs plus separately supplied firmware.
`burner/libretro/libretro.cpp` uses the game name, `BurnDrvGetZipName`, ROM
metadata and CRC lookup across archives. SDK `Content::Bytes` supplies **no
filename**. Index the small supported catalog by distinctive member sizes and
CRCs, then validate the entire required layout. Reject unknown, ambiguous,
missing or conflicting members before constructing a machine. Bound member
counts and expanded sizes; check the actual bytes, not just the ZIP directory.
Use pinned digests for verification. Don't infer behavior from a filename.

The first pair demonstrates the split. In `neogeo/d_neogeo.cpp` both sets
use the same init, frame, render and scan functions, but only Metal Slug
sets `HARDWARE_SNK_SWAPP`. Test the program placement with distinct patterns
in each half of a generated image. Select the layout during assembly, not
with a game-name branch on every CPU fetch.

Give each descriptor a set ID, parent/dependency IDs, required vs optional
members, region placements (offset, lane, stride and byte order), input/DIP
profile and one typed board configuration. Validate ranges and overlap before
assembling immutable regions. Keep game catalogs separate from the private
list of available sets. Defer split clones until the host can supply every
dependency explicitly; never search adjacent directories or treat parent games
as firmware.

The [pinned SDK](https://github.com/nchapman/retroflux/tree/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/crates/retroflux-sdk/src)
declares firmware, options and input descriptors statically. Declare the
reviewed `neogeo.zip` optional at core level but require it for MVS; CPS-1
must boot without it. Supplied files still undergo SDK validation. Firmware
sizes are exact and the combined declaration limit is 64 MiB. Revisit the
host contract before growing an unbounded BIOS or per-game option list.
Start with stable cabinet controls and reviewed startup settings. Map coin,
start, service, directions and action buttons to port bits in the board;
keep DIP defaults, polarity, edge history and six-button wiring explicit.

## Timing and CPU reuse

Use the native units and integer rounding of each reference frame path.
Track scheduled deadlines separately from executed ticks. Carry excess work
across boundaries; don't move the next deadline when an instruction runs
long. Preserve driver-specific tie order. `retroflux-gba` at `56d684b`
(`src/timeline.rs`) illustrates deadline and lateness handling, not a priority
order to impose on other machines.

For example, MVS at normal speed budgets **202,752 main and 67,584 sound
cycles** per frame. On a main-CPU sound write:

1. A short-lived main bus borrows memory, video, IRQ lines and the sound
   subsystem, never the running main CPU. The CPU supplies the timestamp.
2. Advance sound to the converted target using the old latch, respecting
   timer expirations. The Z80 has its own bus and can update reply lines
   without recursively invoking the main CPU.
3. Publish the command and signal NMI if enabled. Honor subsequent replies
   at their actual read boundaries. Finish remaining timer and audio work at
   frame end, then retain excess cycles. Test a write straddling a deadline.

Compare `neogeoSynchroniseZ80` with `capcom/ps.cpp` (`PsndSyncZ80`) and
`capcom/qs.cpp` (`QsndSyncZ80`). Share conversion arithmetic where identical,
not the conditions that cause synchronization. Use concrete, CPU-specific
bus views and explicit line changes. Avoid a heap event per access or a
borrow of the entire machine from a CPU callback.

**Evaluate the Genesis CPUs before writing new ones.** The SDK's
`retroflux-cpu` supplies checked decoders, arithmetic and test helpers, not a
processor, bus or scheduler. `retroflux-genesis` already has both interpreters,
but they are private and target Genesis Plus GX. Compare `src/m68k.rs` and
`src/z80.rs` there with FBNeo `cpu/m68000_intf.cpp`, `cpu/z80_intf.cpp` and
the selected backends. Specific incompatibilities to test:

- Genesis uses seven master ticks per 68000 cycle, a refresh penalty and
  dispatch-time accesses. Check reset vectors, address faults, prefetch,
  interrupt acceptance, access timestamps and run-budget termination.
- Its Z80 multiplies cycles by 15 and assumes Sega drives `0xff` on interrupt
  acknowledge. Check vector selection, EI delay, HALT, NMI and port timestamps.

**Do not extract a CPU yet.** Before sharing any source, require a written
per-file rights review covering the original CPU, GX changes, notices,
source availability and intended distribution. In particular, the Z80
notice includes noncommercial terms and a retroactive terms-change clause.
Before wiring a CPU to a board, compare generated instruction/bus traces
against both policies, including interrupt acknowledge and budget overrun.
Common Musashi ancestry alone does not establish equivalent timing.
The [first generated traces](cpu-traces.md) rule out unchanged reuse:
reset cost, refresh, access timestamps and interrupt boundaries differ.

If both gates pass, extract shared processor code behind timing/bus policies in
small, independently pinned guest libraries. Keep Genesis's existing policy
and replay it unchanged. Otherwise implement the differing behavior inside
Neo with the same decoder toolkit. Don't depend on the whole Genesis core,
copy it into each board, or move license-specific CPUs into the SDK. New CPU
families such as SH-2 are separate projects, not decoder configuration.

## Output and state are part of the machine contract

- **Video:** preserve partial raster effects, palette changes, priorities and
  previous-frame sprite buffers. Reuse pixel conversion or tile unpacking only
  after proving identical layouts. The adapter negotiates geometry before
  presenting and distinguishes a duplicate from a new image. Observation and
  AV queries must not advance or redraw the guest.
- **Sound:** `burn/snd/burn_ym2610.cpp` has distinct normal and resampling
  paths. Match the selected interpolation, timer IRQs, routing, clipping and
  phase. Genesis YM2612 is not a YM2610. Standard CPS-1 needs YM2151 and
  MSM6295; QSound has a different mixer. Use `retroflux-dsp` for matching
  rounding, saturation or bounded PCM queues, not as a synthesizer. Never
  use host playback resampling to make a recording match.
- **Two rates:** `BurnSetRefreshRate` and libretro `AudioBufferInit` give MVS
  59.18 reported Hz and 811 stereo pairs per step at the requested 48 kHz,
  hence 47,994.98 reported samples/s. Don't derive CPU budgets from 59.18
  or alternate packet sizes to approximate 48 kHz. Keep this wrapper policy
  separate from chip time.
- **RAM:** match `burner/libretro/retro_memory.cpp` (`StateGetMainRamAcb`):
  MVS exposes `68K RAM` (64 KiB), CPS-1/2 `CpsRamFF`, CPS-3 `Main RAM`.
  Check raw byte order with asymmetric writes. This is neither all mutable
  memory nor the persistence image.
- **Storage:** choose save, RTC and state sizes once per loaded set. Borrow
  host save/RTC storage, initialize only on cold load, and preserve it across
  reset. Keep the verification epoch explicit and tick from guest cycles.
  Never duplicate persistent bytes in the volatile payload. Respect the SDK's
  16 MiB per persistent region and 64 MiB snapshot limits.
- **Restore:** bind the format to version, set, firmware and hardware choices.
  Encode volatile RAM, CPUs, deadlines, pending lines, banking, device phases,
  queued PCM and latched video. Rebuild derived pages and caches. See
  `retroflux-nes` at `5feac0c` (`src/board.rs`) and `retroflux-psx` at
  `8289690` (`src/spu/state.rs`). Validate before committing; prove failed
  loads leave output and state unchanged before enabling atomic recovery.
  Test native ↔ export continuation, not interchange with FBNeo state blobs.

## First implementation and decision gates

1. **Power on MVS early.** Resolve the two sets, validate BIOS selection and
   run a generated reset-vector fixture through both adapters. Trace the
   first real BIOS fetch, bank change, sound command and vblank. Don't wait
   for a complete audio implementation to start checking CPU and RAM.
2. **Close the first pair.** Compare Metal Slug through 5,120 steps and Puzzle
   Bobble through 4,608 on video, audio, AV and system RAM. Find the first
   divergence with an optional `ObservedEmulator` trace of board tick, CPU,
   PC, bus access, IRQ and latch. Also check reset, RTC rollover, rejected
   states, persistence and continuation. These are diagnostic routes, not
   evidence that every feature is covered.
3. **Challenge reuse with CPS-1.** Final Fight and Street Fighter II should
   exercise the same CPU implementations without MVS firmware, timing,
   video or cabinet assumptions. Promote only demonstrated common devices.
   Test CPS-2 against the CPS family split and keep CPS-3 independent.
4. **Extend by pairs.** Add a single-CPU board and a different sound path
   before generalizing scheduling or mixing. Keep generated tests public and
   authorized replay assets private. For CPU changes, apply the SDK
   [performance gate](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/docs/cpu-performance.md)
   and benchmark affected guests against their baselines. Never waive a
   digest or replay mismatch for speed.
