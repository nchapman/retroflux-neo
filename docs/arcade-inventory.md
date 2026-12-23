# Arcade driver inventory

> Historical arcade work. For current scope and coverage see [Neo Geo MVS](mvs.md#cartridge-coverage).

The [pinned FBNeo source](reference.md) contains **9,237 non-BIOS arcade
drivers**: 2,914 parents and 6,323 clones. Count each short name separately,
including the 82 drivers with upstream status `preliminary`. Another 32 BIOS
entries bring the Arcade-only DAT total to 9,269. A BIOS isn't a playable
title and doesn't count toward the driver target.

## Reproduce

From the project root, set `FBNEO_REPO` to a local FBNeo Git checkout.
Use Python 3 and Git; no core, network, game archives or firmware required.

```sh
python3 -B tools/test_arcade_inventory.py
python3 -B tools/arcade_inventory.py --source "$FBNEO_REPO"
mkdir -p target
python3 -B tools/arcade_inventory.py --source "$FBNEO_REPO" --json > target/arcade-inventory.json
```

The first inventory command prints counts. `--json` adds the driver rows,
family totals and provenance. Keep the generated report local. The tool
checks HEAD against `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab` and reads
`dats/FinalBurn Neo (ClrMame Pro XML, Arcade only).dat` and `gamelist.txt`
and the referenced `src/burn/drv/` files from that **commit**, ignoring
worktree edits. The DAT alone defines the
universe; the all-platform game list only supplies `hardware` by short name.
Rust inputs come from the current project tree, including uncommitted edits.
Record its revision and any changes when comparing reports.

## Reading coverage

`entries` is sorted by `name`. `family` is the upstream hardware label
(259 distinct labels here), not an inferred board implementation. Some labels
such as `Miscellaneous` are broad; use `sourcefile` to narrow the work.
Missing labels would be `null` and grouped under `(unknown)`. `families`
counts rows by `rust_catalog` within each label; omitted counts are zero.

- `catalogued`: Rust declares the exact ID and a program member whose byte
  size and CRC occur together in that DAT entry. `program_member` records
  this evidence. This measures **catalog implementation only**. The DAT
  doesn't validate member role, the complete layout, loader dispatch, boot,
  gameplay or parity. `upstream_status` describes FBNeo, not Rust.
- `missing`: no such catalog row was supplied. A parent, common member,
  family match, diagnostic or reference recording never covers a clone.
- `dependency`: BIOS entry, not a claim about Rust firmware support.

Follow `cloneof` for ancestry and `romof` for ROM dependencies (including
through a parent to a BIOS). These are direct DAT edges, not instructions to
load archives. `sampleof` references sample sets; targets absent from the
DAT appear in `external_sample_sets`. The pin has 6,841 `romof` and 254
`sampleof` edges. Counts overlap, not additional drivers. `samples` and
`disks` count child declarations. Absent edges are `null`.

## Board registrations and dependencies

Each JSON row includes the DAT `video` attributes and ordered `media` lists:
179,025 ROM declarations (1,402 marked `nodump`), 35 disks and 2,320 sample
declarations. These are declarations, not unique files or proof of possession.
`merge`, CRC, size and disk SHA-1 are retained when supplied.

At this pin all 9,269 entries resolve to a `registration` across 665 source
files. Match literal `BurnDriver` records by source file, short name and
BIOS flag, using the field order in `src/burn/burnint.h`. For example, the
`neogeo` BIOS and multi-slot system share a name but only one declares
`BDF_BOARDROM`. The scanner is not a C++ preprocessor. Identical callback
records coalesce; conflicting records fail. Check `unresolved_registrations`
for skipped layouts. Hardware is the literal flags expression (146 distinct
expressions), not a unique PCB identifier.

Counting distinct `(sourcefile, non-NULL callback)` pairs for games gives
3,668 init, 797 frame, 714 scan, 1,958 input and 2,815 DIP references. The
same shared function may appear in several translation units. These are
entry points for tracing board variants, not a transitive inventory of CPU,
sound, video or peripheral implementations. None implies Rust support.

## Reconciliation at the current catalog boundary

There are **237 catalogued** drivers (130 MVS, 46 CPS-1, 61 fixed-ROM Namco
maze boards), leaving **9,000 missing**. Only five MVS and five CPS-1
drivers have exact reviewed gameplay replay here. The other **227** lack
that evidence, including every Namco set. The [synthetic Namco trace](reference.md#standard-namco-maze-hardware)
is a device check. CPS-2 and CPS-3 device diagnostics are not host loaders
and do not count as catalog coverage.

- `variants` partitions registered **game** IDs by source file, hardware
  expression, player count, input and DIP tables, and the init, exit, frame,
  redraw and scan callbacks. Of 4,597 groups, 4,576 have no catalog entry.
  Check each group's `drivers` and `coverage` rather than extrapolating from
  a sibling. These are registration signatures, not proven equivalent boards:
  loaders and callbacks may branch on media, flags or driver identity.
- `romof_chain` and `sampleof_chain` follow each respective DAT link to its
  terminal dependency, nearest first. Cycles are errors. 1,428 games reach
  a BIOS via ROM links. Neither clone ancestry nor a BIOS makes its consumer
  supported.
- `include_graph` maps paths in the pinned tree to direct `includes` and
  `unresolved` tokens. `driver_includes[sourcefile]` lists each translation
  unit's transitive, deduplicated includes. The scanner follows literal
  directives, searching the including directory first for quotes, then
  the common libretro include directories in `Makefile.common`. It never
  runs make or reads system headers. Counting the driver files themselves,
  975 files have 3,805 resolved edges and 95 unresolved file/token pairs
  (including standard headers and conditional `"i8080.h"` in `d_phoenix.cpp`).
  Conditional branches are combined. For example, `d_pacman.cpp` includes
  both the Namco WSG and AY8910 headers, but the standard map uses only
  the former. This is a source dependency index, **not** a linked object
  graph, proof of device execution, or a complete runtime dependency audit.

## Fixed-ROM Namco boards

Of 154 game registrations in `pre90s/d_pacman.cpp`, the catalog includes
45 standard layouts, four with an independent upper program window and
12 with fixed daughterboard ROMs and no sound gate. It excludes 88 other
initializers and five other input or media layouts. The original banked
`mspacman` is **not** the fixed-ROM `mspacmab` configuration.

```sh
python3 -B tools/pac_catalog.py --source "$FBNEO_REPO" | cmp - src/pac/sets.rs
```

The generator checks literal socket descriptors against DAT order, names,
sizes and CRCs and maps DIP defaults through the input table. Runtime
matching uses unordered socket identities. Only the declared timing PROM
and, where present, unused PAL may be omitted. Neither file contributes
to program, graphics or sound data.

## Standard CPS-1 revisions

`src/cps/catalog.rs` supplies the five baseline layouts. The generated
`src/cps/variants.rs` adds regional and board revisions with the same
graphics mappers, standard program loading, supported cabinets and matching
default DIP settings. Reproduce with the pinned checkout and Rust formatter:

```sh
python3 -B tools/test_cps1_catalog.py
python3 -B tools/cps1_catalog.py --source "$FBNEO_REPO" | cmp - src/cps/variants.rs
```

Matching uses the complete self-contained ZIP, not a shared first program
lane or the archive name. Only listed optional PLDs may be absent.
`sf2jla` and `sf2j17` have identical required socket identities, order and
board wiring at this pin. The loader uses one canonical ID, `sf2j17`; the
inventory still counts `sf2jla` as missing, not as an independently
demonstrated driver. None of the added revisions has a reviewed replay.

## Standard MVS cartridges

The Rust loader recognizes 96 parents and 34 clones (including four labeled AES) with standard cartridge
wiring. It matches **every** socket by size and CRC, regardless of filename
or order. A clone requires its own self-contained ZIP, not a split archive.
Three pairs share a first program chip, so that chip alone cannot select a
set. Five MVS cartridges have [replay evidence](../suites/gameplay/diagnostics/frozen.md#rust-candidate-results);
the other 125 are catalogued, not boot-verified.

Reproduce the checked-in socket metadata without private inputs:

```sh
python3 -B tools/test_mvs_catalog.py
python3 -B tools/mvs_catalog.py --source "$FBNEO_REPO" | cmp - src/catalog/sets.rs
```

The generator joins literal socket roles to the ordered DAT and requires
the standard two-player controls, MVS DIP table, board callbacks and linear
or P1 half-exchange wiring. It skips other layouts, including separate
Delta-T ROMs. The generated Rust table is data only; no upstream checkout
is needed to build or run the emulator.

## Catalog input contract

By default the tool reads literal `SETS` in `src/catalog/sets.rs` (MVS program's
first member), `src/cps/{catalog,variants}.rs` (CPS-1 first high lane, size from
`pair`) and `src/pac/sets.rs` (first program socket, size from `small`,
`large` or `huge`). These are narrow text adapters, not a Rust evaluator. If syntax
changes or new boards land, use `--catalog target/catalog.tsv` to **replace
all three** adapters with a complete export from the active Rust catalogs.

Supply UTF-8, one row per driver, no header or comments: exact DAT short
name, decimal byte size of the identifying program member, eight hex CRC32
digits without `0x`, separated by literal tabs. For example, to exercise
the format with just one row:

```sh
printf 'mslug\t2097152\t08d8daa5\n' > target/catalog.tsv
python3 -B tools/arcade_inventory.py --source "$FBNEO_REPO" --catalog target/catalog.tsv --json > target/subset.json
```

`catalog_source` distinguishes `rust` and `tsv`. A subset marks every omitted
driver missing; completeness and Rust provenance of external exports are the
producer's responsibility. Duplicate IDs, unknown or BIOS catalog IDs,
mismatched identities and dangling parent/ROM references fail the run.
