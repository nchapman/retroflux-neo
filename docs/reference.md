# Neo Geo MVS reference and rights review

Start with the [MVS source map](#source-map-paths-under-src) and
[device provenance](#board-diagnostic-provenance).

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
before deriving code or distributing builds. Release ZIPs include notices;
use the matching `source-vendored.tar.gz` for complete corresponding source,
locked dependencies and offline rebuild instructions.

## Board diagnostic provenance

The private source/build tree is read-only for port development. The
[verbatim FBNeo license](../LICENSE-FBNeo) at the revision above covers
the upstream notices, including Team FB Neo © 2004–2025, Final Burn ©
2001 Dave and the MAME notices. Preserve the original file bytes.
This is a noncommercial source port. These notes record where its behavior
comes from; they are not legal clearance to redistribute it.

- `src/catalog.rs` and `src/catalog/sets.rs`: board indices 0, 37, 38
  and factual cartridge socket sizes, roles and CRCs from `d_neogeo.cpp`.
  [Generation](mvs.md#cartridge-coverage) cross-checks
  the DAT and registration flags at the same pin. No ROM bytes included.
- `src/mvs/cipher.rs`, `src/mvs/cipher/tables.rs`: descrambling from
  `neo_decrypt.cpp`, "based on the MAME source code (see
  http://www.mame.net/) sources by Bryan McPhail, Fuzz, Ernesto Corvi,
  Andrew Prime, Zsolt Vasvari, IQ_132", and the start-up routines and
  `NeoLoadSprites` paths in `d_neogeo.cpp`, `neogeo.cpp` and `neo_run.cpp`.
  The substitution tables are the scheme's own constants. The tests use
  generated data and store only its CRC-32 results.
- `src/mvs/protection.rs`: the SMA, PVC, `fatfury2`, `kof98`, `mslugx` and
  `ridhero` handlers in `d_neogeo.cpp`. The SMA bank tables are hardware facts.
- `src/adapter.rs`: SDK and export startup, Classic pad wiring and opposing
  directions from `retro_input.cpp`, `retro_common.cpp`, `devices/joyprocess.h`
  and `neo_run.cpp`. Timing and startup video behavior from `libretro.cpp`.
  Ordinary sessions initialize from UTC rather than FBNeo's local time.
  The fixed verification epoch is a separate, reload-only choice.
  For warm reset follow `retro_reset` → `ForceFrameStep` → `NeoFrame` and
  the host's subsequent `retro_get_system_av_info` call. The forced frame
  doesn't poll, so it repeats the last contacts and axes. FBNeo's frontend
  also reloads its default BIOS on a watchdog reset; that is a DIP setting,
  not board behavior, so Rust keeps the selected one. In `neo_run.cpp`,
  `neogeoReset` remaps the cartridge before resetting the Z80. Its last
  synchronization can fire a timer against the previous frame's cycle count
  (`timer.cpp`: `BurnTimerEndFrame`, `BurnTimerUpdate`). `BurnYM2610Reset`
  doesn't discard the resulting samples in the wrapper.
- `src/adapter/snapshot.rs` and device codecs: original Rust frame-boundary
  format. Checked the inventory of volatile state against `NeoScan` in
  `neo_run.cpp` and `BurnYM2610Scan` in `burn_ym2610.cpp`. The SDK separates
  battery storage from volatile snapshots. Neither FBNeo nor older synthetic
  machine states are interchangeable with this format.
- `src/mvs.rs`: independent Rust layout and bus logic informed by
  `neogeo.cpp` (`NeoLoadCode`), `neo_run.cpp` (code-size rounding,
  `NeoMapActiveCartridge`, `NeoUpdateVector`, `MapVectorTable`, `WriteIO2`),
  `burn_memory.cpp` (zeroed allocation) and `cpu/m68k/m68kcpu.c`
  (`m68k_pulse_reset`, stack before PC). No processor source imported.
- `src/m68k.rs`, `src/m68k/`: noncommercial arcade fork of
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

The YM2610 operator math in `src/mvs/ym/fm/operator.rs` covers the sine
table, routing, rate and detune. Its source review also included
`burn/snd/ym2151.c` (© 1997–2002 Jarek Burczynski, optimization ideas
by Tatsuyuki Satoh). Retain the file-specific notices.

### Generated comparison programs

`tools/fbneo-probe/` and `src/adapter/parity/` are original generated code
and CRC-32 results of the pinned core above. They contain no ROM data or
upstream source. Socket sizes and CRCs of the seven panel sets are facts
from `d_neogeo.cpp`. Input bindings follow `retro_input.cpp`.

### Four-point audio

[The stereo interpolator](../src/mvs/ym/interpolation.rs) follows Team FB Neo and
contributors' `src/burn/burn_sound.cpp` and `burn_sound.h` at the pin above.
The verification build's `burn_sound.o` produced identical tables in two
fresh processes. To reproduce the test digest, call `cmc_4p_Precalc()` and
hash the 4,096 rows of `Precalc` in order, four little-endian signed 16-bit
coefficients each, with BLAKE3. The Rust test stores only the digest.

In `snd/burn_ym2610.cpp`, Q14 division truncates toward zero, so an
arithmetic shift changes negative samples. Apply PSG gain before
interpolation. Use `retroflux-dsp`'s `floor_pcm::<0>` for signed saturation
at the mixer's clip points. Preserve the indexed tap windows and overshoot
across frames.

## Source map (paths under `src/`)

- `burn/drv/neogeo/d_neogeo.cpp`: `BurnDrvMslug` is Nazca's 1996 parent
  `mslug`, using `neogeo`, standard inputs/DIPs and swapped program layout.
  Check `mslugRomDesc` sizes and CRCs for 201-P1, S1, C1–4, M1 and V1–2;
  do not substitute a clone, patched set or a different DAT revision.
- `burner/libretro/libretro.cpp`: full path, extraction blocked. Keep the
  shortname `mslug.zip` intact. The pinned [SDK loader](https://github.com/nchapman/retroflux-sdk/blob/89f5a67b81629aa1133f30fd260a24df1c7f2566/crates/retroflux-libretro/src/content.rs)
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
