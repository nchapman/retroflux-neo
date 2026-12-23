# Replay the 20 frozen arcade diagnostics

Each reviewed trial is now a **named frozen diagnostic**, not acceptance.
The suite name is the original trial name, including the pilot number.
See the [first two MVS reviews](../suites/gameplay/README.md#frozen-private-diagnostic)
and [remaining 18 routes](../suites/gameplay/diagnostics/frozen.md#reviewed-routes).
There are still no acceptance suites; `mise run verify` is not this check.

## Offline commands

From the port root, use a trusted, already cached release of Lab at
`b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032`. The [launcher](../tools/lab.sh)
otherwise tries to install it; keep Cargo offline and disable the executable
override. No sibling checkout or generation is needed.

```sh
unset RETROFLUX_LAB
export CARGO_NET_OFFLINE=true
python3 -B tools/test_lab_diagnostics.py  # Python 3.11+, public metadata only
sh tools/lab.sh doctor --public
```

For private checks, use only the approved original trial trees and an
already reviewed local configuration authorizing the pinned reference,
trusted Rust export and MVS firmware. Do not add paths to the project file.
The local doctor checks pins, firmware and file availability without loading
cores. Stop on failure; do not regenerate or re-freeze missing inputs.

```sh
sh tools/lab.sh suite list
sh tools/lab.sh --local retroflux.local.toml doctor --group diagnostics &&
  sh tools/lab.sh --local retroflux.local.toml suite run --group diagnostics
```

For one trial, e.g. the first blocked route in alphabetical order on the
original two-board export:

```sh
sh tools/lab.sh --local retroflux.local.toml suite run --suite 19xx-pilot-01
```

Append `--json` to `suite run` for a private report. For the full group,
expect 20 entries in `suites`, one case each. Count by suite `exit_code`:
0 matched, 1 differing, 2 blocked (including setup errors without case
rows). The process returns the highest code. A missing report or missing
coverage is blocked, not a pass. For a match, check `report.cases[0].frame`
against `expected_frames`; all 20 routes total 76,762 steps. Keep reports
private. Do not filter with `--fast` or treat a partial run as full coverage.

## Why registration works

Lab's pinned [project checks](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/apps/retroflux-lab/src/project/config.rs)
allow a relative workspace per suite. Each public JSON is the portable plan
from the reviewed lock, **not** a new recording or replacement lock. Its
adjacent manifest pins that JSON and the original lock at its exact trial
name. Public doctor checks the plan and manifest structure, not private lock
bytes. The Python tests independently bind the lock entries to the published
reviews. Local Lab checks both file digests, the lock checksum and equality
of the decoded plans. Replay uses the **original lock** and its relative
recording and parent ZIP, from power-on with fresh storage.

All routes compare video, audio, AV metadata and system RAM. Only MVS stages
its pinned firmware and passes `retroflux_neo_clock=verification` to the Rust
candidate. CPS-2 and CPS-3 modes have no generation presets. The reference
options remain in each plan; do not pass them to Rust. Use `suite run`, not
`suite workload`: that separate native export API cannot represent the MVS
firmware pins and uses ZIP member selection rather than these arcade archives.
