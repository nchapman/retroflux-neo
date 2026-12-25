# MVS motherboard and five-route performance

**Scope.** The production SDK and libretro cores use the same Rust machine.
This audit targets the stock-clock MVS motherboard and the cartridge bus
used by the current catalog, against [Team FB Neo and contributors,
revision `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`](reference.md).
It covers more device states than the five recordings exercise. It does
not establish electrical accuracy beyond FBNeo, certify every title or
promote the recordings to acceptance.

## Hardware audit

The linked comparisons record the pinned functions, assumptions and tests.
The main scheduler and bus are in [board.rs](../src/mvs/board.rs). Generated
programs and state tests exercise cases that are rare in gameplay.

| Path in the pin | Production behavior checked |
| --- | --- |
| Musashi, Sek and `NeoIRQUpdate` | [68000](m68k-parity.md): opcode legality, bus order and width, prefetch, flags, exception frames, STOP, held IRQs and instruction overshoot. The exhaustive opcode sweep and illegal-destination tests cover the review concern about PC-relative writes. |
| Zet, `neogeoSynchroniseZ80` and `BurnTimerUpdate` | [Z80](z80-parity.md): base and prefix spaces, interrupt delay, NMI, banked fetch, command/reply, timer crossing and BUSREQ. Pending command plus timer tested through restore on the sound bus. |
| `NeoInit`, `NeoMapActiveCartridge`, `MapVectorTable` and `NeoScan` | [Media](mvs.md) and [slots](mvs-slots.md): program placement, mirrors, vector ownership, program and sound banks, SM1, sparse 2/4/6-slot racks, empty-slot selection, retained sample mapping and topology validation. A single ZIP uses the one-slot path. |
| `NeoFrame`, `neogeoReset` and `neo_upd4990a.cpp` | [Clock](mvs-calendar.md): serial commands, pulse and calendar phase, elapsed CPU time, watchdog threshold and kicks, distinction between host and watchdog reset. Verification fixes the initial epoch, not successive reads. |
| `NeoStandardInputs`, `WriteIO1`, `RAMIndex` and card handlers | [Cabinet](mvs-cabinet.md): input banks, selectors, encoders, slot sensing, LED latch, SRAM locks, extra SRAM and card byte lanes, mirrors, write protection and persistence. `NeoButton2` is the coin/operator byte in `d_neogeo.cpp`, not the player-two joystick. |
| `NeoFrame`, `neo_sprite.cpp` and text/palette handlers | [Video](mvs-video.md): register lanes, shrink, chain inheritance, transparency, raster slices and timer reloads, sprite cutoff, fixed banking, animation, palette conversion and 304/320-pixel output. |
| `burn_ym2610.cpp`, `fm.c`, PSG and `ymdeltat.c` | [Audio](mvs-audio.md): FM operators, phase modulation and envelopes, PSG, ADPCM-A and shared or separate Delta-T samples, EOS, stereo mixing, timers, interpolation history and reset. |

No known discrepancy remains in these audited paths for the declared
configuration. This is not exhaustive state-space equivalence. The five
recordings use one slot, the default BIOS, standard controls and no card.
Other wiring, split samples and alternate BIOS selection have generated
coverage, not recorded gameplay. The adapter configures cards at load;
it does not supply a live card manager or FBNeo save-file importer.
Host feedback disabled in the pin, debug masks, optional external blending
tables, alternate soundtracks and non-MVS systems are not board devices
being compared here. Cartridge-specific transforms, protection devices
and new driver layouts are not established by this audit.

