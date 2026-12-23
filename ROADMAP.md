# Roadmap

Target FBNeo's arcade hardware families in this repository. Start with
**two distinct games per hardware family** before adding depth. Use the
first for power-on and initial implementation, the second to catch
title-specific assumptions. Freeze and verify each reference independently.
Don't wait for the whole collection before starting a board.

## First pairs

| Hardware | First game | Second game | Reference status |
| --- | --- | --- | --- |
| Neo Geo MVS | Metal Slug | Puzzle Bobble | Both frozen diagnostics match; acceptance open |
| CPS-1 | Final Fight | Street Fighter II | [Both adapters](PLAN.md#cps-1-adapter-and-reset-probe) matched cold and reset probes; export matches both recordings |
| CPS-2 | Alien vs. Predator | Street Fighter Alpha 3 | [Dual-CPU hardware test](PLAN.md#cps-2-dual-cpu-board-diagnostic) matches; no Rust game boot yet |
| CPS-3 | Red Earth | Street Fighter III: Third Strike | [Generated SH-2 board](PLAN.md#cps-3-sh-2-board-comparison) and [display comparison](PLAN.md#cps-3-display-comparison) match; no Rust game boot yet |

Both CPS-2 and CPS-3 pairs [boot reproducibly in FBNeo](PLAN.md#cps-2-and-cps-3-reference-baselines),
not yet in Rust. Use empty save directories for each cold run: these
games persist configuration outside libretro save RAM. All four reference games have frozen
gameplay recordings. Inspect and replay each pilot before expanding. Use distinct parent titles, not regional sets.
When only one title is available, record the gap rather than filling it
with a game from unrelated hardware. Broaden coverage later by board
variant, timing, peripherals and features the first two games miss.

## Gameplay recordings: five titles per system

Record on the pinned FBNeo reference; Rust boot is not a prerequisite.
Keep the first pairs above in order. These are distinct parent drivers in
FBNeo `88e7f4a5`, not regional clones. The table tracks reviewed recordings,
not acceptance or Rust parity. A driver in the queue does not authorize play.

| System | Frozen diagnostics | Queue in play order |
| --- | --- | --- |
| MVS | `mslug`, `pbobblen`, `blazstar`, `wjammers`, `samsho2` | Complete |
| CPS-1 | `ffight`, `sf2`, `ghouls`, `strider`, `1941` | Complete |
| CPS-2 | `avsp`, `sfa3`, `19xx`, `spf2t`, `ddsom` | Complete |
| CPS-3 | `redearth`, `sfiii3`, `jojo`, `sfiii2`, `sfiii` | Complete |

Street Fighter III: New Generation (`sfiii`, Europe 970204) fills the fifth
CPS-3 slot. We excluded `jojoba` because five archive members differed from
the pinned parent.

See the [reviewed recordings and lock digests](suites/gameplay/diagnostics/frozen.md).
Inspect and watch the first pilot before batching. For each game, record an observed gameplay event
and its one-based frame, freeze the inputs and reproduce them offline on
video, audio, AV and system RAM. Link the evidence here before moving a
title out of the queue. Retry menu-only runs in a fresh trial. Neither
unattended boot traces nor repeat runs of one title fill another slot.

## Work plan

1. **Integrate boards by subsystem.** The [Rust export](suites/gameplay/diagnostics/frozen.md#rust-candidate-results)
   matches all ten reviewed MVS and CPS-1 routes. Keep those regressions
   running while [parallel ports](docs/architecture.md#parallel-subsystem-ports)
   connect CPS-2 and CPS-3 to their board buses, loaders and both hosts.
   The [pinned arcade inventory](docs/arcade-inventory.md) counts 9,237
   game drivers. Rust catalogs 130 standard MVS cartridges and five CPS-1
   parents; 125 of those MVS entries lack real boot evidence. The 585 local
   sets below are a separate sample, not the denominator.
2. **Validate the board map.** The [pair ledger](docs/board-pairs.md)
   retains every original key and proposed pair. Beyond the four mandatory
   pairs, track 44 source-backed proposals and 19 provisional comparisons;
   six groups lack parents and eight require splits. A proposed pair is
   not permission to record or a reason to discard the other titles.
   The private first pass matched 585 game
   ZIP names and one BIOS to the pinned arcade DAT. It proposes 81 pairs
   and leaves 150 singleton groups. These are planning groups, **not** a
   hardware count. Review FBNeo hardware flags and shared driver files
   against initialization paths, CPU maps and devices. Split or merge
   groups accordingly. Do not treat a manufacturer or misc flag as a board.
3. **Qualify MVS coverage.** Have another reviewer reproduce the frozen
   diagnostic offline. Enemy defeat and scrolling beyond the bridge crate
   remain uncovered. Require fresh authorization for further model play.
4. **Lifecycle.** Repeat the MVS reset comparison, cross-restore,
   invalid-state and disk checks on each additional board.
   Keep the generated board test and frozen play as separate checks.
5. **Acceptance.** Add reviewed routes across genres and board variants only
   after the pilot. Check state, persistence and performance separately.
   Report every frozen case and every blocker. No extrapolation to other
   FBNeo systems or physical cabinets.
