# Neo Geo MVS reference and rights review

Start with the [MVS source map](#source-map-paths-under-src) and
[device provenance](#board-diagnostic-provenance). Notices for historical
boards remain applicable to their code; they do not define project scope.

Read directly from a temporary checkout of
[libretro/FBNeo at 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab).
This is source-guided port work, not clean-room research. No upstream code,
core, ROMs or firmware are included. A commit identifies source, not a build.
Use the software libretro core from this revision, not RetroArch behavior,
an arbitrary nightly, another arcade emulator or hardware as the oracle.

## Private verification build

The [binary pin](../retroflux.toml) is **not stock FBNeo**. Apply the
[public RTC patch and license](https://gist.github.com/nchapman/1d39e0383b7fdc01e6aa5aa24cc76bc7/f36f3d31a03bbe5665a7b80129bf097aeab8d356)
to the revision above. Only `uPD4990AInit` changes: initialize the calendar
to Friday 2018-06-01 00:00:00, matching the upstream netplay epoch. The
calendar still ticks from emulated cycles. Random seeds, input, audio,
rendering, state handling and game files are unchanged. Use the same epoch
in an explicit candidate verification mode, not as a user playback default.

Review both repositories before building. Clone the Gist via Git (the JSON
API can replace non-UTF-8 copyright symbols in the license). From this port,
with local clone paths in `FBNEO_REPO` and `RTC_GIST_REPO`, run:

```sh
sh tools/build-reference.sh "$FBNEO_REPO" "$RTC_GIST_REPO"
```

The [builder](../tools/build-reference.sh) verifies the patch and full
license digests, creates a fresh private worktree and prints the output
SHA-256. It retains the private worktree even on failure for diagnosis.
After reviewing a failed build, remove its worktree using `git worktree
remove` from the source clone before deleting the private build directory.
Keep the successful build's source, notices and license with the binary. Compare the
digest to the pin before authorizing a local mapping. Do not repin silently.
Use a clean build environment, no flag overrides, macOS 27.0.1 arm64,
Apple clang 21.0.0 (clang-2100.5.3.3), Darwin `osx` target, full driver set,
release defaults. The unmodified control built with `make -j12` under
`src/burner/libretro/` has SHA-256
`0df657e9e7accad84e042c693241c6b9f31915a742ff32e66cafc0748b7ce21f`. The
`SUBSET=neogeo` experiment failed to link against the full driver table and
was not used. A rebuild is not authorized just because the revision matches:
check the SHA-256 before executing it. Keep the upstream notices with the
private checkout; this repository distributes neither build nor archives.

The full build selected `mslug` and logged `sp-s3.sp1` (CRC32 `91b64be3`)
without fallback. With default DIPs and the [preset](../suites/gameplay/presets/mvs.json)
it reported 304×224, 4:3, 59.18 Hz, 65,536 bytes of system RAM and 811 stereo
sample frames per step (47,994.98 Hz effective for the requested 48 kHz).
Two fresh boot probes with different time zones agreed on the four channels
for 360 steps. This is evidence about that window, not a fixed RTC.

## Verification controls

With the pinned Lab and the 832 logged steps described below, the midnight
build passed **60/60** fresh launches across local seconds 00–59. A separate
build starting at 00:00:52 (`CXXFLAGS=-DRETROFLUX_NEO_RTC_SECOND=52`,
SHA-256 `92d478c4d49a190cb422cc50087c5b17f78f6079acc4b447f9fd7390db25ef6b`)
also passed 60/60 against its own baseline. The two builds first differed
in RAM at frame 490, as expected for a ticking calendar crossing a minute.

Matching the host's **seconds** alone did not reproduce the full 2018 date:
stock and verification cold starts differed in RAM at 254 and audio at 514.
In a separate diagnostic, the frame-zero state bytes differed only in the
calendar fields. Stock FBNeo given each verification origin reproduced all
832 steps exactly on all four channels. No state is supplied for pilot
recording or suite replay. Keep using power-on previews: the patch does not
fix checkpoint rendering.

## Offline replay investigation

These are diagnostics on the [failed pilot](../suites/gameplay/README.md),
not a recording or a new launch policy. Replayed the same 52 logged model
choices (16 steps each) in clean workers. No further model calls. Compared
video, audio, AV metadata and system RAM on every step, not just the end.

### Cold start and the DSP change

At matching local start seconds 12, 52, 53 and 54, Lab workers before the
host changes (`659bffd`), before the DSP merge (`6587dda`), at the project
pin (`b6e28c7`) and at `2bb62be` agreed exactly. The pre-DSP worker already
reproduced both the frame-17 checkpoint failure and frame-514 audio drift.
The ordinary playtest worker doesn't enable the optional audio probe.

For a full minute sweep on `6587dda`, vary only the worker's local time
offset with second precision. Confirm load starts and completes in the
same wall-clock second. Compare each launch against local second 12:

| Local second at load | First RAM difference | Audio differences |
| --- | --- | --- |
| 00–46, 56–59 | None through 832 | None |
| 47–51 | 790, 729, 670, 609, 550 respectively | None |
| 52–55 | 490, 430, 370, 310 respectively | 56 frames, first 514, last 777 |

Video and AV metadata matched throughout. This local-time intervention
changes the calendar without setting the host clock or replacing the core's
random generator. It doesn't guarantee stability beyond this prefix.

### Why the rollback context isn't a clock switch

In the pinned FBNeo `src/burn/drv/neogeo/neo_run.cpp`, driver initialization
calls `uPD4990AInit` during load. `neo_upd4990a.cpp` samples `BurnGetLocalTime`
then advances the calendar from emulated cycles. In `src/burn/burn.cpp`,
netplay would start at 2018-06-01 00:00:00. But `src/burner/libretro/retro_memory.cpp`
sets `kNetGame` in `TweakScanFlags` during state operations. The size query
returns zero without an active driver. A diagnostic host reporting rollback
context and querying state size immediately after load still reproduced
both RAM and audio differences. Do not advertise netplay for normal replay.

**Control:** `uPD4990AScan` includes the calendar. With the stock pinned
reference and normal host, capture before the first input, then load that
state into fresh workers starting at each of the 60 local seconds. Repeat
with a second origin. Both 415,819-byte states (captured at seconds 12 and
52) reproduced their **own** uninterrupted timelines in 60/60 launches each,
including their different PCM. The temporary states were discarded. This
synchronizes all serialized state, not just the RTC. It is not cold-boot
parity, a portable candidate input or permission to change the suite format.

### Checkpoint presentation

RetroArch 1.22.2 [restores](https://github.com/libretro/RetroArch/blob/69a4f0ea1e8aaf442ae4858f2e7f2b31a1776576/runloop.c#L7943-L7957)
without re-querying AV info. Retroflux refreshes AV after restore and clears
prior-frame eligibility. FBNeo `src/burner/libretro/libretro.cpp` sets
`bVidImageNeedRealloc` in `retro_get_system_av_info`; the next `retro_run`
rebuilds the buffer and submits a null frame. Lab observes no presentation.
Omitting every refresh breaks frame 1 because startup itself made that query.

In a disposable Lab build, repeat startup AV setup only at frame zero and
restore the saved AV mode at later preview boundaries. At seconds 12, 48,
52 and 55, checkpoint before **each** logged choice, run its 16 steps,
restore and run them again. Against uninterrupted playback, the pinned Lab
had 51 resumed video mismatches (17, 33, …, 817). The prototype left one:
**frame 129**, a full presentation with 1,809 differing bytes, not a missing
frame. A single restore at 128 reproduced it after advancing two steps but
not one. The speculative branches themselves matched. No prototype was
adopted. A short restore spot check misses this remaining blocker.

## Terms before implementation or redistribution

`LICENSE.md` points at a moving branch. Review the pinned
[full src/license.txt](https://github.com/libretro/FBNeo/blob/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src/license.txt)
and each relevant file. This summary does not replace the license.

- Team FB Neo © 2004–2025 (material not otherwise credited): no selling,
  leasing, renting or seeking monetary profit; no donation requests for work
  on projects using its source. Changes to source must be public. Include the
  full license verbatim; no distribution with ROMs without legal rights.
- Final Burn © 2001 Dave: noncommercial only, retain the notice, distribute
  or link the source when using the code and distribute source improvements.
- FBNeo also invokes MAME terms. Check both the MAMEdev/contributors BSD
  conditions (retain notices, conditions and disclaimers, including in binary
  documentation; no endorsement) and the older Nicola Salmoria/MAME team
  terms (no sales or commercial use, notices and complete source for modified
  distributions including components subject to the stated system exception).
- Audit the actual build and files separately, including Musashi (Karl
  Stenerud), Z80 (Juergen Buchmueller), YM2610 (Jarek Burczynski and Tatsuyuki
  Satoh), YMFM (Aaron Giles), archive libraries and libretro dependencies.
  Preserve applicable credits, disclaimers and source obligations. Games,
  artwork, audio and BIOS have independent rights.

`NOTICE-Retroflux` covers starter material only. Do not assume a translation
avoids obligations. Resolve applicable terms, compatibility and authorization
before deriving code or distributing anything; do not publish from this setup.

## Board diagnostic provenance

The private source/build tree is read-only for port development. The
[verbatim FBNeo license](../LICENSE-FBNeo) at the revision above covers
the upstream notices, including Team FB Neo © 2004–2025, Final Burn ©
2001 Dave and the MAME notices. Preserve the original file bytes.
This is a local, noncommercial diagnostic, not distribution clearance.

- `src/catalog.rs` and `src/catalog/sets.rs`: board indices 0, 37, 38
  and factual cartridge socket sizes, roles and CRCs from `d_neogeo.cpp`.
  [Generation](mvs.md#cartridge-coverage) cross-checks
  the DAT and registration flags at the same pin. No ROM bytes included.
- `src/arcade.rs`: SDK and export startup, Classic pad wiring and opposing
  directions from `retro_input.cpp`, `retro_common.cpp`, `devices/joyprocess.h`
  and `neo_run.cpp`. Timing and startup video behavior from `libretro.cpp`.
  Ordinary sessions initialize from UTC rather than FBNeo's local time.
  The fixed verification epoch is a separate, reload-only choice.
  For warm reset follow `retro_reset` → `ForceFrameStep` → `NeoFrame` and
  the host's subsequent `retro_get_system_av_info` call. In `neo_run.cpp`,
  `neogeoReset` remaps the cartridge before resetting the Z80. Its last
  synchronization can fire a timer against the previous frame's cycle count
  (`timer.cpp`: `BurnTimerEndFrame`, `BurnTimerUpdate`). `BurnYM2610Reset`
  doesn't discard the resulting samples in the wrapper.
- `src/arcade/snapshot.rs` and device codecs: original Rust frame-boundary
  format. Checked the inventory of volatile state against `NeoScan` in
  `neo_run.cpp` and `BurnYM2610Scan` in `burn_ym2610.cpp`. The SDK separates
  battery storage from volatile snapshots. Neither FBNeo nor older synthetic
  machine states are interchangeable with this format.
- `src/mvs.rs`: independent Rust layout and bus logic informed by
  `neogeo.cpp` (`NeoLoadCode`), `neo_run.cpp` (code-size rounding,
  `NeoMapActiveCartridge`, `NeoUpdateVector`, `MapVectorTable`, `WriteIO2`),
  `burn_memory.cpp` (zeroed allocation) and `cpu/m68k/m68kcpu.c`
  (`m68k_pulse_reset`, stack before PC). No processor source imported.
- `src/m68k.rs`, `src/m68k/`: local noncommercial arcade fork of
  retroflux-genesis `4713de3f1a4f70e5087cd4d49ed01344845599e6`.
  See [component review](cpu-traces.md#file-review-and-limits),
  [GX credits](../NOTICE-Genesis-source.md) and
  [full GX terms](../LICENSE-Genesis-Plus-GX.txt). Retain the embedded
  [Musashi notice](../src/m68k/NOTICE) in source **and binaries**.
  Reviewed FBNeo `src/cpu/m68k/` and `m68000_intf.cpp` for behavior;
  did not import FBNeo code. Changed the Rust processor's clock, reset,
  exception and interrupt policy, dispatch, bus accesses, timing tables,
  state and tests. This fork is not checkpoint-compatible with Genesis.
- `src/z80.rs`, `src/z80/`: same guest revision and GX terms as above;
  [full component terms](../src/z80.rs), including Juergen Buchmueller's
  noncommercial notice. Local changes for arcade T-states, callbacks,
  interrupts, reset, state and generated probes. Behavior checked against
  `src/cpu/z80/z80.cpp` and `z80_intf.cpp`. No upstream Z80 code imported.
- `src/mvs/sound.rs`, `src/mvs/ym.rs`: M1 and I/O mappings from
  `neo_run.cpp`, timer scheduling from `burn/timer.cpp`,
  `snd/burn_ym2610.cpp`, `snd/fm.c` (Jarek Burczynski and Tatsuyuki Satoh)
  and `snd/ay8910.c` (MAME and contributors; see module credits).
  Timer delivery and reload happen when the Z80 returns, not at a
  nominal deadline inside IN/OUT. An instrumented relink confirmed the
  event order; compare PCM against the pinned build, not the observer.
- `src/mvs/ym/`: independent YM2610 four-channel FM, PSG, ADPCM-A,
  Delta-T and stream mixer. See module credits and the above sources,
  plus `snd/ymdeltat.c` (Tatsuyuki Satoh and contributors),
  `burn_sound.cpp` and `burn_sound.h`. Both pilots use 4-point FM
  interpolation, 55,555 Hz internally and a requested 48 kHz output.
  FM/ADPCM and PSG advance lazily on separate update requests. Preserve
  the Q16 phase and four-sample history across output segments.
- `src/mvs/`: main bus, video registers, scheduler and verification
  calendar informed by `neo_run.cpp` (single-slot cartridge, 100% speed;
  `Bankswitch`, `NeoMapActiveCartridge`, `NeoFrame` and `neogeoReset`),
  `neo_palette.cpp`, `neo_upd4990a.cpp` and `d_neogeo.cpp`.
- `src/mvs/video.rs` and `src/mvs/video/`: standard MVS layers,
  zoom, animation, DAC and slice timing informed by `neogeo.cpp`,
  `neo_run.cpp`, `neo_sprite.cpp`, `neo_sprite_render.h`, `neo_text.cpp`,
  `neo_text_render.h` and `neo_palette.cpp`. Derived the channel levels
  from resistance values and conductance sums; see `burn/devices/resnet.h`
  (Couriersud, BSD-3-Clause) and `resnet.cpp`. No upstream tables or
  resistor library imported. Both pilots enable `fbneo-allow-depth-32`
  (`burner/libretro/retro_common.cpp`, `libretro.cpp`).

### Historical Capcom components

- `src/cps.rs`, `src/cps/`: CPS-1 parent and revision listings and lane placement
  from `capcom/d_cps1.cpp` and `cps_config.cpp`; read/fetch aperture from
  `cps_mem.cpp`, `cps_run.cpp`, `burn/load.cpp` and `cpu/m68000_intf.cpp`.
  The original pair uses `DrvInit`, not the raster path. `CpsInit` in `cps.cpp`
  truncates 10 MHz at 59.63 Hz to 167,700 cycles. `Cps1Frame` asserts a
  held IRQ2 and runs four slices with instruction overshoot carried forward.
  `cpu/m68k/m68kcpu.c` and `m68k_in.c` account for STOP and self-branches
  against the current slice, not the one-cycle MVS dispatch budget.
  Port mirrors, cabinet bits and defaults follow `cps_rw.cpp` and the parent
  input/DIP lists. `burner/libretro/retro_memory.cpp` selects `CpsRamFF`.
  `src/arcade.rs` follows `retro_input.cpp` (Classic, including the
  six-button layout), `libretro.cpp` (`retro_reset`, `ForceFrameStep`,
  `retro_get_system_av_info`) and `burn.cpp` (`BurnDrvGetFullSize`,
  `BurnDrvGetAspect`).
  `DrvReset` in `cps_run.cpp` preserves RAM, sound devices and the Z80
  carry from `ps.cpp`, clearing the 68000 carry. The Rust snapshot format
  is local to the two adapters, not FBNeo scan data.
- `src/cps/video.rs`: FBNeo's Capcom driver at the revision above, under
  the same [FBNeo terms](../LICENSE-FBNeo). Followed `CpsLoadTiles` in
  `cps.cpp`, `CpsLoadStars` and the star planes in `cps_draw.cpp`. Followed
  S224B, STF29, DM620, ST24M1 and YI24B in `cps_config.cpp`, the palette
  strobe in `cps_rw.cpp`, `GetPalette` in `cps.h` and `cps_pal.cpp`.
  `SetCpsBId` configures board ID, layer enables, priority, star and palette
  ports independently of the graphics mapper. The two six-button harnesses
  use `Sf2InputList` and `Sf2ueInputList` in `d_cps1.cpp` and active-low
  reads at offsets `0x177` and `0x1fd` in `cps_rw.cpp`.
  Traced layer and object order through `cps_draw.cpp`, `cps_obj.cpp`,
  `cps_scr.cpp`, `cpsr.cpp`, `cpsrd.cpp`, `cpst.cpp` and `ctv_do.h`.
  Rust uses raw pen indices (15 transparent) and clipped scanline spans
  rather than inverted packed pixels and generated drawing functions.
- `src/cps/video/cps2.rs` and `src/cps/video/cps2/`: same FBNeo license,
  authors and revision as above. The [device media](capcom-baselines.md#capcom-device-media)
  loader joins the five reviewed graphics and sound layouts using
  `CpsGetROMs` and device identities from `d_cps2.cpp`. Graphics use
  nonlinear bank placement from `Cps2LoadTiles` and `Cps2LoadOne` in
  `cps.cpp`. Traced `CPS_B_21_DEF` in `cps_config.cpp`, the register
  snapshots in `cps_run.cpp`, `Cps2Layers` in `cps_draw.cpp` and
  `CpsObjGet` / `Cps2ObjDraw` in `cps_obj.cpp`, with the scroll, tile
  and palette paths above. Rust resolves object order into a per-pixel
  priority plane before compositing the scrolls rather than interleaving
  sprite batches through a Z buffer. See the [video probe](cps2.md#cps-2-video-probe).
- `src/cps/video/cps2/controller.rs`: same [FBNeo terms](../LICENSE-FBNeo)
  and pin. Traced `CpsRunRasterFrame`, `CpsRasterRead`, `CpsRasterWrite`,
  `CpsRasterReset` and the frame register latches in `capcom/cps_run.cpp`.
  Byte strobes and low-byte read latching follow `cps_rw.cpp`. Object
  windows follow `CpsDoMapObjectBanks` and `CpsObjWindowWriteByte` in
  `cps_mem.cpp`. Only the two reachable 8 KiB banks are stored.
- `src/cps/sound.rs`, `src/cps/sound/`: standard CPS-1 sound path,
  not QSound. Followed `capcom/ps.cpp`, `ps_z.cpp`, `ps_m.cpp` and
  `cps_rw.cpp` for the 4 MHz Z80, bank window, command/fade synchronization
  and end-of-frame mixer. Timer behavior from `burn/timer.cpp` and
  `burn/snd/ym2151.c` (Jarek Burczynski); four-channel ADPCM, sample
  commands and interpolation from `burn/snd/msm6295.cpp` (Jan Klaassen),
  under the FBNeo terms above. YM2151 synthesis and CSM follow
  `ym2151.c`, `ym2151.h` (© 1997–2002 Jarek Burczynski, optimization
  ideas by Tatsuyuki Satoh), `burn_ym2151.cpp` and `BurnSynchroniseStream`
  in `burn.cpp`. `BurnTimerUpdate` schedules up to the rounded-up cycle
  but collects all expiries through its last tick, including a second
  fractional deadline. No upstream DSP code imported. `src/yamaha.rs` factors
  out the Rust YM2610 sine, routing, rate and detune math.
- `src/cps/sound/opm/measurements.rs`: device calibration, not game data.
  An isolated observer build at the same revision swept key codes and
  fractions at octave 2, multiplier 1, both detunes off, at 3,579,540 Hz
  and 55,930 samples/s. Group the phase deltas in 1/64-semitone steps
  around 48 anchors. For the periodic random LFO, observe both modulation
  outputs at maximum depths at each phase and choose the lowest level
  consistent with both. The unit test compares checksums of generated
  register sequences against this build, not a recording. No observer
  binaries, traces or local build configuration are distributed.
- `src/cps/raster_board.rs`: [FBNeo terms](../LICENSE-FBNeo), same pin.
  Reuses the Rust 68000 and Z80 ports above. Followed `CpsRunInit`,
  `DrvReset` and `Cps2Frame` in `capcom/cps_run.cpp` for initial routes,
  gain timing, interrupts and CPU carry. See `cps_mem.cpp` for RAM and
  shared ports, `cps_rw.cpp` for active-low cabinet reads, EEPROM and
  sound CPU reset strobes, `d_cps2.cpp` for the two harnesses and
  `cpu/m68000_intf.h` for word access order. Only generated programs in
  the [board comparison](cps2.md#cps-2-dual-cpu-board-diagnostic).
- `src/cps/eeprom.rs`: [FBNeo terms](../LICENSE-FBNeo), same revision.
  Traced `cps2_eeprom_interface`, initialization and reset in
  `capcom/cps_run.cpp`, pin mapping in `capcom/cps_rw.cpp` and the MAME-derived
  serial device in `burn/devices/eeprom.cpp` and `eeprom.h` (no individual
  author identified there). This configuration has exact command prefixes,
  no write lock, no read delay and no sequential reads. Its disk image is
  independent of the serial state.
- `src/cps/qsound.rs`, `src/cps/qsound/`: DL-1425 sound diagnostic,
  [FBNeo terms](../LICENSE-FBNeo), same revision. See `capcom/qs_c.cpp`
  by superctr (Ian Karlsson), with thanks to Valley Bell. Followed
  `qs.cpp`, `qs_z.cpp`, `cps.cpp` and `cps_run.cpp` for command timing,
  sample budget and route gains, `burner/libretro/retro_common.cpp` for
  the four-point default, and `burn/burn_sound.cpp` and `burn_sound.h`
  for fixed-point interpolation. See the [shared audio path](#four-point-audio).
  Standalone sound probes use unity gain. The integrated board test
  includes the initial boost at startup.
  For the Z80 board see `qs_z.cpp`, `qs.cpp`, `cps_mem.cpp`,
  `burn/timer.cpp` and `cpu/z80_intf.cpp`: held 252 Hz interrupts,
  bank and fetch maps, shared RAM synchronization and warm reset timing.
  Same Rust Z80 port as MVS with separate instruction-stream reads and
  interrupt acknowledgement. Sound member sizes, CRCs and ordering:
  `AvspRomDesc` and `Sfa3RomDesc` in `capcom/d_cps2.cpp`, default
  `Cps2Init` → `CpsGetROMs` in `capcom/cps.cpp`. No game bytes included.
- `src/cps/qsound/calibration.rs`: measurements of the pinned DSP,
  not game data. Use an isolated device with one constant 0x40 PCM byte
  and gain 0x4000. Sweep pan from 0x110 to 0x160; observe the left dry
  delay input and wet filter input after the first normal tick. Mirror
  positions for the right side. For the filters, refresh the 95-tap path,
  flush with zeros, send a unit impulse followed by 94 zeros and divide
  the accumulator output by four. Measure five presets starting at
  0xd53 spaced by 95, then the overlapping window at 0xf2e, 0xf8d and
  0xfa0. Keep responses in playback order; only two regions of the
  overlapping window are nonzero. Compare the [separate register probe](cps2.md#cps-2-qsound-probe)
  against the unmodified device object. No upstream source or binary
  linked into the Rust candidate.
- `src/cps3/sh2.rs` and `src/cps3/sh2/`: Rust instruction port of Juergen Buchmueller's
  portable SH-2 core, Finalburn Alpha port by OopsWare, at
  [the pinned revision](https://github.com/libretro/FBNeo/blob/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src/cpu/sh2/sh2.cpp).
  Retained the [full component notice and change declaration](../src/cps3/sh2.rs).
  Non-commercial only; credit the author, retain notices, mark modifications
  and contact the author about commercial use. Traced reset, `Sh2Run`,
  `sh2_opid`, integer, MAC and transfer handlers, delay slots, `Sh2GetPC`,
  `CHECK_PENDING_IRQ`,
  `sh2_exception`, external line handling, clock carry and stop requests.
  [On-chip timers, arbitration and DMAC](../src/cps3/sh2/on_chip.rs)
  follow `Sh2InnerRead*`/`Sh2InnerWrite*`, `sh2_internal_r/w`,
  `sh2_timer_*`, `sh2_wdt_sync`, `sh2_recalc_irq`, `sh2_dmac_unit`,
  `sh2_dmac_callback` and the `Sh2Run` event order. See `src/cpu/sh2_intf.h`
  for level and pulse DREQ inputs. The Rust module retains the component
  notice and marks the port; see the [generated trace](cps3.md#cps-3-sh-2-board-comparison).
  No upstream instruction source or generated dispatch tables imported.
  This is a Neo-local diagnostic, not a general processor in the SDK.
- `src/cps3/media.rs`: graphics and sound SIMM sizes and CRCs checked
  against `cps3/d_cps3.cpp` and the arcade DAT for the five reviewed layouts.
  Followed the paired `RomUser` loads in `cps3run.cpp` at the same revision
  and under the same terms. Device-only ZIP limit: 81 MiB (forty 2 MiB
  SIMMs plus firmware and directory). No change to the host's 64 MiB limit.
- `src/cps3/board.rs`: [FBNeo terms](../LICENSE-FBNeo), same pin.
  See `CPU_RUN_SYNCINT` in `burn.h`, `cps3Frame`, `cps3WriteWord`
  and SH-2 mapping in `cps3/cps3run.cpp` for frame deadlines, interrupts,
  palette DMA and mixed byte/word/longword access. Only the
  [generated test board](cps3.md#cps-3-sh-2-board-comparison) uses this bus.
- `src/cps3.rs`, `src/cps3/`: [FBNeo terms](../LICENSE-FBNeo),
  same pinned revision. The CPS-3 sound device follows Philip Bennett's
  `cps3/cps3snd.cpp`. For character and palette DMA, register mapping,
  reset and interrupt timing, traced `cps3/cps3run.cpp` (David Haywood
  with Tomasz Slanina and ElSemi, FBA port by OopsWare, fixes by MetalliC).
  For [video](cps3.md#cps-3-display-comparison), followed the
  `cps3WriteWord` list strobe, `DrvCps3Draw`, the tilemap strip routine
  and the three `cps3_drawgfxzoom_*` paths in the same driver. See
  `cps3Scan` for the live and buffered regions. Both parent entries in
  `cps3/d_cps3.cpp` specify 16-bit output.
  For [cabinet and configuration](cps3.md#cps-3-cabinet-and-configuration),
  traced `cps3InputList` and the region DIP tables, `cps3Frame`,
  `cps3ReadWord`, `cps3WriteWord`, reset and `cps3Scan` in those drivers.
  Followed the raw image through `burner/nvram.cpp` and the libretro
  load, reset and unload paths. No compressed or headered saves tested.
  See `BurnSetRefreshRate` in `burn.cpp`, and `AudioBufferInit` and
  `HighCol16` in `burner/libretro/libretro.cpp`. Rust stores character
  bytes and palette words in guest order rather than the host's native
  longword layout. Only the [device tests](cps3.md#cps-3-peripheral-probes)
  use results from isolated reference calls. No game samples, images,
  program data or reference emulator code included.
- `src/media.rs`: ZIP reading via the MIT-licensed Rust `zip` crate.
  No FBNeo archive library, source tree or binary is linked. No upstream
  source modifications for this diagnostic. Review notices anew before
  extracting code or distributing builds.

### Four-point audio

[The stereo interpolator](../src/audio.rs) follows Team FB Neo and
contributors' `src/burn/burn_sound.cpp` and `burn_sound.h` at the pin above.
The verification build's `burn_sound.o` produced identical tables in two
fresh processes. To reproduce the test digest, call `cmc_4p_Precalc()` and
hash the 4,096 rows of `Precalc` in order, four little-endian signed 16-bit
coefficients each, with BLAKE3. The Rust test stores only the digest.

Compare `snd/burn_ym2610.cpp`, `snd/burn_ym2151.cpp` and
`drv/capcom/qs_c.cpp`: Q14 division truncates toward zero, so an arithmetic
shift changes negative samples. Keep the result wide through route gain.
MVS applies PSG gain before interpolation; CPS-1 applies FM gain afterward;
QSound retains its own DSP tick and history. Use `retroflux-dsp`'s
`floor_pcm::<0>` for signed saturation at the existing clip points, and
`floor_pcm::<8>` for the signed shift and clip in the CPS-1 MSM6295 output
path (`snd/msm6295.cpp`). No generic queue replaces the chips' indexed tap
windows or overshoot stored across frames.

### Standard Namco maze hardware

- At the pin above, `src/burn/drv/pre90s/d_pacman.cpp` (MAME work by Nicola
  Salmoria and others): `pacman_load`, `DrvDoReset`, `DrvFrame`, `DrvDraw`
  and `DrvScan`. The fixed-ROM maps are `StandardMap` (`puckmanInit`),
  `WoodpekMap` (`lizwizInit`) and `MspacmanbMap` (`mspacmanbInit`).
  These last two map separate ROM at 8000–bfff; direct reads and fetches
  on the fixed daughterboard bypass the bank handler and its write handler
  ignores the 5001 mute latch. `DrvInputList` and `lizwizInputList` determine
  coin, service, tilt and fire lines; Classic B drives fire 1. Service and
  tilt remain board-level contacts, not mapped host shortcuts.
  The Z80 receives the output-port
  vector on IRQ acknowledge (one-byte IM0 and IM2); IM1 still uses RST 38.
- `devices/joyprocess.cpp` (dink and iq_132), `snd/namco_snd.cpp`
  (Nicola Salmoria and Aaron Giles) and `tiles_generic.cpp` under
  `src/burn`: four-way gate, buffered three-voice WSG, PROM colours,
  sprite priority and clipping. Attribution and terms in `src/pac.rs`,
  `src/z80.rs` and the license files above. No reference code imported.
- `src/pac/trace.rs` generates its own program, tables, graphics and PROMs.
  Reference digests cover 48 cold intervals plus 48 following a hidden
  reset step, using the driver's default DIPs, 288 × 224 little-endian
  XRGB8888, 800 signed stereo pairs at 48 kHz and the 0x1815-byte All Ram
  scan area. In addition to the original standard board, the `lizwiz`
  and `mspacmab` probes execute code in the upper window, test empty
  sockets and toggle the WSG gate. The Rust side also restores each upper
  board into a fresh machine after interval 37 of each pass, comparing the
  continuation against the uninterrupted trace. The digests come from an
  independent object-linked driver harness
  with synthetic socket data, not the pinned libretro binary or a game
  recording. This does not establish real-set boot or acceptance parity.

## Source map (paths under `src/`)

- `burn/drv/neogeo/d_neogeo.cpp`: `BurnDrvMslug` is Nazca's 1996 parent
  `mslug`, using `neogeo`, standard inputs/DIPs and swapped program layout.
  Check `mslugRomDesc` sizes and CRCs for 201-P1, S1, C1–4, M1 and V1–2;
  do not substitute a clone, patched set or a different DAT revision.
- `burner/libretro/libretro.cpp`: full path, extraction blocked. Keep the
  shortname `mslug.zip` intact. The pinned [SDK loader](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/crates/retroflux-libretro/src/content.rs)
  honors this. FBNeo searches the ROM directory before system/fbneo and the
  system root. Never let a neighboring set or embedded BIOS shadow the pin.
- `burner/libretro/retro_common.cpp`: `MVS_EUR` takes the first available
  matching BIOS, not a guaranteed image. Require the log to identify
  `sp-s3.sp1` (CRC32 `91b64be3`, Asia/Europe v6, one slot), not another
  revision or DIP fallback. Check the board set including `sm1.sm1` and
  `sfix.sfix` against the driver. CRCs identify members, not archive pins.
- `burner/libretro/retro_input.cpp` and `neogeoInputList`: default Classic
  RetroPad P1 Select inserts a coin, Start starts, D-pad moves. B/A/Y/X
  correspond to cabinet A/B/C/D. Modern and six-panel mappings differ.
- `burn/drv/neogeo/neo_run.cpp`: `NeoInit`, `NeoFrame`, `NeoScan`, mirrored
  68K work RAM, banked program, Z80 sound commands, interrupts, watchdog,
  backup RAM and clock. Follow `neo_sprite.cpp`, `neo_text.cpp` and
  `neo_palette.cpp` for rendering. `burner/libretro/retro_memory.cpp`
  exposes the scanned **68K RAM** as system memory (normally 64 KiB), not
  the whole bus, Z80 RAM, VRAM or battery store.
- `burn/drv/neogeo/neo_upd4990a.cpp`, `burn/burn.cpp` and `burn/burnint.h`:
  calendar initialization calls `BurnGetLocalTime`; ordinary non-netplay
  paths can use host time and time-based random seeds. Lab input replay is
  not FBNeo netplay. Test cold launches separated in time. If observations
  drift, isolate the clock/seed and report blocked, not a weaker pass.