At the time of this five-route audit, [catalog coverage](mvs.md#cartridge-coverage) was 126 of 675 MVS
registrations, with 121 catalogued registrations lacking a frozen route
and 549 not catalogued. No additional game, recording or registration was
added. The broader [project criteria](../PLAN.md) still require per-driver
power-on evidence and independent acceptance review. A later [review](../suites/gameplay/acceptance/review.md)
accepted twelve routes, including three of these five.

## What the profiles changed

Sampled the release candidate on **each** full recording in a separate
Lab worker using `--case ID --wait-for-profiler` and macOS
`sample` at 1 ms. Profiling was off during the paired measurements.
Initial stacks highlighted ROM word reads, 68000 dispatch, sprite and
fixed-layer drawing, Z80 fetch and FM synthesis. Changes included:

- Precomputed opcode costs and condition masks, direct aligned ROM/RAM
  accesses and faster plain Z80 dispatch. Odd, boundary and handler
  transfers retain their bus semantics.
- Fold only complete iterations of stable 68000 polling loops. Require
  side-effect-free mappings, unchanged code, prefetch and flags, and stop
  at the scheduler budget. Trace builds use ordinary dispatch.
- Skip transparent rows, batch sprite spans and cache derived FM increments.
  Compare with scalar drawing and original sample output; rebuild derived
  state after restore.
- [Overlap sound with the display interval](architecture.md#parallel-sound-without-changing-guest-clocks).
  The first intervening bus access discards the worker result. Serial
  equivalence tests cover uninterrupted and interrupted frames and worker
  disconnection. The timing claim is wall time on a multicore machine,
  **not** less CPU time or a single-thread speedup.

## Verified results

Rust revision `8633c90287a262f57d6004acf51008e4e3e36739`, release exports,
Apple M4 Max, macOS arm64. Lab core BLAKE3:

- Rust: `4018364f125eb1391d6d924b1cd21c186042dbf2669661911cc224d2b4c33d59`
- FBNeo RTC verification build: `aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750`

**5 matched, 0 differing, 0 blocked.** All 25,968 steps from power-on
through the last recorded input matched video, PCM, AV metadata and system
RAM. The separate native/export probe matched 25,968 initial and 25,968
post-reset steps, including backup RAM. It exercised 30 cold reloads with
disk-backed SRAM and bidirectional state exchange, confirmed reset retention
and rejected a damaged snapshot on both adapters for every route. The
project check passed (270 Rust tests); 14 Python tests passed. Catalog
regeneration matched the committed table.

Lab verified correctness before timing each case. Five full trials per
core, alternating first core by pair, no pre-roll, 129,840 measured frames
per core. Frame columns are Lab's aggregate median in microseconds. Speedup
is FBNeo divided by Rust for that statistic. Route columns are the median
of the five trial elapsed times in milliseconds. Wins count pairs in which
Rust's individual trial frame median was lower.

| Case | Steps | FBNeo µs | Rust µs | Speedup | FBNeo ms | Rust ms | Wins |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| blazstar-gameplay | 6,384 | 234.209 | 214.125 | 1.09× | 1,494.70 | 1,458.86 | 4/5 |
| mslug-mission1 | 5,120 | 237.500 | 206.875 | 1.15× | 1,218.46 | 1,092.65 | 5/5 |
| pbobblen-round1 | 4,608 | 206.666 | 158.209 | 1.31× | 943.27 | 781.46 | 5/5 |
| samsho2-gameplay | 4,928 | 282.583 | 166.042 | 1.70× | 1,426.20 | 892.68 | 4/5 |
| wjammers-gameplay | 4,928 | 242.500 | 146.375 | 1.66× | 1,148.76 | 811.75 | 5/5 |

Rust was faster on every route by both median measures, also by the
median of the five per-trial frame medians. It did not win every pair:
Blazing Star and Samurai Shodown II each had one slower frame median.
Blazing Star had the smallest margin in total elapsed time. These numbers
describe this machine and run, not a guarantee for other hardware.

Lab lock checksums (see [public manifests](lab-diagnostics.md) for the
separate file hashes):

```text
blazstar-pilot-02 6d689a15003b220d8662a7184ec8998973eebec073eea6b0e2f0c4f461e6e4f3
mvs-pilot-04 ed88be699cb944ee748a7169c3c1869201cc20db257ecfa8e183438f3cd73451
puzzle-pilot-01 d5c68499e0f9f2ae14ef94a599e99c3f02a6caa4c59cb5d2688bd92070191620
samsho2-pilot-01 228408e9493f89f2faf8a5a47d6874f9cc59e5521eda61645e84394e6a15b912
wjammers-pilot-01 085a07f6924d6e93ad98681398b28f9a1b3a183d1583d5de1e13e15f005ac442
```

## Reproduction

Use the [private diagnostic setup](lab-diagnostics.md) with the same
authorized inputs, verification clock and pinned release libraries. Run
on an otherwise idle machine, without a profiler attached.

```sh
set -e
unset RETROFLUX_LAB
export CARGO_NET_OFFLINE=true
mise run check
python3 -B -m unittest discover -s tools -p 'test_*.py'
mise run build:export
sh tools/lab.sh --local retroflux.local.toml doctor --group diagnostics
sh tools/lab.sh --local retroflux.local.toml suite run --group diagnostics
for suite in mvs-pilot-04 puzzle-pilot-01 samsho2-pilot-01 blazstar-pilot-02 wjammers-pilot-01; do
  sh tools/lab.sh --local retroflux.local.toml suite bench \
    --suite "$suite" --paired --trials 5 --verify-first --json >"target/$suite-bench.json"
done
```

Use the [separate lifecycle probe](../suites/gameplay/README.md#mvs-lifecycle-probe)
for disk saves, reset and cross-adapter restoration. The synthetic bar
benchmark is not MVS evidence.
