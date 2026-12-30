# Retroflux NG — Neo Geo MVS

Port the pinned FBNeo MVS implementation to idiomatic Rust. AES and Neo Geo
CD come [after the official MVS sets](ROADMAP.md#after-mvs); don't start them early. Read the
[plan](PLAN.md), [roadmap](ROADMAP.md), [machine boundaries](docs/architecture.md)
and [source and license notes](docs/reference.md).

## Commands

- `mise run check` runs ROM-free checks. See [quality](docs/quality.md)
  for benchmarks and profiling.
- `mise run lab -- suite list` lists frozen routes. Build with
  `mise run build:export`, review `retroflux.local.toml`, then use the
  [fourteen MVS diagnostics](docs/lab-diagnostics.md). For one case:
  `mise run lab -- --local retroflux.local.toml suite run --suite mvs-pilot-04 --case mslug-mission1`.
- `mise run probe` compares generated programs with the private pinned core.
  See [generated programs](docs/quality.md#generated-programs-against-fbneo).
- For configured acceptance, run `mise run doctor` and `mise run verify`.
  Include `mvs-v1` and [shared-ng](suites/gameplay/README.md#shared-gameplay-acceptance).
  An empty selection is blocked, not a pass.

## Conventions

- This is source-guided emulator work, not clean-room frontend research.
  Read the pinned driver, device callers, timing, reset and scan paths.
  Record revision, attribution and file-specific terms. Don't copy code.
- Share one production machine across tests, probes, native SDK and libretro.
  Use `retroflux-cpu` and `retroflux-dsp` where their semantics match.
  No reference fallback, game-specific shortcuts or injected oracle state.
- Test through the bus. Reduce the first difference to a failing regression,
  fix the underlying behavior and replay from power-on. Verify reset,
  bidirectional restore, invalid states, retained saves and performance.
- Report revision, lock digests, matched/differing/blocked counts and first
  mismatch with replay command. Recognition, boot and gameplay are distinct.

## Boundaries

- Reuse frozen inputs. Never change pins or weaken comparisons. Missing
  assets block that comparison, not independent device work.
- Follow the [recording gates](suites/gameplay/README.md). Require trusted
  pins, isolated authorized media and explicit player and endpoint approval.
  Use `--player model` only (`--endpoint` for project trials; standalone plans
  may use `--env-file .env`). If unavailable, stop. No substitute scripts.
  Put startup hints in the goal. Watch one pilot, label an event and frame,
  freeze and confirm offline self-replay before batching.
- Keep ROMs, firmware, saves, recordings, binaries, private paths, endpoints
  and credentials out of Git.
