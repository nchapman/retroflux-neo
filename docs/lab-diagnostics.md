# Replay the five Neo Geo MVS diagnostics

The Rust export matched all five frozen routes from cold power-on:
**5 matched, 0 differing, 0 blocked** on video, PCM, AV metadata and
system RAM. These are diagnostic results, not an acceptance run.

| Game | Suite and lock manifest | Steps |
| --- | --- | ---: |
| Metal Slug | [mvs-pilot-04](../suites/gameplay/diagnostics/mvs-pilot-04.sha256) | 5,120 |
| Puzzle Bobble | [puzzle-pilot-01](../suites/gameplay/diagnostics/puzzle-pilot-01.sha256) | 4,608 |
| Windjammers | [wjammers-pilot-01](../suites/gameplay/diagnostics/wjammers-pilot-01.sha256) | 4,928 |
| Samurai Shodown II | [samsho2-pilot-01](../suites/gameplay/diagnostics/samsho2-pilot-01.sha256) | 4,928 |
| Blazing Star | [blazstar-pilot-02](../suites/gameplay/diagnostics/blazstar-pilot-02.sha256) | 6,384 |
| **Total** | | **25,968** |

The second entry in each manifest pins the original lock by SHA-256.
See the [first two reviews](../suites/gameplay/README.md#frozen-private-diagnostic)
and [event ledger](../suites/gameplay/diagnostics/frozen.md#reviewed-routes).
The ledger and Lab registry retain 15 other arcade trials. Select MVS by
suite name; `--group diagnostics` and `--all` are broader than this target.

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
and pinned firmware. Build the candidate at the configured path. The group
doctor checks the entire historical registry; for an MVS-only workspace
use the individual suite runs below, which validate their own pins.

```sh
unset RETROFLUX_LAB
export CARGO_NET_OFFLINE=true
mise run build:export || exit 1
for suite in mvs-pilot-04 puzzle-pilot-01 wjammers-pilot-01 samsho2-pilot-01 blazstar-pilot-02
do
  sh tools/lab.sh --local retroflux.local.toml suite run --suite "$suite" || exit $?
done
```

No player or prior save is needed. Each plan supplies
`retroflux_neo_clock=verification` to Rust. Keep reference options on the
reference side. Do not regenerate missing inputs. Append `--json` to a
single run for a private report. Check the final frame against the table.
Exit codes: 0 matched, 1 differing, 2 blocked. Count unrun cases as blocked
if the loop stops early. Report the first differing channel and step.

## Lifecycle evidence

At Rust revision `9d58e01`, the [pinned reference](reference.md) and Rust
export matched these routes. A separate native/export comparison also
matched 25,968 initial and 25,968 post-reset MVS steps, including backup
RAM. Six checkpoint pairs per route exercised cold reload and bidirectional
state exchange. Thirty explicit save-file round trips restored 64 KiB of
SRAM before volatile state. Both adapters rejected a damaged state on each
route. This does not establish save-only gameplay resumption, automatic
persistence or FBNeo state compatibility.

There are no configured acceptance cases. `mise run verify` is a separate
gate, not a shortcut for these five runs.
