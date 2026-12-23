# FBNeo arcade port plan

Port **every arcade driver** in [pinned FBNeo](docs/reference.md) to Rust.
The [inventory](docs/arcade-inventory.md) covers 9,237 game drivers plus
32 BIOS entries. Keep clones, variants and dependencies visible even when
media or reference evidence is missing. The local collection, reviewed games
and first board pairs are samples, not the scope.

## Port broadly, verify deeply

**Deliver a working board family through both hosts.** A subsystem is a
useful unit of parallel work when it has a real caller and an observable
result. For example, a raster interrupt is more than a timer register:
program it through the CPU bus, run to the deadline, deliver the IRQ,
observe the latched display state and verify the next interval after restore.

Work at two levels:

- **Devices.** Port a processor, sound chip, video controller or peripheral
  from its upstream implementation, including modes the first game never
  exercises. Use `retroflux-cpu` for shared mechanics where they match.
  Share proven behavior, not just similar register names.
- **Boards.** A board owns the memory map, media placement, clocks, event
  order, controls and reset policy. Connect devices to one production Rust
  machine behind the native SDK and libretro. Keep differences between board
  revisions explicit. Don't build a universal scheduler or wait for a complete
  device library before connecting the first machine.

## Within each milestone

1. **Trace the source.** Start at the pinned `BurnDriver` registrations.
   Follow initialization, frame, draw, sound, reset and scan through their
   callers. Identify required media, variants, state owners and side effects.
   Record attribution and file-specific terms. Port behavior, not source text.
2. **Connect the machine early.** Agree on bus widths, byte order, interrupt
   delivery, cycle carry and errors. Write failing tests for related behaviors
   and implement them together. Bring up power-on while other devices are
   being ported. Keep one integration owner across [parallel work](docs/architecture.md#parallel-subsystem-ports).
3. **Compare ordered behavior.** Run original programs or timed workloads on
   the production path and the pinned reference. Establish that the reference
   repeats. Find the first differing tick, PC, address or sample, not just the
   final digest. Turn it into a regression test and rerun the affected paths.
   Never substitute reference output or state for candidate execution.
4. **Exercise the family.** Use distinct parents to challenge assumptions,
   then cover variants in media layout, clocks, controls and devices. Verify
   power-on per driver. A passing sibling or a shared callback is not evidence
   for an untested set. Track unsupported paths in the inventory.
5. **Verify both hosts.** Compare native and export output from fresh storage,
   after reset, and after bidirectional snapshot restore against uninterrupted
   execution. Check rejected states leave the machine unchanged and applicable
   saves survive a fresh session. Run [checks and release benchmarks](docs/quality.md).

## What counts as evidence

Report **ported** behavior and exclusions, **integrated** callers and build
modes, and **verified** workloads and results separately. A recognized ZIP
is not a boot. A generated program is not a game. A reference self-match
establishes repeatability, not Rust parity.

Reuse [frozen diagnostics](docs/lab-diagnostics.md) as whole-machine regressions.
A missing recording blocks that comparison only. Continue subsystem work;
new [gameplay recording](suites/gameplay/README.md) requires approval.
Full completion requires every in-scope driver and dependency accounted for,
working power-on for every driver, lifecycle evidence and exact replay of all
reviewed recordings and configured acceptance cases from power-on through the
last frame. Compare video, PCM, AV metadata, system RAM and any extra required
channels. No skipped, differing or blocked cases; an empty acceptance selection
is not a pass.

## Where to continue

Use the [roadmap](ROADMAP.md) for the next delivery and the [architecture](docs/architecture.md)
for machine boundaries. Existing measurements and reproduction instructions:

- [MVS boot and pilot](docs/mvs.md), [CPS-1 board and lifecycle](docs/cps1.md),
  [68000 and Z80 comparisons](docs/cpu-traces.md), [Namco traces](docs/reference.md#standard-namco-maze-hardware)
- [Capcom reference boots and device media](docs/capcom-baselines.md),
  [CPS-2 raster, EEPROM and QSound](docs/cps2.md), [CPS-3 SH-2, DMA, sound and display](docs/cps3.md)
