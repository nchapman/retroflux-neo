# Roadmap

Target FBNeo's arcade hardware families in this repository. Start with
**two distinct games per hardware family** before adding depth. Use the
first for power-on and initial implementation, the second to catch
title-specific assumptions. Freeze and verify each reference independently.
Don't wait for the whole collection before starting a board.

## First pairs

| Hardware | First game | Second game | Reference status |
| --- | --- | --- | --- |
| Neo Geo MVS | Metal Slug | Puzzle Bobble | Two frozen diagnostics; no candidate parity |
| CPS-1 | Final Fight | Street Fighter II | Parent archives validated; reset vectors fetched |
| CPS-2 | Alien vs. Predator | Street Fighter Alpha 3 | Archive metadata checked |
| CPS-3 | Red Earth | Street Fighter III: Third Strike | Archive metadata checked |

The next three pairs matched the pinned arcade DAT by size and CRC in the
ZIP directories, not by boot or replay. Before recording, confirm the
driver, parent, BIOS and control layout. Inspect and replay the first game
before starting the second. Use distinct parent titles, not regional sets.
When only one title is available, record the gap rather than filling it
with a game from unrelated hardware. Broaden coverage later by board
variant, timing, peripherals and features the first two games miss.

## Work plan

1. **Here — board diagnostics.** ROM-free SDK machine and export only.
   The [separate Rust diagnostic](PLAN.md#mvs-reset-probe) matches the MVS
   pilots' RAM and pixels through the last step; no SDK or audio parity claim.
   Pinned MVS boot and [private pilot](suites/gameplay/README.md#frozen-private-diagnostic)
   verified on the RTC build. Pulse caught the expected mismatch.
2. **Validate the board map.** The [pair ledger](docs/board-pairs.md)
   retains every original key and proposed pair. Beyond the four mandatory
   pairs, track 41 source-backed proposals and 23 provisional comparisons;
   six groups lack parents and seven require splits. A proposed pair is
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
4. **First machine slice (later).** Test a generated board fixture through
   native and export, including input, RAM, pixels, sound, unload and
   cross-restore. Trace an instruction crossing vblank. Start reset vectors,
   mapping and scheduler against the pinned source; work from the first
   failing boundary to the pilot, not from game-specific shortcuts.
5. **Acceptance.** Add reviewed routes across genres and board variants only
   after the pilot. Check state, persistence and performance separately.
   Report every frozen case and every blocker. No extrapolation to other
   FBNeo systems or physical cabinets.
