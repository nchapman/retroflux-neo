# Arcade driver inventory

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
from that **commit**, ignoring worktree edits. The DAT alone defines the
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

## Catalog input contract

By default the tool reads literal `SETS` in `src/catalog.rs` (MVS program's
first member) and `src/cps/catalog.rs` (CPS-1 first high lane, size from
`pair`). These are narrow text adapters, not a Rust evaluator. If syntax
changes or new boards land, use `--catalog target/catalog.tsv` to **replace
both** adapters with a complete export from the active Rust catalogs.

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
