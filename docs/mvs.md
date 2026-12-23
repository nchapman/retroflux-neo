# Neo Geo MVS cartridge and boot evidence

## Cartridge coverage

The pinned arcade DAT joined to the game list has **675 non-BIOS drivers**
labeled `Neo Geo MVS`. Count each short name once, including clones.

| MVS drivers | Total | Catalogued | Missing |
| --- | ---: | ---: | ---: |
| Parents | 245 | 96 | 149 |
| Clones | 430 | 30 | 400 |
| Total | 675 | 126 | 549 |

The 130 layouts in the Rust table include four AES-labeled clones. Do not
count those as MVS drivers or infer AES support. The label is a reproducible
inventory filter, not an electrical compatibility test. Review ambiguous
registrations in `d_neogeo.cpp` against their actual hardware before changing
the scope. The BIOS is a dependency, not a game.

Five catalogued MVS drivers have [frozen gameplay evidence](lab-diagnostics.md).
The other 121 have no such evidence. Match every socket by size and CRC,
not just the first program chip. Clones require self-contained ZIPs.
The generator covers standard two-player wiring and linear or P1 half-exchange
placement. It excludes layouts such as separate Delta-T ROMs.

To reproduce, set `FBNEO_REPO` to a checkout of the [pinned source](reference.md).
No game files or firmware are required.

```sh
python3 -B tools/test_mvs_catalog.py
python3 -B tools/mvs_catalog.py --source "$FBNEO_REPO" | cmp - src/catalog/sets.rs
mkdir -p target
python3 -B tools/arcade_inventory.py --source "$FBNEO_REPO" --json > target/inventory.json
python3 - <<'PY'
from collections import Counter
import json
with open("target/inventory.json") as report:
    entries = json.load(report)["entries"]
print(Counter((row["kind"], row["rust_catalog"]) for row in entries
              if row["family"] == "Neo Geo MVS" and row["kind"] != "bios"))
PY
```

## Power-on contract

Match the pinned software FBNeo core, including its quirks, from cold boot
through a reviewed event. Follow [port verification](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/docs/port-verification.md).
The SDK and libretro export share the MVS machine. No content selects a
generated board self-test. Unsupported cartridges fail rather than falling
back to that test.

## MVS reset probe

With authorized files from the [two pilots](../suites/gameplay/README.md),
run once for each parent. Use the reviewed parent and firmware hashes;
member CRC checks identify a layout, not a trusted archive.

```sh
mise exec -- cargo run --locked --release --features diagnostics --example mvs_reset -- "$PARENT" "$BIOS"
```

The diagnostic validates the complete parent and the three required board
members, assembles the 68000 program and checks reset SSP, PC and first fetch.
Both private parents reached the Europe/Asia v6 BIOS entry. It does **not**
execute that instruction, render a frame or run through the SDK adapters.
The separate `mvs::Boot::verification` diagnostic consumes that bus and
executes the BIOS. No game data is written.

The [first CPU comparisons](cpu-traces.md) show that the guest CPUs
cannot be dropped in unchanged. The diagnostic now uses an arcade-specific
68000 fork with its own tests. It clocks 264 lines at 768 cycles per line,
models work and backup RAM, input wires, palette and video ports, IRQs,
the watchdog deadline and the ticking verification calendar. Watchdog
expiry restarts the devices without clearing work RAM or consuming a hidden
frame. A host reset clears work RAM and advances one hidden interval.
It renders the standard fixed and sprite layers in XRGB8888
and synthesizes YM2610 audio. The 4 MHz Z80 runs M1, including bank changes,
NMI, timers, ADPCM end flags and IRQ delivery.

For a focused offline check, replayed every recorded input of each frozen
pilot against the trusted reference with fresh directories. In a separate
process, advanced Rust from cold boot with those same P1 inputs. Compared
the complete 65,536-byte system RAM after each step, without injection of
any reference bytes into the guest:

| Pilot | Steps | RAM mismatches | 68000 PC/clock mismatches | Z80 PC/clock mismatches |
| --- | ---: | ---: | ---: | ---: |
| Metal Slug | 5,120 | 0 | 0 | 0 |
| Puzzle Bobble | 4,608 | 0 | 0 | 0 |

