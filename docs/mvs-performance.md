# MVS performance across fourteen frozen routes

## Common opcodes, lazy timers and a portable PGO build

Mean µs per frame over whole routes, median of nine fresh runs in shuffled
order, against `a07fd9b`. Ordinary and PGO builds both matched all 14
diagnostics and `mvs-v1` first. These are means from a separate session;
don't compare them with the frame medians below.

| Route | FBNeo | Before | Ordinary | PGO | Ordinary vs FBNeo | PGO vs FBNeo |
|---|---:|---:|---:|---:|---:|---:|
| blazstar | 220.9 | 114.6 | 95.3 | 84.1 | 2.32× | 2.63× |
| bstars2 | 235.5 | 121.3 | 104.2 | 96.9 | 2.26× | 2.43× |
| fatfursp | 271.4 | 110.9 | 102.7 | 94.3 | 2.64× | 2.88× |
| kof97 | 276.9 | 141.3 | 128.8 | 117.7 | 2.15× | 2.35× |
| magdrop3 | 254.7 | 124.1 | 113.1 | 103.8 | 2.25× | 2.45× |
| mslug | 233.1 | 112.9 | 102.7 | 93.5 | 2.27× | 2.49× |
| neobombe | 219.3 | 92.4 | 78.9 | 74.1 | 2.78× | 2.96× |
| neodrift | 250.0 | 119.7 | 108.0 | 96.1 | 2.31× | 2.60× |
| pbobblen | 197.0 | 98.0 | 83.4 | 74.6 | 2.36× | 2.64× |
| samsho2 | 266.0 | 125.5 | 117.6 | 109.2 | 2.26× | 2.44× |
| shocktro | 221.0 | 94.2 | 89.0 | 81.9 | 2.48× | 2.70× |
| sonicwi2 | 202.1 | 89.8 | 81.9 | 75.3 | 2.47× | 2.68× |
| spinmast | 235.5 | 100.7 | 92.5 | 82.7 | 2.55× | 2.85× |
| wjammers | 227.9 | 117.9 | 107.1 | 99.4 | 2.13× | 2.29× |

Geometric means: the ordinary build is 1.11× as fast as before and 2.37×
FBNeo. PGO is 1.22× the old ordinary build and 2.59× FBNeo.

- **68000.** [dispatch.rs](../src/m68k/dispatch.rs) compiles the one decoder
  again for each of 200 opcode forms with their fixed bits known. A temporary
  counter in `execute` at `a07fd9b` ranked the forms, each diagnostic
  route weighted equally. They cover 94.8% of executed instructions; the
  rest use the decoder as before. 240 forms were no faster.
- **Timers.** The YM2610 timers settle when one can expire or be observed,
  not after every Z80 instruction.
- **ADPCM.** Each voice is decoded over a whole block of samples.
- Not worth keeping: splitting sprite drawing across two threads (2% slower)
  and storing cycle counts beside the opcode index (no change).

## Final campaign: 2× on every route

At `5d08503` one host-native PGO export passed all 14 whole-route
thresholds, including the four misses in the first campaign below. Same
host, compiler, FBNeo revision, locks and protocol: verification first,
ten alternating release pairs (AB/BA five times) per route from frame one,
no profiling or excluded trials. Independent diagnostics replay matched
video, audio, AV and system through all 70,712 frames: 14 matched,
0 differing, 0 blocked. This does not establish acceptance coverage.

