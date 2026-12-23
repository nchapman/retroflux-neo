# MVS performance across fourteen frozen routes

This run compares the same [diagnostic routes](lab-diagnostics.md) before
and after two changes to the shared Rust machine. It measures the recorded
intervals, not entire games. All comparisons use the pinned FBNeo RTC
build at revision `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`,
the verification clock and the original suite locks.

## Why these changes

[Retroflux Lab profiles](mvs-profiling.md) separated timing, work counts
and stack sampling. The initial one-trial map covered all 70,712 frames
with 63 counters, including coarse opcode groups. It was used for selection,
not speedup claims. The committed profiler replaces the coarse groups with
actual decoder rows. Do not edit the machine between capture passes. A
later map that spanned an edit was excluded; the driver now checks for
source changes as well as matching replay digests.

- **68000:** Lab `explain` and `breakdown` on Neo Bomberman frames
  4,900–5,139 showed 5,652 TST/TAS selections per frame (91.5% of the
  control map). CPU leaves accounted for 78.1% of the 219 samples in this
  window. Inspection of repeated instruction sequences confirmed tests
  at signed displacements from unchanged address registers. Fold only
  whole fixed-point iterations with stable instruction and operand reads,
  identical flags and the correct prefetch, now including word branches.
  The regression compares final registers, timing and prefetch across 74
  slice budgets, and checks every access on odd and volatile paths.
- **Sprites:** The map's `video.sprite_rows` stress and guard windows on
  Neo Drift Out were frames 131–250 and 11–130. Two timing trials and
  18 sampling repetitions per window gave 855 and 477 samples. Lab
  `report --control` attributed about 177 µs/frame of the difference
  to `Video::draw_to` (42,976 vs 67 submitted rows/frame). This is
  a scene contrast, not an isolated per-row cost. Across routes, opaque
  rows were common: 84% of submitted rows on Neo Bomberman. A packed
  zero-pen check lets unshrunk, unclipped opaque rows write all 16 pixels
  without per-pixel transparency branches. Tests cover all 65,536
  transparency masks in both directions, plus existing scalar span tests.

## Release comparison

Apple M4 Max, macOS arm64, Rust 1.99.0. Five alternating reference/Rust
pairs per route per build (AB, BA, AB, BA, AB), from frame 1 with no
pre-roll, verification before timing, no attached profiler. Each side
measured 353,560 steps per run. The original export was built at
`5a31da6`; optimized Rust at `10869ab`. Lab verified the same locks, complete lengths and reference
binary in both runs. Both Rust exports matched all four channels through
each final input: **14 matched, 0 differing, 0 blocked**.

Each cell gives **aggregate frame median in µs / median whole trial in ms**.
Δ is the change in Rust whole-trial median; negative is faster. The two
FBNeo columns give context for host variation across the separate runs.

| Route | FBNeo before | Rust before | FBNeo after | Rust after | Δ Rust |
|---|---:|---:|---:|---:|---:|
| blazstar | 218.88 / 1415.21 | 195.29 / 1289.96 | 219.75 / 1397.49 | 187.08 / 1321.01 | +2.4% |
| bstars2 | 235.50 / 1148.65 | 253.04 / 1243.83 | 232.38 / 1111.93 | 175.96 / 874.39 | -29.7% |
| fatfursp | 275.00 / 1336.28 | 237.54 / 1198.59 | 281.29 / 1360.87 | 153.54 / 823.91 | -31.3% |
| kof97 | 282.42 / 1692.25 | 268.33 / 1688.08 | 277.88 / 1674.37 | 205.88 / 1266.10 | -25.0% |
| magdrop3 | 251.67 / 1089.40 | 142.25 / 810.11 | 248.46 / 1064.03 | 147.21 / 813.82 | +0.5% |
| mslug | 234.29 / 1196.03 | 205.83 / 1074.93 | 232.46 / 1201.20 | 204.71 / 1084.54 | +0.9% |
| neobombe | 217.58 / 1234.78 | 267.96 / 1648.83 | 221.71 / 1262.04 | 142.96 / 924.84 | -43.9% |
| neodrift | 246.00 / 1427.51 | 247.79 / 1455.68 | 247.21 / 1431.38 | 249.75 / 1465.77 | +0.7% |
| pbobblen | 195.42 / 907.11 | 148.12 / 730.96 | 195.92 / 907.86 | 143.58 / 712.84 | -2.5% |
| samsho2 | 267.62 / 1298.24 | 156.08 / 863.80 | 270.46 / 1306.22 | 154.67 / 877.36 | +1.6% |
| shocktro | 218.46 / 1109.66 | 133.42 / 743.40 | 226.50 / 1162.79 | 137.92 / 782.16 | +5.2% |
| sonicwi2 | 197.75 / 818.19 | 126.50 / 596.90 | 211.42 / 886.23 | 131.04 / 607.71 | +1.8% |
| spinmast | 234.21 / 1006.72 | 260.92 / 1144.89 | 240.29 / 1032.24 | 268.21 / 1195.18 | +4.4% |
| wjammers | 234.58 / 1155.02 | 137.12 / 744.43 | 227.75 / 1108.45 | 134.58 / 743.36 | -0.1% |

