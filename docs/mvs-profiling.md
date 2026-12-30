# Profile frozen MVS workloads

See the [fourteen-route results](mvs-performance.md) for measured changes and regressions.

Use the [private replay setup](lab-diagnostics.md#private-replay), Python 3.11+
and fresh output directories under `target/`. Only run trusted revisions and
local binaries. No recording generation, network player or save is needed.

```sh
unset RETROFLUX_LAB
export CARGO_NET_OFFLINE=true
mise run build:export
mise run profile -- --trials 3 --output target/profiles/map
map=target/profiles/map/capture.json
mise run lab -- profile opportunities --input "$map"
mise run lab -- profile breakdown --input "$map" --counter dist.video.rows.opaque
mise run lab -- profile contrast --input "$map" --counter m68k.dispatch --frames 240 --tolerance-pct 3
mise run lab -- profile explain --input "$map" --case neobombe-pilot-02/neobombe-gameplay --first 4900 --frames 240 --counter m68k.dispatch
```

Both profile tasks use the [MVS adapter](../tools/mvs_profile.py) to select
frozen diagnostics (not the acceptance duplicates). For each selected suite it
runs `sh tools/lab.sh --local retroflux.local.toml suite workload --v2 --json`.
Only Lab reads the private configuration and locks. Export errors stop capture;
there is no v1 fallback. The adapter passes the combined v2 rows, including
private BIOS paths, on stdin to `sh tools/lab.sh profile capture`, with the
`mvs_profile` example and [counter groups](../tools/mvs_drilldowns.json).
Lab runs each timing or counting pass over the whole selection in one process;
`--timeout` now bounds that entire pass (default 600 seconds). The adapter
withholds results if the MVS sources change during capture.

Open `index.html` locally or read `report.md`. For a sampled comparison
choose disjoint windows of one recording. Recapture both; zooming in the
report doesn't narrow stack samples. macOS `sample` or Linux `perf` must
be able to attach. By default `--sample` retains the SDK thread inside
`profile_window`, including waits. Use `--sample-sound` instead for a separate
capture of active MVS sound worker jobs. This build moves the stack marker
to the worker only during measured frames. It excludes queue waits and
pre-roll, includes speculation even if later discarded and omits sound work
done serially on the SDK thread. Do not add the two profiles' self times:
the threads overlap. No worker samples is an error, not an empty workload.

```sh
for first in 131 11; do
  mise run profile -- --case neodrift-gameplay --first "$first" --frames 120 \
    --sample --repeat 18 --output "target/profiles/drift-$first"
done
mise run lab -- profile report --input target/profiles/drift-131/capture.json \
  --control target/profiles/drift-11/capture.json --counter video.sprite_rows \
  --output target/profiles/windows.json --html target/profiles/windows.html
```

## What the hooks measure

- Lab verifies the frozen plans, locks and files. The adapter matches the
  selection, firmware pins and reference settings to the public MVS profile.
  The worker uses test-host `read_checked` and `load_checked` to recheck the
  intact cartridge ZIP, recording identity, length, controller layout and
  pinned `neogeo.zip` bytes. It rejects single-pad overrides and applies only
  the verification clock. Limits: 4 MiB of JSON, 128 MiB per file and
  1,000,000 frames across the full recordings, not just the timed windows.
  Unexpected candidate shutdown fails replay; v2 does not report whether
  the reference shut down at the end of a recording.
- Time only release SDK steps with counting sinks. The window is one-based;
  cold boot and pre-roll are untimed. Each timing or counting trial also
  runs a separate full replay from cold, hashing the native-bench.v1 output
  transcript, state and persistent bytes. Different digests stop comparison.
- A separate `profile` build drains counters once per step, including idle
  buckets. `m68k.dispatch` counts executed opcodes including illegal ones;
  `m68k.traced` is its predecoded subset. That subset bypasses the ordinary
  family and EA decoders; its RAM transfers still count as bus accesses.
  `m68k.folded_cycles` counts cycles represented by proven fixed-point
  polls and batched RAM updates. Batched iterations are not individual
  dispatches. `z80.folded_cycles` counts skipped Z80 polling cycles. `z80.dispatch` counts executed
  steps, including HALT fetches but not folded iterations. The grouped
  68000 map now splits the old AddSub counter into Addition and Subtract.
  Decoder distributions count actual row selections: `m68k.family`, `m68k.control`, `m68k.ea`, `z80.base`, `z80.ed`
  and `z80.cb`. Nested and prefixed maps have different denominators.
  `bus.access` counts main bus method calls, including fallback subcalls,
  not physical transfers. Scheduler slices and interrupts are separate.
- Video counts nonempty slices, nonblank fixed rows and nonzero packed
  sprite rows submitted to the plotter, classified before clipping.
  Audio counts source samples (FM/ADPCM mix and PSG separately), active
  ADPCM voice samples, YM port writes and timer overflows. Worker counts
  merge only on commit. Discarded jobs and their Z80 steps are separate.
  Counters are not timings or part of a snapshot.

## Test a change

`mise run profile:compare -- --base REV --trials 8 --timing-only` alternates
base/candidate and candidate/base. Lab builds the current harness against
both revisions using each revision's own lockfile. Choose a trusted base
whose locked `retroflux-test-host` supports workload v2 (`read_checked` and
`load_checked`), the profile worker protocol and `bench::replay_digest`.
Older bases cannot build the harness, even with `--timing-only`. Omit
`--timing-only` for candidate counters; use `--suite` or `--case`, `--first`
and `--frames` to focus on a workload. Inspect the paired report for route
regressions and uncertainty. Compare full release exports separately using
[Lab suite bench](mvs-milestone.md#reproduction), and check all four replay
channels. A clean timing digest is not a substitute for emulator parity.
