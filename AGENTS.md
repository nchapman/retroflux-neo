# Porting FBNeo arcade hardware

**Port broadly, verify deeply.** Read the [plan](PLAN.md), [roadmap](ROADMAP.md)
and [pinned source and license notes](docs/reference.md). Deliver integrated
board families and the devices they use. A first frame, passing probe or
new catalog entry is a checkpoint. Continue through the agreed milestone.

## Commands

- `mise run check` runs ROM-free checks. See [quality](docs/quality.md) for
  release benchmarks and profiling.
- `mise run lab -- suite list` lists registered suites. For [offline replay](docs/lab-diagnostics.md),
  review trusted paths in `retroflux.local.toml`, run `mise run build:export`,
  then `mise run lab -- --local retroflux.local.toml doctor --group diagnostics`.
  Focus with `mise run lab -- --local retroflux.local.toml suite run --suite NAME --case ID`.
- For configured acceptance suites, run `mise run doctor` and `mise run verify`.
  An empty selection is blocked, not a pass.

## Conventions

- This is a source-guided emulator port, not clean-room frontend research.
  Read the pinned FBNeo implementation and callers, including init, timing,
  reset and scan. Record revision, attribution, licenses and file-specific
  notices. Port behavior into idiomatic Rust; don't copy reference code.
- Define scope from the hardware, not one game's trace. Identify the driver
  and variants before choosing firmware, clocks, controls and channels.
  Don't assume MVS wiring or require a recording before implementing a device.
- Write failing tests for related behaviors. Connect them through the real
  board bus and scheduler early. Use `retroflux-cpu` where appropriate. Share
  production paths across tests, probes, native SDK and libretro. No FBNeo
  fallback, game-specific shortcuts or reference state in candidate execution.
- For [parallel work](docs/architecture.md#parallel-subsystem-ports), agree on
  interfaces and file ownership first. One lead owns integration and replay.
- Compare ordered observations against repeatable reference runs. Reduce the
  first difference to a regression test, fix the underlying behavior and rerun.
  Check reset, cross-restore, invalid states, saves and performance separately.

## Boundaries

- Missing assets or unstable references block the affected comparison, not
  independent implementation. Reuse frozen inputs from power-on. Don't change
  pins or relax comparisons. Report what is ported, integrated and verified;
  include revision, lock digest, matched/differing/blocked counts and the first
  mismatch with its replay command. Only full acceptance replay counts.
- Don't start a recording campaign by default. Follow the [pilot guide](suites/gameplay/README.md):
  trusted pins, isolated authorized content and explicit model and endpoint
  approval. Use `--player model` only (`--endpoint` for project trials;
  standalone plans may use `--env-file .env`). If unavailable, stop generation.
  No scripts or substitute player. Put startup hints in the goal. Inspect and
  watch one pilot, label an event and frame, freeze and confirm offline
  self-replay before batching.
- Keep ROMs, saves, recordings, binaries, private paths, endpoints and
  credentials out of Git.
