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

## Measured scope at Rust revision `9d58e01`

Reference: FBNeo `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab` with the
[verification build](reference.md#private-verification-build), SHA-256
`f3f431af71d1b5146498ea911cac12df4b09d6975c3b3f9e4915b890d9dd9b64`.
Export BLAKE3: `02f8d480e44979e556512e24ce47a9430395e2f1405a904d529e9b9b2b4fbb6c`.
Individual lock SHA-256 values are the second entries in the adjacent
[`*.sha256` manifests](../suites/gameplay/diagnostics/).

- Full diagnostic selection: 10 matched (all MVS and CPS-1, 45,088 steps),
  zero differing, 10 blocked (all CPS-2 and CPS-3, 31,674 steps not verified).
  The first block was `19xx-gameplay` at frame 0: the candidate rejected the
  content at load, and the worker reported `failed to fill whole buffer`.
  The acceptance selection is empty, not a pass.
- Separate local native/export lifecycle harness, **not** the reference
  comparison: 45,088 initial and 45,088 post-reset steps matched on those
  same ten routes for video, PCM, AV metadata and system RAM. Six cold
  reload and bidirectional snapshot checkpoint pairs per route passed
  (60 total), as did ten post-reset snapshot exchanges. Both adapters
  rejected a damaged snapshot on each route.
- MVS compared 65,536 bytes of backup RAM on 25,968 initial and 25,968
  post-reset steps. Thirty explicit host save-file round trips passed;
  restoring volatile state followed SRAM reload. This checks transfer
  and reset retention, not save-only gameplay resumption, automatic
  persistence or compatibility with FBNeo saves. CPS-1 exposed no save
  RAM. There is no real-set lifecycle result here for any other driver.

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
