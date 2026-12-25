# Replay the fourteen Neo Geo MVS diagnostics

The Rust export matched all fourteen frozen routes from cold power-on:
**14 matched, 0 differing, 0 blocked** on video, PCM, AV metadata and
system RAM. These are diagnostic results, not an acceptance run.
The [audited build](mvs-milestone.md) (Rust `8633c90`, FBNeo RTC
`88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`) was unchanged.
Batch 02 adds 44,744 steps to the original 25,968. The published paired
benchmarks and lifecycle results cover only the original five.

| Game | Suite and lock manifest | Steps |
| --- | --- | ---: |
| Metal Slug | [mvs-pilot-04](../suites/gameplay/diagnostics/mvs-pilot-04.sha256) | 5,120 |
| Puzzle Bobble | [puzzle-pilot-01](../suites/gameplay/diagnostics/puzzle-pilot-01.sha256) | 4,608 |
| Windjammers | [wjammers-pilot-01](../suites/gameplay/diagnostics/wjammers-pilot-01.sha256) | 4,928 |
| Samurai Shodown II | [samsho2-pilot-01](../suites/gameplay/diagnostics/samsho2-pilot-01.sha256) | 4,928 |
| Blazing Star | [blazstar-pilot-02](../suites/gameplay/diagnostics/blazstar-pilot-02.sha256) | 6,384 |
| Baseball Stars 2 | [bstars2-pilot-01](../suites/gameplay/diagnostics/bstars2-pilot-01.sha256) | 4,800 |
| Fatal Fury Special | [fatfursp-pilot-01](../suites/gameplay/diagnostics/fatfursp-pilot-01.sha256) | 4,944 |
| The King of Fighters ’97 | [kof97-pilot-02](../suites/gameplay/diagnostics/kof97-pilot-02.sha256) | 6,076 |
| Magical Drop III | [magdrop3-pilot-01](../suites/gameplay/diagnostics/magdrop3-pilot-01.sha256) | 4,224 |
| Neo Drift Out | [neodrift-pilot-02](../suites/gameplay/diagnostics/neodrift-pilot-02.sha256) | 5,632 |
| Shock Troopers | [shocktro-pilot-01](../suites/gameplay/diagnostics/shocktro-pilot-01.sha256) | 4,944 |
| Aero Fighters 2 | [sonicwi2-pilot-01](../suites/gameplay/diagnostics/sonicwi2-pilot-01.sha256) | 4,136 |
| Spin Master | [spinmast-pilot-01](../suites/gameplay/diagnostics/spinmast-pilot-01.sha256) | 4,356 |
| Neo Bomberman | [neobombe-pilot-02](../suites/gameplay/diagnostics/neobombe-pilot-02.sha256) | 5,632 |
| **Total** | | **70,712** |

The second entry in each manifest pins the original lock by SHA-256.
See the [first two reviews](../suites/gameplay/README.md#frozen-private-diagnostic)
and [event ledger](../suites/gameplay/diagnostics/frozen.md#reviewed-routes).
Use `--group diagnostics` for the complete set or `--suite mvs-pilot-04`
for Metal Slug alone.

## Public checks

```sh
mise run doctor:public
mise run lab -- suite list
python3 -B tools/test_lab_diagnostics.py
```

These check registrations and public pins, not private recordings or
candidate output. Python tests need 3.11+. The [Lab launcher](../tools/lab.sh)
builds and caches the pinned tool on first use unless `RETROFLUX_LAB`
overrides it. For offline work, cache the pinned release first.

## Private replay

Copy `retroflux.local.example.toml` to `retroflux.local.toml` and review
every path. Loading a core executes native code. Use only trusted libraries,
authorized original trial trees, the [verification build](reference.md#private-verification-build)
and pinned firmware. Build the candidate at the configured path. The local
doctor checks all fourteen trial trees and pins before loading either core.

```sh
unset RETROFLUX_LAB
export CARGO_NET_OFFLINE=true
mise run build:export &&
  sh tools/lab.sh --local retroflux.local.toml doctor --group diagnostics &&
  sh tools/lab.sh --local retroflux.local.toml suite run --group diagnostics
```

No player or prior save is needed. Each plan supplies
`retroflux_neo_clock=verification` to Rust. Keep reference options on the
reference side. Do not regenerate missing inputs. Append `--json` to a
single run for a private report. Check the final frame against the table.
Exit codes: 0 matched, 1 differing, 2 blocked. Count unrun cases as blocked
if the run stops early. Report the first differing channel and step.

## Lifecycle evidence

At Rust revision `9d58e01`, the [pinned reference](reference.md) and Rust
export matched the original five routes. A separate native/export comparison also
matched 25,968 initial and 25,968 post-reset MVS steps, including backup
RAM. Six checkpoint pairs per route exercised cold reload and bidirectional
state exchange. Thirty explicit save-file round trips restored 64 KiB of
SRAM before volatile state. Both adapters rejected a damaged state on each
route. This does not establish save-only gameplay resumption, automatic
persistence or FBNeo state compatibility.

`mise run verify` replays only the twelve-route [acceptance suite](../suites/gameplay/acceptance/review.md).
It is a separate gate, not a shortcut for these fourteen runs.
