# Neo Geo MVS roadmap

**Current milestone:** [MVS hardware audit and five-route results](docs/mvs-milestone.md).
Keep all fourteen [frozen routes](docs/lab-diagnostics.md) as regression
checks. New recordings await approval. The checklist below
applies when extending coverage; it does not replace the broader
[port and verification criteria](PLAN.md).

## 1. Processor and interrupt coverage

Start with the [CPU traces](docs/cpu-traces.md) and the bus in
[`src/mvs/board.rs`](src/mvs/board.rs). Map implemented instruction families,
addressing modes, flags, exception entry and cycle counts to the pinned
backends. Mark untested paths separately from missing behavior.

Boundary test: issue a sound command across a timer deadline. Compare the
68000 write, Z80 NMI, timer IRQ, reply visibility and both CPUs' cycle carry
through the next frame. Exercise a pending command across snapshot restore.
Extend the generated traces for discrepancies and keep the production bus
in the loop.

## 2. Motherboard and cartridge mapping

Trace BIOS handoff, vectors, mirrors, bank selection, write protection,
watchdog, calendar and input wiring. Reconcile the [remaining drivers](docs/mvs.md#cartridge-coverage)
by actual initialization, socket placement and device differences. For
each new layout, test missing and ambiguous members, first fetch, bank
transitions and reset before claiming boot. Track unverified sets by name.
What remains is mostly hacks, homebrew and bootlegs. The official gaps we know
of are `pulstara` and the `kf2k3pcb` board, whose ROMs we don't have,
and the four-player mode of `kizuna4p`, which hasn't been matched yet.

## 3. Display

Compare sprite chaining, shrink tables, animation, fixed-layer banking,
palette changes and raster interrupt reloads. Test writes on both sides of
a visible boundary and compare the affected rows. Keep Metal Slug's 304-pixel
and Puzzle Bobble's 320-pixel outputs as separate geometry checks.

## 4. YM2610 and sound CPU

Check FM, PSG, ADPCM-A and Delta-T paths, sample addressing, end flags,
timer delivery and mixing against the pinned sound implementation. Include
nonstandard sample layouts. Verify exact stereo continuation across a
checkpoint with active voices, preserving interpolation history and phase.

## 5. Cabinet, persistence and compatibility

Extend the [slot and firmware profiles](docs/mvs-slots.md) only when the
hardware and controls are identified. Cover memory cards, backup RAM retention, clock initialization
and cabinet variants. Distinguish a fresh launch with saved bytes from a
volatile state restore. Repeat lifecycle checks on every new path.

## 6. Acceptance

Keep the [fourteen diagnostics](docs/lab-diagnostics.md) frozen. Twelve form
the [acceptance suite](suites/gameplay/acceptance/review.md). Replace its weak
routes with stronger recordings. The Metal Slug pilot doesn't get past the bridge crate. Identify missing gameplay by hardware behavior;
request approval before [recording](suites/gameplay/README.md). Promote only
reviewed cases. Run full acceptance separately from diagnostics.

## After MVS

Start these once every official MVS set meets the
[completion criteria](PLAN.md#what-counts-as-complete). That includes the
prototypes, alternate sets and dedicated boards [described above](#2-motherboard-and-cartridge-mapping),
but not hacks, homebrew or bootlegs, which can continue alongside.
Until then, don't add abstractions for them to the MVS code. Each needs its
own acceptance suite and never counts toward MVS coverage.

### 7. AES

Add the home console's BIOS, memory mapping and inputs using the existing
cartridges. Use it to find where shared chips end and a machine begins.

### 8. Neo Geo CD

Build a second machine in this repository and the same core, selected by
disc content. Share the 68000, Z80, YM2610 and video devices. Keep its bus,
media and snapshot format separate from MVS. The pinned FBNeo covers it in
`neo_run.cpp` (`NEO_SYS_CD`) and the `neocdz` driver.

1. **BIOS boot:** memory map, CD refresh rate, inputs and built-in memory card.
2. **Data loading:** CHD and CUE images, LC8951 controller, drive commands,
   sector interrupts and DMA. Review `retroflux-dc` for reusable disc code.
3. **CD audio:** track playback, position reporting and mixing with the YM2610.

Program, graphics and samples are RAM here, not immutable ROM. Test that
uploads invalidate cached sprites and tiles, that writes to Z80 or sample
RAM discard speculative sound work, and that snapshots taken mid-load
continue exactly. MVS performance must not regress.