- Rust BLAKE3: `aa34e4c0ed4e74ef26b04ba984d81e9545a469d4f7b4f3f8c924189a2a2add89`
- FBNeo BLAKE3: `aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750`
- Both campaigns: SHA-256 of sorted UTF-8 `suite checksum` lines
  (one space, LF after each) from the [lock list](#measured-export-blake3-and-suite-lock-checksums):
  `66ab88fabae9a1d8f7596891b320cab01e7503d9148281e0bfed3ecedc466c0e`.

| Group | FBNeo ms | Rust ms | Saved | Speedup |
|---|---:|---:|---:|---:|
| All | 16205.88 | 7069.29 | 56.38% | 2.292× |
| Training | 7389.95 | 3380.92 | 54.25% | 2.186× |
| Other | 8815.94 | 3688.37 | 58.16% | 2.390× |

Totals sum route medians. Frame statistics pool ten runs. Δ compares
Rust route medians to `7b79e91`, as in the first campaign.

| Route | FBNeo µs/frame | Rust µs/frame | Saved | FBNeo ms/route | Rust ms/route | Saved | Δ Rust |
|---|---:|---:|---:|---:|---:|---:|---:|
| blazstar | 212.50 | 100.79 | 52.57% | 1361.31 | 675.74 | 50.36% | -28.72% |
| bstars2 | 229.50 | 102.29 | 55.43% | 1102.27 | 500.61 | 54.58% | -23.29% |
| fatfursp | 268.29 | 99.88 | 62.77% | 1298.95 | 507.88 | 60.90% | -20.91% |
| kof97 | 268.25 | 124.71 | 53.51% | 1621.38 | 756.65 | 53.33% | -24.69% |
| magdrop3 | 244.75 | 82.67 | 66.22% | 1043.77 | 435.14 | 58.31% | -27.44% |
| mslug | 224.29 | 102.62 | 54.24% | 1155.00 | 517.68 | 55.18% | -36.69% |
| neobombe | 210.83 | 81.92 | 61.15% | 1192.05 | 505.22 | 57.62% | -23.14% |
| neodrift | 237.08 | 100.75 | 57.50% | 1362.25 | 638.49 | 53.13% | -35.51% |
| pbobblen | 189.50 | 83.50 | 55.94% | 879.40 | 397.29 | 54.82% | -26.64% |
| samsho2 | 262.25 | 97.08 | 62.98% | 1264.44 | 554.43 | 56.15% | -17.56% |
| shocktro | 209.50 | 77.42 | 63.05% | 1051.85 | 417.98 | 60.26% | -24.15% |
| sonicwi2 | 194.29 | 75.54 | 61.12% | 804.78 | 334.26 | 58.47% | -36.94% |
| spinmast | 229.92 | 82.50 | 64.12% | 983.22 | 369.81 | 62.39% | -26.92% |
| wjammers | 222.21 | 83.96 | 62.22% | 1085.22 | 458.09 | 57.79% | -33.12% |

Blazing Star had the smallest margin: 4.92 ms under half the reference
median. Individual pairs met 2× in 138 of 140 observations. The two
exceptions count toward the medians. Tails are FBNeo / Rust in µs.

| Route | p95 | p99 | Paired elapsed saving | Pairs ≥2× |
|---|---:|---:|---:|---:|
| blazstar | 242.58 / 163.25 | 275.58 / 200.88 | 49.9–51.2% | 9/10 |
| bstars2 | 249.08 / 149.67 | 275.04 / 201.83 | 53.4–55.8% | 10/10 |
| fatfursp | 284.58 / 158.83 | 296.04 / 208.38 | 54.4–61.1% | 10/10 |
| kof97 | 303.79 / 195.12 | 316.12 / 224.79 | 50.8–53.9% | 10/10 |
| magdrop3 | 284.42 / 159.54 | 295.67 / 220.88 | 56.9–58.9% | 10/10 |
| mslug | 268.25 / 152.71 | 278.25 / 201.17 | 54.7–55.4% | 10/10 |
| neobombe | 232.08 / 143.04 | 253.58 / 197.25 | 56.4–58.1% | 10/10 |
| neodrift | 272.46 / 187.08 | 301.54 / 217.12 | 52.7–53.4% | 10/10 |
| pbobblen | 208.38 / 143.62 | 271.33 / 200.21 | 54.5–55.0% | 10/10 |
| samsho2 | 282.88 / 190.00 | 294.71 / 209.50 | 55.7–57.0% | 10/10 |
| shocktro | 250.25 / 191.54 | 270.00 / 235.83 | 59.9–60.6% | 10/10 |
| sonicwi2 | 214.33 / 152.00 | 257.12 / 201.00 | 44.0–58.8% | 9/10 |
| spinmast | 247.83 / 143.71 | 270.62 / 198.04 | 62.3–62.8% | 10/10 |
| wjammers | 248.17 / 157.54 | 256.46 / 206.29 | 57.6–58.2% | 10/10 |

All frame percentiles shown beat FBNeo. Compared with the earlier
`a3a1522` Rust session, every route and frame median improved, but p95
and p99 rose for bstars2, fatfursp, kof97, pbobblen, spinmast and
wjammers. Only p99 rose for mslug, neobombe and neodrift. The largest
increases were kof97 (+24.25% p95, +23.94% p99). These are separate
sessions, not paired estimates of the effect of an individual change.

## First 2× aggregate campaign

At `a3a1522`, the [PGO release](#profile-guided-release-build) passed
the aggregate threshold and 10 of 14 route thresholds. Same Apple M4 Max,
Rust 1.99.0, FBNeo RTC `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`
and [locks](#measured-export-blake3-and-suite-lock-checksums) as below.
Ten alternating pairs per route (AB/BA five times), full length from
frame one, verification first, no profiler. Independent video, audio, AV
and system replay: 14 matched, 0 differing, 0 blocked (70,712 frames).

| Group | FBNeo ms | Rust ms | Saved | Speedup |
|---|---:|---:|---:|---:|
| All | 16600.09 | 7799.95 | 53.01% | 2.128× |
| Training | 5637.50 | 2880.76 | 48.90% | 1.957× |
| Other | 10962.59 | 4919.18 | 55.13% | 2.229× |

Group totals sum whole-route medians. Frame statistics pool ten trials.
Δ compares Rust route medians against `7b79e91` (different session).
Every median improved, but Metal Slug, Neo Drift Out, Aero Fighters 2
and Windjammers still need more than the current speedup.

| Route | FBNeo µs/frame | Rust µs/frame | Saved | FBNeo ms/route | Rust ms/route | Saved | Δ Rust |
|---|---:|---:|---:|---:|---:|---:|---:|
| blazstar | 219.25 | 104.79 | 52.20% | 1411.29 | 699.42 | 50.44% | -26.23% |
| bstars2 | 230.67 | 104.33 | 54.77% | 1109.94 | 506.81 | 54.34% | -22.34% |
| fatfursp | 273.50 | 105.08 | 61.58% | 1319.45 | 524.48 | 60.25% | -18.32% |
| kof97 | 273.25 | 130.46 | 52.26% | 1650.42 | 782.63 | 52.58% | -22.10% |
| magdrop3 | 246.42 | 91.04 | 63.05% | 1058.73 | 479.87 | 54.67% | -19.98% |
| mslug | 231.29 | 123.25 | 46.71% | 1192.72 | 637.09 | 46.59% | -22.09% |
| neobombe | 214.71 | 83.71 | 61.01% | 1219.77 | 523.46 | 57.08% | -20.37% |
| neodrift | 240.21 | 126.58 | 47.30% | 1383.07 | 761.63 | 44.93% | -23.07% |
| pbobblen | 198.71 | 88.92 | 55.25% | 937.81 | 424.18 | 54.77% | -21.68% |
| samsho2 | 271.08 | 102.04 | 62.36% | 1307.61 | 579.71 | 55.67% | -13.80% |
| shocktro | 215.04 | 85.92 | 60.05% | 1076.33 | 438.38 | 59.27% | -20.45% |
| sonicwi2 | 200.38 | 110.12 | 45.04% | 821.36 | 461.12 | 43.86% | -13.01% |
| spinmast | 234.75 | 86.58 | 63.12% | 1007.76 | 396.11 | 60.69% | -21.73% |
| wjammers | 226.04 | 116.54 | 48.44% | 1103.84 | 585.08 | 47.00% | -14.58% |

Tail cells show FBNeo / Rust in µs. Ranges span observed adjacent pairs,
not confidence intervals. Shock Troopers and Aero Fighters 2 had slow
outliers including paired losses and worse p95 and p99 than both FBNeo
and the previous Rust campaign. Neither was discarded.

| Route | p95 | p99 | Paired savings range | ≥50% |
|---|---:|---:|---:|---:|
| blazstar | 252.96 / 179.21 | 292.54 / 252.96 | 35.6–54.8% | 6/10 |
| bstars2 | 246.75 / 132.21 | 274.96 / 180.08 | 54.1–54.5% | 10/10 |
| fatfursp | 289.62 / 131.17 | 299.92 / 181.29 | 60.1–61.7% | 10/10 |
| kof97 | 308.25 / 157.04 | 319.46 / 181.38 | 52.5–53.2% | 10/10 |
| magdrop3 | 285.83 / 170.38 | 295.88 / 262.54 | 39.1–56.5% | 9/10 |
| mslug | 277.38 / 155.12 | 289.33 / 187.96 | 45.5–47.6% | 0/10 |
| neobombe | 236.54 / 146.83 | 258.17 / 180.96 | 56.8–57.3% | 10/10 |
| neodrift | 276.17 / 190.75 | 307.50 / 213.08 | 44.1–45.6% | 0/10 |
| pbobblen | 240.21 / 136.79 | 291.25 / 189.58 | 52.9–56.0% | 10/10 |
| samsho2 | 296.12 / 193.33 | 347.33 / 224.33 | 53.1–60.5% | 10/10 |
| shocktro | 257.46 / 330.12 | 282.08 / 645.04 | -57.4–62.3% | 8/10 |
| sonicwi2 | 238.04 / 330.67 | 497.12 / 633.46 | -27.0–47.3% | 0/10 |
| spinmast | 248.54 / 141.12 | 275.17 / 181.08 | 59.6–60.8% | 10/10 |
| wjammers | 252.33 / 141.79 | 264.00 / 184.79 | 46.5–47.7% | 0/10 |

Export BLAKE3:

```text
Rust   9b0fbb50cc825a0d62804d7fc92611b4d8cc58b699143c2c07aaf3f48dda929a
FBNeo  aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750
```

## Profile-guided release build

On the authorized host, install the active Rust compiler's
`llvm-tools-preview` component. With the standard local candidate path,
run **`mise run build:pgo`** instead of `mise run build:export` in the
[reproduction steps](#reproduce), then use **`--trials 10`**. Invoke Lab
directly via `sh tools/lab.sh`; `bench:suite` would rebuild the ordinary
export. Do not run other builds or benchmarks during training.

### From the aggregate threshold to individual routes

That campaign used `-Ctarget-cpu=native` for both passes. The script no
longer does: a trial with it was under 1% faster, and without it the
export runs on any CPU of the host architecture. Training on the probe's generated
programs instead of recordings also gained nothing, so a PGO build still
needs the private media. After the aggregate campaign we added
Aero Fighters 2 and Windjammers to the four training routes, bringing the
training set to six. One optimized binary still serves all 14.

- Separate Lab counters on Neo Drift Out showed 226 scheduler slices per
  frame on average. A decoder cache scoped to a single slice reached only
  24 instructions/frame. Keeping one hot backward path across contiguous
  slices within a board run reached 8,160. The key includes ROM slot, PC
  and stack pointer. Only immutable fixed-ROM code and validated RAM
  operands qualify. No loop iterations are dropped. Unexpected control
  flow and slice boundaries resume with the real PC and prefetched word.
- Moving speculative sound to frame start improved the two additional
  routes but caused frequent discarded work on Metal Slug. Predicting
  the last pre-display interaction lets the sound worker start earlier
  without always having to redo its work. The prediction is not guest
  state. Single-step tests cover read-only Z80 loops with absolute jumps,
  and serial comparisons exercise changing command phases.
- Reproduce the CPU counter comparison with
  `mise run profile -- --case neodrift-gameplay --trials 1`. For the
  worker use `mise run profile -- --case mslug-mission1 --trials 1 --sample-sound --repeat 3`.
  These ordinary profile builds are separate from the PGO benchmark.

### Training details

This opt-in build temporarily puts an instrumented export at the local
candidate path. It runs six complete frozen Lab replays, merges their
LLVM counters (excluding build scripts) and builds a single uninstrumented
release export for **all** routes. No guest instructions, game identifiers
or recordings are embedded by the optimizer. The first campaign trained on Metal Slug,
Neo Drift Out, KOF '97 and Blazing Star, the four largest absolute gaps to
2× at `7b79e91`. They overlap the evaluation set. The other ten routes
in that campaign were not used to train LLVM, but were used during engineering. Neither
group is a blind test. The FBNeo binary stays pinned; the comparison is
between these builds, not between languages under identical compiler flags.

Keep the printed private `target/pgo.*` directory for audit: it holds the
raw counters, merged profile and training reports. Remove that specific
directory when its evidence is no longer needed. The script attempts to
restore an ordinary build on failure; after interruption explicitly run
`mise run build:export` before measuring an ordinary release.

### Why cache dense sprite passes?

The baseline Lab profiles used three timing trials and four independent
sampling passes. Ranking frames by median SDK step time across trials,
the slowest 1% on Metal Slug averaged 35,851 sprite rows versus 5,890
overall. On Neo Drift Out it was 42,858 versus 6,982. Many startup
strips compress hundreds of vertical samples to narrow columns, repeatedly
drawing the same image. A full pass with at least 64 vertically zoomed
visible strips over a uniform clear can reuse its pre-text pixels when
the layout, graphics identity, tile words, palette, background and low
animation bits match. Layout resolution still updates chain latches.
Raster slices never use the frame cache. Render counters count executed
work, not rows avoided by cache hits.

## Ten-pair release campaign

At `7b79e91`, Rust used **41.81% less elapsed time** (9,798.49 vs
16,839.94 ms summed route medians, 1.72× throughput). The smallest
saving was 30.28% on Metal Slug. All 14 routes beat FBNeo on both
medians and improved on the previous Rust whole-route medians.

Reproduce with the [commands below](#reproduce) using **`--trials 10`**
instead of five. Same Apple M4 Max, Rust 1.99.0, FBNeo RTC revision
`88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`, verification clock and
[14 suite locks](#measured-export-blake3-and-suite-lock-checksums).
Each side ran 707,120 measured steps, alternating AB/BA five times per
route with verification first and no pre-roll or attached profiler.
Replay checked each final frame on video, audio, AV metadata and system
RAM: 14 matched, 0 differing, 0 blocked across 70,712 steps. This is
diagnostic coverage, not a claim about unmeasured games or other hosts.

The frame median and tail percentiles are Lab's aggregate statistics
across all measured frames. Route times are medians of the ten whole
trials per side (average of the middle two elapsed times). Savings are
`100 × (1 − Rust / FBNeo)` before rounding. The last column compares
Rust elapsed time with the preceding five-pair campaign at `a2be254`;
positive means slower. This cross-run comparison includes host variation.

| Route | FBNeo µs/frame | Rust µs/frame | Saved | FBNeo ms/route | Rust ms/route | Saved | Δ Rust |
|---|---:|---:|---:|---:|---:|---:|---:|
| blazstar | 219.58 | 134.88 | 38.58% | 1406.04 | 948.06 | 32.57% | -20.57% |
| bstars2 | 233.75 | 130.25 | 44.28% | 1125.80 | 652.62 | 42.03% | -21.39% |
| fatfursp | 276.33 | 121.58 | 56.00% | 1337.73 | 642.15 | 52.00% | -16.40% |
| kof97 | 277.21 | 159.12 | 42.60% | 1675.12 | 1004.68 | 40.02% | -15.19% |
| magdrop3 | 249.46 | 105.29 | 57.79% | 1074.06 | 599.69 | 44.17% | -17.12% |
| mslug | 228.58 | 154.00 | 32.63% | 1172.88 | 817.70 | 30.28% | -14.33% |
| neobombe | 225.88 | 106.33 | 52.92% | 1338.87 | 657.37 | 50.90% | -18.08% |
| neodrift | 255.46 | 166.62 | 34.77% | 1436.28 | 990.02 | 31.07% | -26.76% |
| pbobblen | 194.50 | 108.50 | 44.22% | 896.25 | 541.58 | 39.57% | -23.31% |
| samsho2 | 271.75 | 120.38 | 55.70% | 1307.54 | 672.51 | 48.57% | -18.25% |
| shocktro | 217.79 | 100.25 | 53.97% | 1091.28 | 551.04 | 49.51% | -20.27% |
| sonicwi2 | 201.79 | 116.75 | 42.14% | 834.81 | 530.10 | 36.50% | -1.03% |
| spinmast | 238.54 | 105.42 | 55.81% | 1025.53 | 506.06 | 50.65% | -16.47% |
| wjammers | 228.42 | 129.25 | 43.41% | 1117.75 | 684.92 | 38.72% | -9.37% |

### Tail latency and variation

Each percentile cell is **FBNeo / Rust in µs**. The range is the minimum
and maximum whole-route saving across adjacent reference/candidate pairs,
not a confidence interval. The last column counts pairs saving at least
25%. All 140 pairs favored Rust, but individual pairs missed 25% on five
routes. The goal uses route medians, not the best or worst pair.

| Route | p95 | p99 | Paired savings range | ≥25% |
|---|---:|---:|---:|---:|
| blazstar | 253.12 / 249.71 | 295.83 / 474.12 | 22.9–40.0% | 8/10 |
| bstars2 | 251.25 / 168.25 | 280.38 / 457.00 | 41.8–42.6% | 10/10 |
| fatfursp | 291.46 / 166.42 | 302.00 / 453.04 | 51.8–52.4% | 10/10 |
| kof97 | 314.00 / 201.21 | 333.29 / 428.17 | 39.7–43.0% | 10/10 |
| magdrop3 | 289.71 / 210.67 | 301.38 / 436.46 | 21.9–44.3% | 9/10 |
| mslug | 273.67 / 195.96 | 286.38 / 464.21 | 29.5–33.9% | 10/10 |
| neobombe | 285.46 / 365.79 | 731.08 / 574.96 | 13.3–61.2% | 9/10 |
| neodrift | 318.38 / 277.79 | 358.83 / 508.71 | 9.6–32.8% | 8/10 |
| pbobblen | 220.79 / 167.38 | 277.38 / 460.71 | 38.7–41.7% | 10/10 |
| samsho2 | 301.04 / 204.92 | 345.79 / 464.92 | 19.3–49.7% | 9/10 |
| shocktro | 259.54 / 204.58 | 279.54 / 447.38 | 31.4–50.9% | 10/10 |
| sonicwi2 | 223.12 / 180.54 | 264.62 / 460.33 | 34.8–37.6% | 10/10 |
| spinmast | 255.17 / 175.12 | 281.92 / 467.58 | 48.8–51.3% | 10/10 |
| wjammers | 255.58 / 177.88 | 268.21 / 435.00 | 38.3–41.2% | 10/10 |

Rust lost to FBNeo at p99 on 13 routes and at p95 on Neo Bomberman.
Against the prior Rust campaign, p95 rose on Neo Bomberman and p99
rose on Neo Bomberman and Neo Drift Out. These results do not establish
a tail-latency advantage. The next investigation should isolate slow
windows from host scheduling effects before assigning causes.

Measured export BLAKE3:

```text
Rust   f5a96f688d600251b5817e1169f420f343560fce956ee188e48d9a62d98c0a8e
FBNeo  aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750
```

### Profile evidence and implementation

The starting [Lab profiles](mvs-profiling.md) on `f3223cf` used three
timing passes, separate counting and four sampled repetitions per route.
For example, on Neo Drift Out, 1,340 of 4,598 SDK-thread leaf samples
were in 68000 execute, 854 in run_slice and 929 in draw_to. After grouping
the decoder, the execute work is inlined into run_slice, so comparing
the two symbol names individually would be misleading.

- Group the checked 68000 decoder by the high nibble, inline through
  dispatch, and keep uncommon memory regions out of aligned cartridge
  and work-RAM word transfers. A 512 KiB P1 is zero-padded to 1 MiB.
- Reuse the list of visible sprite strips when the width, bank count,
  incoming latches and all control words match. Apply the outgoing
  latches even on a hit. Keep palette, animation, tile words and the
  vertical sampling calculation live at each raster boundary.
- The new worker-only profile on Neo Drift Out attributed 218 of 948
  samples to Z80 step and 137 to FM operator routing. Inline routing and
  fold short read-only Z80 loops only when the CPU returns to identical
  state apart from time and refresh. Advance both up to the earlier of
  the next YM deadline and the requested synchronization point, keeping
  partial iterations and timer overshoot on the normal path. Back off
  after non-polling instructions to limit overhead on active sound drivers.

```sh
# From the private setup, on the starting revision for the SDK profiles:
for id in neodrift-gameplay blazstar-gameplay mslug-mission1; do
  out="target/profiles/g7-$id"
  mise run profile -- --case "$id" --trials 3 --sample --repeat 4 --output "$out"
  mise run lab -- profile opportunities --input "$out/capture.json"
done
# On the optimized revision to inspect the worker after the changes:
mise run profile -- --case neodrift-gameplay --sample-sound --trials 1 --repeat 3
```

Worker sampling was added before optimizing the sound CPU. The initial
worker sample counts above describe that intermediate build. Worker jobs
overlap the main thread and cannot be added to SDK step times.

## Compare polling and arithmetic specialization

At `a2be254`, Rust took less time than pinned FBNeo on **14/14 routes**
by both medians. Summing whole-route medians gives 11,925.89 ms for Rust
versus 16,354.75 ms for FBNeo (27.08% less time). Neo Drift Out was
the closest: Rust won three of five pairs on elapsed time. Its 1.42%
median advantage is small relative to the trial spread, not a guarantee
on another run or host. This covers frozen diagnostics, not all games,
frames, or hardware.

| Route | FBNeo µs/frame | Rust µs/frame | Saved | FBNeo ms/route | Rust ms/route | Saved |
|---|---:|---:|---:|---:|---:|---:|
| blazstar | 213.92 | 168.79 | 21.09% | 1368.51 | 1193.61 | 12.78% |
| bstars2 | 228.25 | 166.00 | 27.27% | 1097.61 | 830.17 | 24.37% |
| fatfursp | 269.21 | 145.21 | 46.06% | 1301.80 | 768.09 | 41.00% |
| kof97 | 269.29 | 193.88 | 28.01% | 1627.97 | 1184.64 | 27.23% |
| magdrop3 | 243.25 | 132.12 | 45.68% | 1048.55 | 723.58 | 30.99% |
| mslug | 222.71 | 177.62 | 20.24% | 1143.75 | 954.53 | 16.54% |
| neobombe | 212.08 | 128.88 | 39.23% | 1202.08 | 802.47 | 33.24% |
| neodrift | 239.00 | 232.96 | 2.53% | 1371.22 | 1351.71 | 1.42% |
| pbobblen | 190.00 | 143.12 | 24.67% | 884.65 | 706.20 | 20.17% |
| samsho2 | 265.79 | 147.29 | 44.58% | 1286.62 | 822.60 | 36.07% |
| shocktro | 210.29 | 120.79 | 42.56% | 1055.44 | 691.14 | 34.52% |
| sonicwi2 | 196.83 | 118.21 | 39.95% | 817.79 | 535.63 | 34.50% |
| spinmast | 230.12 | 125.62 | 45.41% | 982.92 | 605.83 | 38.36% |
| wjammers | 234.88 | 135.25 | 42.42% | 1165.84 | 755.70 | 35.18% |

Use the [reproduction commands](#reproduce) below at `a2be254` on the
same Apple M4 Max and Rust toolchain. Each row uses the Lab aggregate
frame median and the median of five whole-trial `stats.elapsed_ns`
values per side, converted to µs and ms respectively. Savings are
`100 × (1 − Rust / FBNeo)` before rounding. The [suite locks](#measured-export-blake3-and-suite-lock-checksums)
and reference revision below are unchanged. All 70,712 frames matched
video, audio, AV metadata and system RAM (14 passed, 0 failed, 0 blocked).

Measured export BLAKE3:

```text
Rust   47fb4d6c97822a3a33dbcf4da5769d5a59ca60a185876049ca1b276f9b79427a
FBNeo  aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750
```

### Selecting the changes

On the previous revision (`6660b0b`), capture both entire routes:

```sh
for game in spinmast neodrift; do
  out="target/profiles/all6-$game"
  mise run profile -- --case "$game-gameplay" --trials 3 --sample --repeat 3 --output "$out"
  mise run lab -- profile opportunities --input "$out/capture.json"
done
```

Spin Master averaged 4,361 compare/EOR and 5,399 branch selections per
frame. A diagnostic probe confirmed repeated CMP.W and BEQ. The shared
68000 now skips only complete iterations with stable reads, unchanged
flags and verified prefetch. Neo Drift Out averaged 16,533 dispatches
per frame. The binary, immediate, arithmetic and binary writeback helpers
accounted for 327 of 3,092 leaf samples. Inlining these helpers lets
the compiler specialize the operation without inlining the whole decoder.
The table measures the combined changes, not isolated contributions.

## Earlier campaign: displaced polling and sprite rows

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
