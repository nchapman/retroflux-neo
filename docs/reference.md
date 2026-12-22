# FBNeo reference and rights review

Read directly from a temporary checkout of
[libretro/FBNeo at 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab).
This is source-guided port work, not clean-room research. No upstream code,
core, ROMs or firmware are included. A commit identifies source, not a build.
Use the software libretro core from this revision, not RetroArch behavior,
an arbitrary nightly, another arcade emulator or hardware as the oracle.

## Private reference build

The [binary pin](../retroflux.toml) identifies a local arm64 Mach-O dylib
built on macOS 27.0.1 with Apple clang 21.0.0 (clang-2100.5.3.3). From a
fresh, unmodified checkout of the revision above, run `make -j12` in
`src/burner/libretro/` (default Darwin `osx` target, full driver set, release
flags from that Makefile, no overrides). Use `fbneo_libretro.dylib`. The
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
