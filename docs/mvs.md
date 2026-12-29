# Neo Geo MVS cartridge and boot evidence

## Cartridge coverage

The pinned arcade DAT joined to the game list has **675 non-BIOS drivers**
labeled `Neo Geo MVS`. Count each short name once, including clones.

| MVS drivers | Total | Catalogued | Missing |
| --- | ---: | ---: | ---: |
| Parents | 245 | 175 | 70 |
| Clones | 430 | 123 | 307 |
| Total | 675 | 298 | 377 |

The 305 layouts in the Rust table include five AES-labeled clones and two
homebrew games labeled only `Neo Geo`. Do not count those as MVS drivers or
infer AES support. The label is a reproducible
inventory filter, not an electrical compatibility test. Review ambiguous
registrations in `d_neogeo.cpp` against their actual hardware before changing
the scope. The BIOS is a dependency, not a game.

Fourteen catalogued MVS drivers have [frozen gameplay evidence](lab-diagnostics.md).
The other 284 have no such evidence. Match every socket by size and CRC,
not just the first program chip. Clones require self-contained ZIPs.
The generator covers FBNeo's official sets on the boards, controls and
encryption listed below, plus 67 homebrew games, prototypes, hacks and
bootlegs that were compared one at a time. Others are not registered.
`kizuna4p` has the same chips as `kizuna`, so it isn't listed apart. With
`retroflux_ng_panel=ftc1b` and `retroflux_ng_bios=mv1c-asia` it matched the pin
in picture, sound and system RAM for 7,200 frames, with two players pressing. [Multi-slot cabinets](mvs-slots.md) reuse the same cartridge
identities and do not increase the coverage count.

To reproduce, set `FBNEO_REPO` to a checkout of the [pinned source](reference.md).
No game files or firmware are required.

```sh
python3 -B -m unittest discover -s tools -p 'test_mvs_*.py'
python3 -B tools/mvs_inventory.py --source "$FBNEO_REPO"
python3 -B tools/mvs_catalog.py --source "$FBNEO_REPO" | cmp - src/catalog/sets.rs
```

## Cartridge hardware

| Hardware | Where |
| --- | --- |
| Program placement: linear, exchanged halves, two chips interleaved by word or byte, replacement chips, SMA | `src/mvs.rs` |
| Encrypted sprites and text (CMC42, CMC50), sound program (CMC50) and samples (PCM2) | `src/mvs/cipher.rs` |
| Prototype sprites, one bit plane to a chip | `src/mvs/cipher.rs` |
| One-game JAMMA boards: `ms5pcb`, `svcpcb`, `svcpcba` | `src/mvs.rs`, `src/mvs/cipher.rs` |
| Encrypted programs: KOF '98, SMA and PVC boards, PCM2 block order | `src/mvs/cipher.rs` |
| Devices in the banked window: link port, Fatal Fury 2, KOF '98, Metal Slug X, SMA, PVC | `src/mvs/protection.rs` |
| Paddle, trackball, mahjong and gambling controls | [cabinet wiring](mvs-cabinet.md) |

Riding Hero's link port behaves as it does with no second cabinet, as in the
pin. The Irritating Maze carries its own system ROM, which runs instead of
the chosen BIOS unless that is a Universe BIOS.

The JAMMA boards always run their own system ROM, with its switches set to
Asia/Europe. They have no memory card and can't share a cabinet. `dragonsh`
has a sample chip that was never dumped, so it plays without those samples,
as it does in the pin.

### Boot comparison

We ran 294 of these sets beside an FBNeo build of the pin for 2,400 frames of
generated input, comparing picture, sound and system RAM on every frame. In
the same setup 289 matched. The other five need a different one:

- `ironclad` and `ironclado`: FBNeo gives this prototype a US two-slot board
  by default. With the same board and BIOS both match.
- `ms5pcb`, `svcpcb` and `svcpcba`: FBNeo's frontend puts coin and Select on
  one button. With both pressed together, picture and sound match for 7,200
  frames. FBNeo exposes no system RAM for them, so that wasn't compared.

This shows that a game boots and runs its opening alike, not that it can be
finished. A few sets show little in that time: `lhcdb`, `neo2500` and
`zintrckb` draw fewer than 40 different pictures. Nine sets have not been
run, because their ROMs were not available: `2020bbh`, `burningfh`,
`kof2001h`, `kof96a`, `kof96h`, `lastbladh`, `roboarmya`, `samsh3bs` and
`ss5spfd`. `neotet` and `neothndr` matched in an earlier run.

## Power-on contract

Match the pinned software FBNeo core, including its quirks, from cold boot
through a reviewed event. Follow [port verification](https://github.com/nchapman/retroflux/blob/b849c518b06e27063c3b895ec0eb8c48230013de/docs/port-verification.md).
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
frame. A host reset clears work RAM and advances one hidden interval, which
sees the contacts of the last visible frame because the host isn't polled.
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

The [frozen routes](lab-diagnostics.md) exercise standard MVS program banking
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
- **Suite:** `mvs-pilot-04` is a private diagnostic, not part of the
  [`mvs-v1` acceptance suite](../suites/gameplay/acceptance/review.md). Mission 1, bridge contact and respawn verified. [Setup, generation, review and replay](../suites/gameplay/README.md).
  Reuse an approved lock if supplied; never regenerate a missing asset.
- **Oracle and gap:** reference self-run: 1 matched, 0 differing, 0 blocked
  through frame 5,120 (video, audio, AV timing/geometry and system RAM).
  Rust export: also 1 matched, 0 differing, 0 blocked on the same channels.
- **Integration:** [Cross-restore](../suites/gameplay/README.md#mvs-lifecycle-probe)
  matched an uninterrupted machine through both pilots, including separate
  disk-backed SRAM. Reset matched FBNeo and both Rust adapters through a
  second full replay. Invalid snapshots are rejected. Never compare opaque
  states between emulators. See [timing results](../suites/gameplay/README.md#mvs-gameplay-timing).
- **Next test:** reuse the fourteen frozen MVS routes for
  regression checks. The model did not defeat an enemy and
  advance past the bridge crate; that coverage remains open.