The sum of whole-route medians fell **11.43%**, from 15,234.39 to
13,492.99 ms. FBNeo moved from 16,835.05 to 16,907.11 ms (+0.43%).
Rust finished ahead of FBNeo on 12 routes, trailing on Neo Drift Out
and Spin Master. Six Rust routes improved, driven by Neo Bomberman,
KOF ’97, Fatal Fury Special and Baseball Stars 2. Eight regressed;
the largest were Shock Troopers (+5.2%) and Spin Master (+4.4%).
FBNeo also slowed on both. The Rust builds were measured in separate
runs, so these differences include possible host variation.

Lab's six-pair native comparison found a 53.12% improvement in the
Neo Bomberman window. Neo Drift Out was inconclusive (−0.17%).
These are comparisons of the combined changes, not evidence for
a separate sprite speedup.

## Reproduce

Use the [private setup](lab-diagnostics.md#private-replay) on each trusted
revision. Save reports separately. Do not run the profiler or other heavy
work during measurements.

```sh
set -e
unset RETROFLUX_LAB
export CARGO_NET_OFFLINE=true
umask 077
mise run build:export
lab() { sh tools/lab.sh --local retroflux.local.toml "$@"; }
lab doctor --group diagnostics
lab suite run --group diagnostics
for suite in mvs-pilot-04 puzzle-pilot-01 samsho2-pilot-01 blazstar-pilot-02 \
  wjammers-pilot-01 bstars2-pilot-01 fatfursp-pilot-01 kof97-pilot-02 \
  magdrop3-pilot-01 neodrift-pilot-02 shocktro-pilot-01 sonicwi2-pilot-01 \
  spinmast-pilot-01 neobombe-pilot-02; do
  lab suite bench --suite "$suite" --paired --trials 5 --verify-first --json \
    > "target/$(git rev-parse --short HEAD)-$suite.json"
done
```

For the native window checks, use the optimized checkout and a trusted
`e3376cd` (the profiling harness before the optimizations). Lab compares
identical windows with alternating order and full recording digests:

```sh
mise run profile:compare -- --base e3376cd --case neobombe-gameplay --first 4900 --frames 240 --trials 6
mise run profile:compare -- --base e3376cd --case neodrift-gameplay --first 131 --frames 120 --trials 6
```

## Measured export BLAKE3 and suite lock checksums

```text
before 4018364f125eb1391d6d924b1cd21c186042dbf2669661911cc224d2b4c33d59
after  76807607df3944cf7f24a31661844056f6a3351784b7726ed794b3453c135bfe

blazstar-pilot-02 6d689a15003b220d8662a7184ec8998973eebec073eea6b0e2f0c4f461e6e4f3
bstars2-pilot-01 004eca4b607c33e2584a100e5185e6e10f6a6ba0e66b99e74a6815eeb6fab528
fatfursp-pilot-01 9d9fe98ef3147eec62b7919cb79be9e823968d150eb712de092c107085a93f8b
kof97-pilot-02 7e848ad82a9455de3799c5debe3e8fe9ebbafe64a59670ceb391997af63c50ef
magdrop3-pilot-01 4528df34d685a01ce0b77169fa58ce779e4856c4c18700e14c64b6d7089a0516
mvs-pilot-04 ed88be699cb944ee748a7169c3c1869201cc20db257ecfa8e183438f3cd73451
neobombe-pilot-02 faa24fed6760b99fe43e5e75a13893a84c7e4b67c199c7026b11ab3f1405f630
neodrift-pilot-02 78c17d840a6465339f2a47902c081eb6e71a847429c99a134967909fbe1bc889
puzzle-pilot-01 d5c68499e0f9f2ae14ef94a599e99c3f02a6caa4c59cb5d2688bd92070191620
samsho2-pilot-01 228408e9493f89f2faf8a5a47d6874f9cc59e5521eda61645e84394e6a15b912
shocktro-pilot-01 1f89fe836bea90b0d9e521385bbf089aa1b28da07496436e278115bbd1a76f0f
sonicwi2-pilot-01 325596bc2f84269d5a9557d618372c49426865735227f1088ac593d38184c5ce
spinmast-pilot-01 e2b93efed4757f5e1c686aa9f05cc957f4777d149337a24ef10013f54bef9c4e
wjammers-pilot-01 085a07f6924d6e93ad98681398b28f9a1b3a183d1583d5de1e13e15f005ac442
```
