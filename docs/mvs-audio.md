# MVS audio: cartridge slots and sound timing

Behavioral audit against [libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src/burn).
Paths below are relative to its `src/burn`. Scope: BIOS index 0, stock clocks,
native sound, standard YM2610, four-point output. Evidence is source review
and generated Rust device/bus tests, not a new reference replay or a claim
of game coverage.

## Command, timer and reset order

- `drv/neogeo/neo_run.cpp`: `NeoZ80MapROM`, `NeoZ80SetBank*`,
  `neogeoZ80In/Out`. M1 is fixed below `$8000`. IN `$08..0b` selects the
  2/4/8/16 KiB windows starting at `$f000/$e000/$c000/$8000` respectively,
  using 7/6/5/4 bits of the port high byte. `$f800..ffff` is RAM. IN `$00`
  acknowledges the command; OUT `$00` clears only its data. OUT `$08/$18`
  enables/disables the NMI pulse for subsequent commands. OUT `$0c` sets
  the reply; pending commands mask reply bit 7. YM reads use `$04..06`,
  writes `$04..07`. Unhandled inputs return zero.
- `neogeoSynchroniseZ80`, `SendSoundCommand`, `NeoFrame`, `timer.cpp`
  (`BurnTimerUpdate`, `BurnOPNTimerCallback`, `BurnTimerEndFrame`) and
  `snd/fm.c` (`set_timers`, `YM2610TimerOver`): synchronize **before**
  changing the latch or reading the reply. Divide the 12 MHz timestamp by
  three, retaining Z80 instruction overshoot. Timer A counts 72 Z80 cycles
  per unit, B counts 1,152. A crossing IN/OUT completes before delivery;
  reload starts at the returned CPU time. Timer A also requests music
  rendering and can pulse unkeyed CSM slots. EOS is not the timer IRQ.
- `BurnOPNTimerCallback` truncates a floating-point period to 1/512 cycle.
  Timer A presets 114, 119, 135, 140, 151, 569, 582 and 803 and timer B
  preset 35 come out one unit short. `BurnTimerUpdate` checks timers only
  when `ZetRun` returns: at the requested cycle, at another expiry, after a
  timer starts or stops, and after a reply (`ZetRunEnd`). A short period
  that is one cycle from its end at such a moment expires there. Snapshots
  keep this in formerly zero bits; older states restore as exact periods.
- `neogeoReset` clears command, reply, pending and NMI enable **before**
  `NeoMapActiveCartridge` catches up a lagging Z80. Final port writes can
  therefore survive `ZetReset`. The generated `IN; CPL; OUT` reset case
  previously returned `$00` rather than `$ff`. The frame-edge command test
  saves a pending NMI plus asserted Timer A with one cycle of carry and
  checks command consumption, reply visibility and IRQ acknowledgement both
  directly and after restore. It drives the sound boundary, not a 68000 core.

## Cartridge selection and BUSREQ

`neo_run.cpp:NeoMapActiveCartridge` synchronizes the old Z80 mapping first.
For a populated slot the board exchanges M1, ADPCM-A and the optional
Delta-T region, releases BUSREQ and reinstalls the initial bank windows.
`Sound::exchange_roms` only transfers ownership: the outgoing exchange
leaves Sound empty until the incoming exchange pads a short M1 to 512 KiB.
`snd/burn_ym2610.cpp:BurnYM2610MapADPCMROM` calls `snd/fm.c:YM2610SetRom`
without flushing the stream or resetting voice decoders. The generated
swap test checks RAM, bank selection, PC, Timer B phase and stereo playback
across a change from shared to separate sample ROMs.

The empty-slot branch asserts BUSREQ and returns **before** changing the
sound mapping. `../cpu/z80_intf.cpp:ZetRun` charges the requested cycles
without executing instructions. `timer.cpp:BurnTimerUpdate` still stops at
each timer deadline. A generated probe holds the Z80 between LD and OUT,
checks Timer A reloads and ADPCM playback, then verifies the reply after
release both directly and after restore. The board reapplies BUSREQ from
the selected slot after installing sound state; the sound format is unchanged.

