# Retroflux Neo — FBNeo arcade port

The project covers FBNeo arcade boards, including Neo Geo, Capcom CPS,
Sega, Konami, Cave and Toaplan. Organize coverage by hardware family and
driver variant, not by title count. Keep firmware, memory maps, controller
layouts and clock policies specific to the hardware that needs them.

See the [proposed architecture](docs/architecture.md) for machine boundaries,
CPU reuse decisions and implementation gates across the first families.

## First experiment: Neo Geo MVS

Match the pinned software FBNeo core, including its quirks, from cold boot
through a reviewed event. Follow [port verification](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/docs/port-verification.md).
The SDK and libretro export share the MVS machine. No content selects a
generated board self-test. Unsupported cartridges fail rather than falling
back to that test.

### MVS reset probe

With authorized files from the [two pilots](suites/gameplay/README.md),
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

The [first CPU comparisons](docs/cpu-traces.md) show that the guest CPUs
cannot be dropped in unchanged. The diagnostic now uses an arcade-specific
68000 fork with its own tests. It clocks 264 lines at 768 cycles per line,
models work and backup RAM, input wires, palette and video ports, IRQs,
the watchdog deadline and the ticking verification calendar. It stops on
watchdog expiry rather than pretending to reset. It renders the standard fixed and sprite layers in XRGB8888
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
Separately, [Lab compared the export](suites/gameplay/README.md#rust-candidate-replay)
including delivery and AV metadata. Use the verification option only for
the patched build; regular loads sample host UTC at startup.

### CPS-1 main board

`cps::ProgramBus::load` validates the Final Fight and Street Fighter II
parents, including present optional PLDs. Both private archives passed:
`reset_fetch` returned SSP/PC `00ff1000/0005e7ac` for Final Fight and
`00000000/0000040e` for Street Fighter II. Do not apply the MVS stack
check to these boards.

For a board-only comparison, pass the loaded program to `cps::Boot::new`.
For each cold boot, compare `system_ram()` after each `advance` with
FBNeo's system memory after the corresponding step. Use the pinned
verification build, default DIPs, no firmware, fresh save and system
directories, 100% CPU speed, native refresh, fixed skip 0, 48 kHz sound
and patched sets disabled. Leave the cabinet untouched for this probe.

| Parent | Steps | Steps RAM changed | RAM differences | Nonuniform images | Video differences |
| --- | ---: | ---: | ---: | ---: | ---: |
| Final Fight | 5,120 | 5,018 | 0 | 5,080 | 0 |
| Street Fighter II | 5,120 | 5,037 | 0 | 5,025 | 0 |

The private probe compared every byte of work RAM and every presented
image. Step 1 has no video callback. For steps 2–5,120, normalize
`screen()` from XRGB8888 to Lab's 384 × 224 RGBA capture with opaque
alpha. The oracle reports 4:3, 59.63 Hz and 805 stereo pairs per frame
(48,002.15 Hz). Compare every `audio()` pair as little-endian signed
16-bit PCM, including step 1. The final YM2151 + OKI mix matched the
pinned core on all 5,120 steps of each parent (3,396 non-silent frames
in Final Fight, 4,152 in Street Fighter II). Both channels were identical
on these boots; synthetic tests exercise separate panning. This does
**not** establish gameplay parity. Each parent ran in a
fresh process without a player; neither counts as a route.

A separate observer-only relink captured the sound CPU clock, PC,
MSM6295 busy flags and the stereo buffer between OKI rendering and
YM2151 mixing. Across the same 5,120 steps per game, the Rust clocks,
PCs, flags and `adpcm()` samples matched on every step, including 2,486
non-silent OKI frames in Final Fight and 3,964 in Street Fighter II.
Use default linear sample interpolation. Each 805-sample mono block
must equal both reference channels before FM. This diagnostic relink
is **not** the pinned oracle for gameplay or mixed audio.

### CPS-1 adapter and reset probe

Use the [pinned oracle](retroflux.toml), default DIPs and the five
[reference settings](suites/gameplay/presets/cps1.json) for both. Each
parent is self-contained: no firmware, RTC or battery storage.

| Parent | SHA-256 of private archive | Classic pad (P1 and P2) |
| --- | --- | --- |
| `ffight` | `a7cc8894488ee126851ee1f45eccb99e6da96f63b5bbd31689adaf08f7a37eab` | B attack, A jump, Y special |
| `sf2` | `4abbfccd30caf163f18064bf8c27b2780f370d67d34ee802999dcbb7e6436a30` | Y/X/L punches, B/A/R kicks (weak to strong); L2/R2 triple punch/kick |

Use D-pad, Select for coin and Start for each player. The SDK descriptors
are static; they name pad positions, not the buttons on every cabinet.
The Lab preset deliberately contains only Final Fight. With fresh approval,
use an isolated `cps1/` containing only its parent, then inspect and watch
the approved model's pilot before preparing Street Fighter II. Neither has
a reviewed gameplay recording yet.

On both parents the pinned FBNeo build vs native, and Rust export vs
native, matched each step on video, audio, AV and system RAM for 5,120
untouched steps, warm reset and 5,120 further steps. Compare RAM immediately
after reset, too. Reset consumes one hidden interval, not a new power-on.
Final Fight previously diverged on audio at step 2,441 after reset: two
YM2151 deadlines fell in the same terminal Z80 T-state. The timer test
covers this without game data.

In a separate probe, cold-reload both Rust hosts at steps 0, 1, 131,
2,370, 2,440, 3,000 and 4,133 and exchange 327,680-byte snapshots.
Compare with an uninterrupted machine through step 5,120 and exchange
again immediately after reset. Both parents matched, including another
5,120 steps of native/export continuation. Corrupt states were rejected;
the native state remained unchanged, and the libretro host retired its
session. Do not load FBNeo snapshots into Rust.

### CPS-2 QSound probe

Both CPS-2 parents use the DL-1425 sound path, not the CPS-1 YM2151 and
OKI pair. Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps::qsound::`.
The [register test](src/cps/qsound/tests.rs) exercises all 16 PCM voices,
three ADPCM voices, feedback, delays, both DSP modes, filter changes,
clipping and muting. The device runs at 60 MHz / 2,496; synchronize writes
and status reads against 134,160 sound CPU cycles per 805-pair block.

An isolated comparison on macOS arm64 with the [pinned FBNeo objects](docs/reference.md)
(`qs_c.o`, `burn_sound.o`) matched all 30,800 status reads and 11,270
stereo pairs directly. To reproduce, attach the generated 128 KiB sample
region, initialize four-point interpolation at 48 kHz, unity gains, then
call `QscNewFrame` for each of 14 blocks. Supply the test cycle count
to `ZetTotalCycles` at each poll, read status before and after the listed
writes and finish with `QscUpdate(805)`. The Rust test keeps checksums
of the two streams per block. These are device inputs, not a recording.
The [sound board probe](src/cps/qsound/board/tests.rs) runs the 8 MHz
Z80 with four evenly spaced main-clock synchronization points per frame.
Link the same isolated observer with the pinned Z80, timer, `qs` and
`qs_z` objects. Use zeroed 4 KiB shared and private pages, unity gain,
`QsndNewFrame`, four `QsndSyncZ80` calls and `QsndEndFrame`. Reset the
Z80 and call `QsndReset` before the first frame and halfway through.
Compare PC, elapsed cycles and three mailbox bytes at every checkpoint,
then all stereo pairs and both complete pages at every frame end.

| Sound program | Frames incl. restart | Checkpoints | Stereo pairs | Differences |
| --- | ---: | ---: | ---: | ---: |
| Generated timer, bank and PCM test | 32 | 128 | 25,760 | 0 |
| Alien vs. Predator | 10,240 | 40,960 | 8,243,200 | 0 |
| Street Fighter Alpha 3 | 10,240 | 40,960 | 8,243,200 | 0 |

For the parent tests use `SoundRoms::load` for Rust and independently
assemble the reference sound regions in driver order, reversing the
bytes in each sample word. With no commands from the main CPU **both
parent runs were silent**. Only the generated program tests audible
output here. No machine boot or gameplay claim for either title.

### CPS-3 peripheral probes

Red Earth (`redearth`, Europe 961121) and Street Fighter III: Third Strike
(`sfiii3`, Europe 990608) are distinct 384×224 parents. Both reach the
same CPS-3 device handlers. **Not bootable:** the diagnostic tests word
access, DMA and sound, not SH-2 execution, game loading, drawing or replay.
It is not in the default build or advertised by the core.

Run `mise exec -- cargo test --release --locked --lib --features diagnostics cps3::`.
The generated vectors in [the tests](src/cps3/tests.rs) matched isolated
[FBNeo device calls](docs/reference.md) on macOS arm64:

- PCM: ten successive blocks of 806 stereo pairs, including simultaneous
  voice clipping, a warm reset, repeated key writes and silence. The
  refresh truncates to 59.59 Hz; the internal sample budget uses whole
  Hz (631 samples at 59 Hz). Hash signed samples in output order.
- Palette: all 65,536 input words, direct and with eight DMA fade settings.
  Compare both guest words and RGB565 output. Direct writes replicate
  the green high bit; DMA does not. Transfers change colors immediately
  but request 2,500 SH-2 cycles before IRQ10.
- Character RAM: one list in bank six selects the substitution table,
  then exercises raw (including an unaligned longword source), six-bit
  and eight-bit expansion. Compare three 4 KiB spans in guest byte order.
  The reference asserts IRQ10 for each command without running the CPU
  between them; the diagnostic reports the asserted line once per list.

For an independent comparison, feed the test data and register writes to
`cps3SndWriteWord` / `cps3SndUpdate` with 48 kHz selected, and separately
to `cps3VidWriteWord` / `cps3WriteWord` with RGB565 packing. Read
`RamPal` in guest word order, `Cps3CurPal` in display order and
`RamCRam` in guest byte order before computing the test checksums.
These are component checks, not frozen routes or proof of gameplay.

### Metal Slug pilot handoff

- **This pilot only:** Neo Geo MVS, one slot, P1 digital, Metal Slug parent. Exclude
  AES, CD, other boards, clones, other regions, UniBIOS, linked/multi-slot
  cabinets, unusual peripherals, multiplayer, cheats and ROM patches. Port
  maintainer reviews scope and pin changes; independent replay reviewer pending.
- **Reference:** libretro/FBNeo `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`
  plus the [published calendar patch](docs/reference.md#private-verification-build).
  [Source map and license constraints](docs/reference.md). [Private build pin](retroflux.toml)
  for macOS arm64 only; no redistribution.
- **Start:** Europe/Asia v6 MVS BIOS, clean storage, card disabled, default
  DIPs, Classic P1, P2 idle. [Preset](suites/gameplay/presets/mvs.json)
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
  `mvs-v1` acceptance suite. Mission 1, bridge contact and respawn verified. [Setup, generation, review and replay](suites/gameplay/README.md).
  Reuse an approved lock if supplied; never regenerate a missing asset.
- **Oracle and gap:** reference self-run: 1 matched, 0 differing, 0 blocked
  through frame 5,120 (video, audio, AV timing/geometry and system RAM).
  Rust export: also 1 matched, 0 differing, 0 blocked on the same channels.
- **Integration:** [Cross-restore](suites/gameplay/README.md#mvs-lifecycle-probe)
  matched an uninterrupted machine through both pilots, including separate
  disk-backed SRAM. Reset matched FBNeo and both Rust adapters through a
  second full replay. Invalid snapshots are rejected. Never compare opaque
  states between emulators. See [timing results](suites/gameplay/README.md#mvs-gameplay-timing).
- **Next test:** review the CPS-1 model pilot after approval. Reuse the frozen MVS inputs for
  regression checks. The model did not defeat an enemy and
  advance past the bridge crate; that coverage remains open.
