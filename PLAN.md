# Neo Geo MVS port plan

Build one Rust implementation of the Neo Geo Multi Video System for the
Retroflux SDK and libretro. Match [FBNeo at the pinned revision](docs/reference.md)
from cold power-on, including observable quirks. FBNeo is the reference;
it is never a runtime dependency or fallback.

## Scope

- **Motherboard:** 68000, Z80, BIOS and cartridge mapping, interrupts,
  watchdog, calendar, inputs, backup RAM and memory card behavior.
- **Display and sound:** sprite and fixed layers, zoom, animation, palettes,
  raster effects, YM2610 synthesis, chip timers and stereo delivery.
- **Cartridges:** account for every [MVS registration](docs/mvs.md#cartridge-coverage),
  including clones. Trace nonstandard slots, controls, firmware and cartridge
  hardware rather than assuming the first one-slot configuration fits all sets.
- **Host contract:** loading, controls, frame presentation, memory views,
  persistent storage, reset and deterministic state continuation on both hosts.

AES and Neo Geo CD are [later milestones](ROADMAP.md#after-mvs), started once
the official MVS sets are complete. Hacks, homebrew and bootlegs don't delay
that start, but still count toward MVS completion; AES and CD don't. Pocket
and unrelated arcade boards are not deliverables.
Retain source notices and frozen MVS pins.

## How to port a behavior

1. Start at the pinned driver. Read its initialization, frame, draw, reset
   and scan paths and the device callers. Record the revision, attribution
   and file-specific terms. Write idiomatic Rust, not copied reference code.
2. Identify the owner, clock, access width and observable result. Add a
   failing test, then connect the behavior through the [real machine](docs/architecture.md).
   Use generated programs for hard-to-reach cases, not a second emulator.
3. Compare ordered observations with a repeatable reference. Reduce the
   first difference to a tick, bus access, pixel or sample. Fix the device,
   not the game. Never import reference state, special-case a replay or
   relax a comparison.
4. Test the next interval after reset and restore. Run the [checks](docs/quality.md)
   and [fourteen MVS regressions](docs/lab-diagnostics.md). Measure performance
   on real workloads when changing a hot path.

## What counts as complete

Report catalog recognition, successful power-on, gameplay and lifecycle
evidence separately. A clone needs its own evidence. A reference self-match
only establishes repeatability. Missing media blocks that comparison, not
independent implementation.

Completion requires a disposition and verified power-on for every in-scope
driver, working dependencies, and native/export agreement through reset,
cross-restore and retained saves. Every reviewed MVS route and configured
MVS acceptance case must match every required channel through its last step.
Report skipped or unavailable coverage as blocked. The [acceptance suites](suites/gameplay/README.md#shared-gameplay-acceptance)
cover 52 routes. Promotion requires [independent review](suites/gameplay/README.md#promotion-and-replay);
passing these suites alone cannot close the project.
