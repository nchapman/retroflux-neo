# Retroflux Neo — porting Arcade (FBNeo)

Target FBNeo arcade boards, not just Neo Geo MVS. Read [scope](PLAN.md),
[architecture](docs/architecture.md), [roadmap](ROADMAP.md) and the
[pinned source and license notes](docs/reference.md) before porting.

## Commands

- `mise run check` formats (check only), lints, documents, builds and tests without ROMs.
- `mise run lab -- suite list` lists registered suites, not private diagnostics.
- `mise run build:export` builds the candidate. Check the configured path in
  `retroflux.local.toml` before comparing. For trusted, configured acceptance
  inputs run `mise run doctor`, then `mise run verify`.

## Port whole subsystems

- Emulator ports are **source-guided, not clean-room**. Read the pinned FBNeo
  implementation, including its quirks. Port behavior into idiomatic Rust;
  don't copy code. Record revision, license, attribution and per-file notices.
- Scope work by the upstream subsystem, not the next failing test or game.
  Port a CPU instruction set, sound chip, video controller or board path as
  a unit. Don't stop at the opcodes or registers exercised by one probe.
- [Split independent work across agents](docs/architecture.md#parallel-subsystem-ports).
  Agree on interfaces and file ownership first. One lead owns integration.
  Use existing CPU toolkit patterns; keep board timing and wiring explicit.
- Connect a real execution path early. Share each machine between native SDK
  and libretro. Identify the driver before choosing firmware, controls and
  channels. Don't apply MVS defaults to other boards or special-case a game.

## Verify at the right boundary

- A generated program or differential probe can be the primary subsystem
  check. Test edge cases as you go; don't block integration on exhaustive
  probes or wait for recordings. Distinguish ported, integrated and verified.
- Reuse frozen inputs offline from power-on with fresh storage. For a registered
  case: `mise run lab -- --local retroflux.local.toml suite run --suite NAME --case ID`.
  For private trials follow the [replay runbook](suites/gameplay/README.md).
- Debug the first difference: reproduce it in a failing test, fix the machine
  and replay. Never weaken comparisons or change pins to pass.
- Only full replay of **every** frozen acceptance case through its final frame
  on all agreed channels counts as acceptance. Check native/export parity,
  reset, snapshots, saves and performance separately. A fixture, preset,
  reference self-match or diagnostic is not acceptance.
- Report revision, scope, evidence and gaps. For replay give lock digest,
  matched/differing/blocked counts, first mismatch and reproduction command.
  Missing coverage is blocked, not a pass.

## Boundaries

- Before generating, read the [pilot prerequisites](suites/gameplay/README.md).
  Require trusted binary and firmware pins, isolated authorized content and
  explicit approval for the model and endpoint. Use `--player model` only;
  project trials need `--endpoint`, standalone plans may use `--env-file .env`.
  If unavailable, stop generation. No scripts or offline player substitutes.
- Put startup hints in the goal. Inspect and watch one pilot before batching;
  label observed gameplay and frame, freeze and verify offline self-replay.
- Keep ROMs, saves, recordings, binaries, private paths, endpoints and
  credentials out of Git.
