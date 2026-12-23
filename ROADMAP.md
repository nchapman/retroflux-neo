# Neo Geo MVS roadmap

**Next: audit the 68000 and Z80 against the pinned MVS execution paths.**
The machine already runs five [frozen routes](docs/lab-diagnostics.md).
Use them to catch regressions, not to decide which instructions or device
modes matter. Apply the [port and verification criteria](PLAN.md) throughout.

## 1. Processor and interrupt coverage

Start with the [CPU traces](docs/cpu-traces.md) and the bus in
[`src/mvs/board.rs`](src/mvs/board.rs). Map implemented instruction families,
addressing modes, flags, exception entry and cycle counts to the pinned
backends. Mark untested paths separately from missing behavior.

First test: issue a sound command across a timer deadline. Compare the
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

Extend the one-slot verification profile only when the hardware and controls
are identified. Cover memory cards, backup RAM retention, clock initialization
and cabinet variants. Distinguish a fresh launch with saved bytes from a
volatile state restore. Repeat lifecycle checks on every new path.

## 6. Acceptance

Keep the [five diagnostics](docs/lab-diagnostics.md) frozen. The Metal Slug
pilot still needs independent review and does not demonstrate advancing
past the bridge crate. Identify missing gameplay by hardware behavior;
request approval before [recording](suites/gameplay/README.md). Promote only
reviewed cases. Run full acceptance separately from diagnostics.
