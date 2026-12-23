# Arcade hardware milestones

**Next: integrate CPS-2 as a production machine.** Start at the shared
[host loader](src/arcade.rs), not another recording campaign. Both CPS-2
and CPS-3 currently reject game content before frame 0. Their generated
programs exercise real devices but do not execute the reviewed games.

Follow the [port plan](PLAN.md) for every milestone. Independent subsystem
work can overlap. Keep working through integration, reset, restore, persistence,
performance and replay; a first image or one passing game is not the finish.

## 1. CPS-2

Trace `Cps2Init`, `Cps2Frame`, `CpsRedraw` and `CpsAreaScan` in the pinned
Capcom drivers. Connect the [existing devices](docs/cps2.md) to a persistent
board selected by validated game media in both hosts.

- Validate the full set and board configuration, not just matching graphics
  and sound regions. Exercise reset, initial 68000 fetches and mapped RAM.
- Run the 68000 and QSound Z80 on the board timeline. Check shared RAM
  synchronization, audio commands, raster IRQs, register and sprite latches,
  input ports and EEPROM through CPU accesses.
- Follow the first frame through the actual host callbacks. Compare cold boot
  and relaunch with saved configuration separately. Cross-restore with a
  pending raster event and verify subsequent video, PCM and RAM.
- Use Alien vs. Predator and Street Fighter Alpha 3 to challenge the design.
  Run all five CPS-2 routes and retain the MVS and CPS-1 regressions. Identify
  remaining variants by their actual initialization and device differences.

## 2. CPS-3

Build a separate machine around the [SH-2 and board devices](docs/cps3.md),
not another CPS-1 mode. Trace `cps3Init`, `cps3Frame` and `cps3Scan`.

- Validate firmware and program and data SIMMs. Account for large sets such
  as Third Strike with board-specific archive bounds, not a global relaxation.
  Boot from the real reset path, not a generated linear program.
- Connect the SH-2 bus, on-chip timers, DMA completion, IRQ10/12, character
  and palette transfers, display lists, PCM and cabinet configuration.
  Test timing across frame boundaries and checkpoints during transfers.
- Compare Red Earth and Third Strike from clean storage, then all five
  CPS-3 routes. Check configuration across fresh launches against the
  [reference baselines](docs/capcom-baselines.md), independently of save RAM.

## Subsequent deliveries

3. **Shared devices.** Consolidate CPU, audio and peripheral implementations
   where multiple working boards demonstrate the same contract. Retain tests
   for different interrupt timing, clocks and reset semantics. Do this during
   integration where useful, not as a prerequisite for new boards.
4. **MVS, CPS-1 and Namco variants.** Exercise catalogued sets from power-on.
   Group remaining variants by actual media placement, maps, input panels,
   sound and video paths. Implement missing hardware rather than counting
   extra descriptors as working sets.
5. **Galaxian and early arcade boards.** Trace `GalFrame`, `GalDraw` and
   `GalScan` back to each initializer. Integrate the CPU maps, interrupt
   sources, discrete or chip sound paths and video hardware. Check which
   variants really share those devices before extending coverage.
6. **Remaining families.** Use the [full inventory](docs/arcade-inventory.md)
   and [board-pair ledger](docs/board-pairs.md) to prioritize shared paths
   across Sega, Taito, Konami, PGM, Cave, Toaplan and other drivers. Resolve
   singleton and split groups too. The ledger's 585 local games are a planning
   sample, not a substitute for the full pinned arcade set.

## Regression and acceptance status

The [20 reviewed diagnostics](suites/gameplay/diagnostics/frozen.md) are
regression inputs. The first two columns of games preserve the original
comparison order; they do not limit implementation scope.

| Board | First | Second | Other frozen games | Rust replay |
| --- | --- | --- | --- | --- |
| MVS | `mslug` | `pbobblen` | `blazstar`, `wjammers`, `samsho2` | 5 matched |
| CPS-1 | `ffight` | `sf2` | `ghouls`, `strider`, `1941` | 5 matched |
| CPS-2 | `avsp` | `sfa3` | `19xx`, `spf2t`, `ddsom` | 5 blocked at load |
| CPS-3 | `redearth` | `sfiii3` | `jojo`, `sfiii2`, `sfiii` | 5 blocked at load |

`sfiii` is the Europe 970204 parent. `jojoba` was excluded because five
archive members differed from the pin. The [MVS pilot](docs/mvs.md#metal-slug-pilot-handoff)
still needs independent review and does not cover enemy defeat and scrolling
past the bridge crate. The [Namco traces](docs/reference.md#standard-namco-maze-hardware)
are synthetic, not frozen gameplay.

There are no configured acceptance suites. Keep this gap explicit while
implementation continues. Reuse the [offline replay procedure](docs/lab-diagnostics.md);
new gameplay needs [approval and review](suites/gameplay/README.md). Do not
promote diagnostics, change pins or waive comparisons to close a milestone.