The CPU positions are an additional diagnostic using a separate local
relink of the same build objects with a read-only clock and PC observer.
Compared RAM and video against the pinned binary itself. A private harness
compared BLAKE3 of Lab's canonical video (width, height, presentation count
and RGBA) at every step. It modeled FBNeo's startup buffer reallocation as
an empty first presentation, then converted the board raster on each step:
zero differences for Metal Slug (304×224) and Puzzle Bobble (320×224).
The same diagnostic matched BLAKE3 of all 811 signed stereo pairs per
step against the pinned binary: zero PCM differences on either route.
ADPCM completion and timer ordering both mattered. With synthesis but
premature timer delivery, the first PCM differences were Metal Slug 2,673
and Puzzle Bobble 906. Dispatching the timer after the crossing I/O
instruction, then reloading from its completion, resolved both.
Separately, [Lab compared the export](../suites/gameplay/README.md#rust-candidate-replay)
including delivery and AV metadata. Use the verification option only for
the patched build; regular loads sample host UTC at startup.

## Additional parent layouts

The [five routes](lab-diagnostics.md) exercise standard MVS program banking
and multi-socket assembly. MVS saves the active bank in former
zero padding. The first Blazing Star run stopped at step 262 on watchdog
expiry; replay now continues through step 6,384. The board test covers
the strict eight-frame threshold and distinguishes host reset from an
internal restart.

## Metal Slug pilot handoff

- **This pilot only:** Neo Geo MVS, one slot, P1 digital, Metal Slug parent. Exclude
  AES, CD, other boards, clones, other regions, UniBIOS, linked/multi-slot
  cabinets, unusual peripherals, multiplayer, cheats and ROM patches. Port
  maintainer reviews scope and pin changes; independent replay reviewer pending.
- **Reference:** libretro/FBNeo `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`
  plus the [published calendar patch](reference.md#private-verification-build).
  [Source map and license constraints](reference.md). [Private build pin](../retroflux.toml)
  for macOS arm64 only; no redistribution.
- **Start:** Europe/Asia v6 MVS BIOS, clean storage, card disabled, default
  DIPs, Classic P1, P2 idle. [Preset](../suites/gameplay/presets/mvs.json)
  requests normal CPU speed, native refresh, no fixed skip, 48 kHz audio.
  In verification only, start the RTC at 2018-06-01 00:00:00 (Friday),
  then tick from emulated cycles. No initial save state. Confirm the BIOS
  selection and resolved settings before acceptance.
- **Step:** frame 0 is loaded, before input. One Lab step is one `retro_run`.
  Track the input latch, 12 MHz 68000 cycles and synchronized 4 MHz Z80,
  raster/vblank IRQs, sprite/fix output and YM2610 drain. `NeoFrame` budgets
  from 15625 / 264 Hz and carries CPU excess cycles into the next frame.
  Check actual presentation (driver declares 304×224, 4:3), duplicates and
  stereo sample counts. The wrapper rounds an audio segment per step and
  reports its rate using the core's centi-Hz timing, not necessarily 48000.
- **Suite:** `mvs-pilot-04` is a private diagnostic, not the proposed
  `mvs-v1` acceptance suite. Mission 1, bridge contact and respawn verified. [Setup, generation, review and replay](../suites/gameplay/README.md).
  Reuse an approved lock if supplied; never regenerate a missing asset.
- **Oracle and gap:** reference self-run: 1 matched, 0 differing, 0 blocked
  through frame 5,120 (video, audio, AV timing/geometry and system RAM).
  Rust export: also 1 matched, 0 differing, 0 blocked on the same channels.
- **Integration:** [Cross-restore](../suites/gameplay/README.md#mvs-lifecycle-probe)
  matched an uninterrupted machine through both pilots, including separate
  disk-backed SRAM. Reset matched FBNeo and both Rust adapters through a
  second full replay. Invalid snapshots are rejected. Never compare opaque
  states between emulators. See [timing results](../suites/gameplay/README.md#mvs-gameplay-timing).
- **Next test:** reuse the five frozen MVS routes for
  regression checks. The model did not defeat an enemy and
  advance past the bridge crate; that coverage remains open.