## Synthesis and continuation

- `snd/fm.c`: `YM2610Write/Read`, `YM2610UpdateOne`, `YM2610ResetChip`,
  `reset_channels`, `OPNWriteReg` versus `OPNWriteMode`. FM uses channels
  1, 2, 4 and 5 (zero based). Warm reset silences the envelopes and rewrites
  operator, pitch, algorithm and pan registers. It does **not** issue key-off
  or write the LFO mode register. Preserve key and phase, feedback/delay,
  LFO and the chip-type latch. Replacing the FM instance made a repeated
  held key attack again: `[12, 12]` instead of silence on the third internal
  sample. A separate probe checks the LFO triangle across reset.
- `snd/ay8910.c`, `snd/burn_ym2610.cpp`, `burn.cpp:BurnSynchroniseStream`:
  PSG updates independently of FM/ADPCM. Neither status polling nor an AY
  write flushes music. The internal rate is 55,555 Hz; the 48 kHz request
  produces 811 stereo pairs per frame. Clip FM plus ADPCM per side and the
  PSG sum separately, then add 20% PSG to each side **before** four-point
  interpolation. Keep wrapper history and fractional phase on warm reset.
- `NeoScan`, `BurnYM2610Scan`: Rust retains device state and stream carry in
  its own frame-boundary format. No field order or size change. Both ROMs
  belong to the installed cartridge, not the snapshot. Reject a locked-zero
  or oversized 17-bit PSG noise register and impossible EOS bits (bit 6 or
  masked flags). The split-ROM test restores during playback and checks the
  entire next stereo buffer plus independently timed A and B end flags.

## Sample regions and remaining integration

`neo_run.cpp` (ROM types 5 and 6, `NeoMapActiveCartridge`),
`drv/neogeo/neogeo.cpp:NeoLoadADPCM`, `snd/fm.c:FM_ADPCMAWrite` and
`snd/ymdeltat.c` distinguish **two address spaces**, not concatenated data.
`Sound::new(m1, a)` keeps the common alias. For a dedicated B region call
`Sound::with_sample_roms(m1, a, Some(b))`; both Delta-T bounds checks and
nibble fetches use B. A compares only the low 20 byte-address bits for EOS;
Delta-T clamps the end on control writes. Rust stops safely on malformed
out-of-ROM A playback where the reference has an unchecked fetch.

The catalog, `ProgramBus` loader and `MainBus` constructor carry an optional
separate region for split sets. The generator validates contiguous A/B
groups and uniform B strides, but defers new registrations. A generated
Z80 program tests the sign of board PCM with shared and distinct ROMs. For example `d_neogeo.cpp:nam1975RomDesc`
has one 512 KiB A chip and three 512 KiB B chips. Preserve socket order and
first-chip stride **per region**; the pin sizes normal A by largest chip
multiplied by count, B by summed lengths, plus driver-specific allowances.
Offsets, swaps and cartridge transforms belong to loading, not synthesis.
The generated page-one B probe is not evidence for boot or gameplay.
[SM1 switching](mvs-slots.md) has separate generated program coverage.
Alternate clocks, replacement soundtracks and YM2610B are not verified by these tests. Exact game-level
CPU interleaving and PCM still require [frozen replay](lab-diagnostics.md).

```sh
cargo test --offline --locked --lib -- mvs::sound:: mvs::ym:: remapping_a_lagging_sound_cpu
```

See [source and terms](reference.md#terms-before-implementation-or-redistribution),
[LICENSE-FBNeo](../LICENSE-FBNeo) and module notices. Team FB Neo, Final Burn
and MAME terms include source, notice and noncommercial obligations. FM:
Jarek Burczynski and Tatsuyuki Satoh; Delta-T: Satoh, Hiromitsu Shioya,
Burczynski and contributors; AY: Ville Hallik, Michael Cuddy, Satoh,
Fabrice Frances, Nicola Salmoria and FBNeo contributors. No upstream source
or media included in these changes.
