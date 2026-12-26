# Checking retroflux-neo

The SDK adapter in `src/adapter.rs` owns host callbacks; `libretro/` exports
it. No content runs generated programs on the MVS machine. The moving bar
in `src/machine.rs` and `src/fixture.rs` is a separate benchmark. Compare
it only against bases with the `Fixture` API, not the former synthetic
`Core` export. It measures no MVS emulation.

## Public checks

Start with `mise run check`. The two lint reviews, `mise run lint:strict`
and `mise run lint:complexity`, are advisory. Inspect panic paths and large
functions in context. Explain surprising timing constants with a regression
test. For a fast path, compare against simple execution both inside its safe
window and at the first event that must stop it.

The check tests three builds. Default features are what ships. `profile`
adds counters that prove a fast path engaged. All features include
`diagnostics`, which turns off the 68000 fast paths. It also runs the
Python tool tests (`mise run test:tools`).

- `mise run coverage` reports native library and integration tests with
  default features. CI installs `cargo-llvm-cov` 0.9.1 and
  `mise exec -- rustup component add llvm-tools-preview`. Inline tests
  contribute to the total. Look for missed branches in image validation,
  restore and device scheduling, not a target percentage.
- `mise run audit` needs `cargo-deny` (tested with 0.22.3) and current
  RustSec data. It checks advisories, licenses, duplicate versions and
  sources, including development dependencies. Inspect warnings and review
  [the policy](../deny.toml) on lockfile changes. The license check excludes
  unpublished packages, including this workspace and the pinned SDK. Review
  those manually and resolve distribution rights separately.

## Generated programs against FBNeo

Recorded play reaches only part of the board. `mise run probe` covers the
rest without ROMs. It generates seeded 68000 and Z80 programs, gives the
chips the sizes and CRCs both loaders expect, and runs the pinned FBNeo
core and this one with the same contacts. Every picture, PCM block and
system RAM image must match.

```sh
mise run probe                             # ten seeds of every program
mise run probe -- --seeds 50-90 sound bus  # more seeds of some
mise run probe -- --freeze                 # rewrite the test fixtures
```

It needs the private reference in `retroflux.local.toml` and stops unless
its SHA-256 matches `retroflux.toml`. The shipped core refuses a generated
system ROM, so the tool builds a copy under `target/fbneo-probe` without
the firmware size and hash. Nothing else differs, and that copy must never
be distributed. A case whose program doesn't finish, or produces almost
nothing, counts as blocked, because two stuck machines also match.

[`src/adapter/parity/`](../src/adapter/parity) holds one small case per
program with FBNeo's checksums. The ordinary tests replay each of them, then
again across a snapshot into a new session. Freeze them only when a program
changes, and never to make a differing test pass.

What it covers, and what it can't:

| Program | Covers |
| --- | --- |
| `sound` | FM, PSG, ADPCM-A, Delta-T, timers, flags and replies |
| `video`, `widths` | sprites, chains, shrink, animation, text, raster IRQs, 304 and 320 pixels |
| `bus`, `edges`, `card` | the memory map, its mirrors, odd addresses at region ends, the memory card |
| `arithmetic`, `system` | 68000 instructions, flags, exceptions, STOP and timing |
| `z80`, `interrupts` | Z80 instructions, flags, interrupt modes, NMI, block I/O and banks |
| `calendar` | uPD4990A commands and rollovers, except [undefined dates](mvs-calendar.md) |
| `reset`, `watchdog` | both resets during activity |
| `firmware` | ten other one-slot BIOS positions, one per seed |
| `panel-*` | every control panel; all but `panel-standard` by system RAM only |

FBNeo wires each panel to particular cartridges, so those cases run another
cartridge on its side. Its frontend can't press [some contacts](mvs-cabinet.md#controls),
such as the mahjong keys, Service and Test, so nothing presses them here. Its libretro build can't load a multi-slot cabinet, and no
catalog set reaches alternate text ROM banking. Those three are checked
against the source only. The programs are synthetic, so a match here isn't
evidence that a game boots or plays correctly.

## Check the export

After `mise run build:export`, exercise the trusted library and generate
metadata with the pinned Lab (Linux: use `.so`):

```sh
core=target/release/libretroflux_neo_libretro.dylib
mise run lab -- conformance --core "$core"
mise run lab -- core-info --core "$core" --metadata libretro/core-info.toml --output-dir target
```

These run native code in-process. They don't establish gameplay parity or
RetroArch compatibility. For actual MVS timing, use the
[authorized replay setup](lab-diagnostics.md#private-replay) and
`mise run bench:suite -- --suite mvs-pilot-04 --trials 3`.

## Comparing throughput

From the root of a trusted Git checkout with a committed lockfile:

```sh
mise run bench:native
mise run bench:compare -- HEAD --pairs 4 --json
```

This executes both revisions. Use Python 3, Git and tar on an idle machine.
The [driver](../tools/bench_compare.py) builds the same current
[probe](../examples/bench.rs) against the selected commit and worktree
in separate release directories. It alternates order and reports the median
paired change (negative is faster). Each process warms up for 30 steps and
times 600 more with counting sinks. A fresh, untimed pass digests AV
configuration, frames, audio, final machine state and persistent memory.
Case order, step counts and digests must agree across trials. Check p95,
p99 and the slowest 60-step window as well as throughput. Profile a slow
window before optimizing; compare the optimized path with a simple stepper
at boundary cases. A matching digest is not a hardware correctness test.

## Profiling without release overhead

For real MVS routes use the [native capture and comparison tasks](mvs-profiling.md).
They require the same private inputs as diagnostic replay.

The [synthetic profile example](../examples/profile.rs) uses separate
release builds to time steps and count work. Generate a capture with no ROM:

```sh
mise run lock
umask 077
mkdir -p target
cargo run --release --locked --example profile > target/timing.json
cargo run --release --locked --example profile --features profile -- target/timing.json > target/capture.json
```

Render the capture with the pinned Lab:

```sh
mise run lab -- profile report --input target/capture.json --output target/report.json --html target/profile.html
```

Open the HTML locally. This single synthetic trial demonstrates the format,
not a performance claim. For a real core, keep a small set of counters at
actual CPU, video, audio and scheduling events. Count zeroes and drain once
per host step; keep the hooks and storage behind `#[cfg(feature = "profile")]`.
Normal exports must not enable `profile`. Use frozen routes for performance
comparisons, keep captures private, and treat work counts as leads, not time.

## Extending the fixture

- The [adapter](../src/lib.rs) decodes and validates the one-byte column
  before committing it. Pin exact bytes, reject invalid values, and replay
  after a checkpoint as in [the headless tests](../tests/headless.rs).
  Keep host-owned battery data out of snapshots.
- The all-features test build enables `diagnostics`. The display watch records
  one real store per step. For a CPU, observe at the bus, resolve physical
  aliases at access time, and leave unknown instruction PCs absent. Keep
  `retroflux-trace` optional; never ship a diagnostic build as the export.
- The no-content probe rejects cartridge inputs. When the core can load a
  cartridge, add `--workload` to the probe with the [bounded reader](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/docs/native-workloads.md).
  Supply a bounded ZIP resolver matching Lab. Use `bench:suite` on frozen,
  verified routes for gameplay timing. Never commit workload JSON.
