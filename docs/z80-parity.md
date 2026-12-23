# Z80 on the MVS sound board

**Scope:** source audit against libretro/FBNeo
`88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab` and ROM-free Rust regressions.
No missing MVS opcode family or instruction timing discrepancy identified in
this audit. This is not exhaustive state-space equivalence or board replay.
The concrete failure was accepting impossible interrupt state on restore.

## Which processor runs

The [configured build](reference.md#private-verification-build) uses the full
`src/burner/libretro/Makefile` (`Makefile.common`, `Makefile.all`, not
`SUBSET=neogeo`). The RTC patch does not change the CPU. Under FBNeo `src/`,
`burn/drv/neogeo/neo_run.cpp` opens Zet 0; `cpu/z80_intf.cpp` calls
`cpu/z80/z80.cpp` (`Z80Init`, `Z80Reset`, `Z80Execute`). `Z80Init` selects
normal op/CB/ED/XY/XYCB/extra tables, big flag tables and no contention.
MVS does not install MSX timing, a Spectrum ULA, a daisy chain or a custom
vector. Follow reset, not init: AF is zero, not Z set; IX/IY are FFFF,
PC/SP and interrupt latches clear, vector FF. `ZetReset` is not a clock reset.

The modified Rust port retains Juergen Buchmueller's Portable Z80 and
Eke-Eke's Genesis Plus GX credits, noncommercial terms and full notices in
[`src/z80.rs`](../src/z80.rs); see [component provenance](reference.md#board-diagnostic-provenance)
and [FBNeo terms](../LICENSE-FBNeo). No FBNeo implementation or tables
imported. `retroflux-cpu` still owns checked decode and `Word` arithmetic;
this machine owns timing, flag selection, state and bus effects.

## Dispatch and observations

FBNeo `EXEC` charges the table cost after opcode fetch, before ordinary
operands and I/O. `Z80::step` represents one `Z80Execute(1)` boundary, not
one T-state. Callback times below are non-contended software observations,
not a claim about physical pin timing.

| FBNeo path | Rust implementation and checks |
| --- | --- |
| `cc_op`, `cc_ex`, `op_*` | `toolkit.rs::base`, `base.rs`: byte/pair moves, ALU, exchanges, stack, ports, control, HALT. JR cc 7/12, DJNZ 8/13, CALL cc 10/17, RET cc 5/11. Untaken JP/CALL still read and latch WZ. PUSH high first; word transfers little-endian, wrapping. |
| `cc_xy`, DD/FD | `step`, `resolve_byte`, `move_or_halt`: last index wins; discarded prefixes cost 4 each. Index halves substitute except H/L beside displaced memory. Signed displacement wraps; indexed INC/DEC 23, indexed memory loads 19. ED ignores index. |
| `cc_cb`, `cc_xycb` | `cb`, `cb_result`: shifts, rotates, BIT, RES, SET. Register 8, (HL) BIT 12/modify 15, indexed BIT 20/modify 23. Indexed CB displacement and final byte precede charge, no additional refresh. Modify can copy to plain register. Preserve the pin's BIT **4** dispatch for aliases 70–75 and 77, not 76. |
| `cc_ed`, `cc_ex` | `ed`, `extended.rs`: pair arithmetic/transfers, IM and return aliases, NEG, I/R, digit rotates, ports, block operations. Undefined ED costs 8. Block I/O at 16 before optional 5; input uses old B, output decremented B. Repeats refetch ED, interruptible between iterations. |
| `Z80Init` flag tables, ALU and BIT helpers | `toolkit/arithmetic.rs`, `alu.rs`: exhaustive byte ALU inputs/carries and INC/DEC; selected pair boundaries (half carry at bit 11). CP X/Y from operand, BIT (HL) from WZ high, indexed BIT from address, SCF/CCF merge old X/Y with A. DAA, block parity and half-borrow cases sampled, not exhaustive. |

### Interrupts and snapshots

`Z80SetIrqLine`, `Z80Execute`, `take_interrupt` and `ZetSetIRQLine` distinguish
an edge from a level. `SendSoundCommandZ80` pulses line 20 hex (ACK then
NONE) when enabled. This is **not** `ZetNmi` or AUTO: no immediate run or
delayed cycle debt. One pending NMI wins over IRQ, exits HALT, clears only
IFF1, stacks the resume PC and costs 11 to 0066 without refreshing R.
`neogeoFMIRQHandler` drives the maskable level until cleared. Line FF is
not vector programming. With reset vector FF, IM0 and IM1 take 13 to 0038;
IM2 stacks before reading the wrapping word at I:FF and costs 19. IRQ clears
both IFFs and increments R. In all cases entry includes the first handler
instruction even when already over budget. HALT refetches its byte until
entry advances the stacked PC. EI inhibits one instruction, including all
prefixes. RETI restores IFF1 immediately; RETN waits until **after** the
next IRQ sample.

`ZetScan` and `NeoScan` split CPU, cycle, map and device state. Rust stores
architectural R (including the separately preserved high bit), WZ, shadow
registers, ticks, EI/RETN delays, HALT and pending NMI. The YM owns the IRQ
level. `State::decode` now rejects IFF1 set without IFF2, EI delay without
IFF1, or simultaneous EI and RETN delays. Before the fix even the first
case decoded successfully. NMI with IFF2 alone set is valid. No layout
change. The return-alias regression restores both before NMI and after
return: with IRQ asserted, RETN permits a reply at T40 before IRQ + LD A,R
ends at T62; RETI skips the reply and ends at T51.

## Board contract and limits

- `NeoZ80MapROM`, `NeoZ80SetBank*`, `neogeoZ80In/Out` and
  [`Ports`](../src/mvs/sound.rs): M1 below 8000 hex for the selected BIOS,
  RAM F800–FFFF, identical opcode/argument/data read maps. Preserve the full
  port: IN 08–0B selects 2/4/8/16 KiB windows at F000/E000/C000/8000 via
  the high byte, within 256 KiB. Restore banks before fetching. OUT 08/18
  enables/disables NMI. IN 00 acknowledges the latch; OUT 00 only clears
  its data. OUT 0C writes the reply and ends the Zet run, not the whole
  timer update. Pending commands mask reply bit 7. YM reads 04–06/writes 04–07.
- `neogeoSynchroniseZ80`, `BurnTimerUpdate` (`burn/timer.cpp`), `ZetRun`
  and `NeoFrame`: synchronize to integer main cycles / 3 **before** publishing
  a command or reading a reply. Keep overshoot across polls and frame carry
  (`ZetIdle`, `nCyclesExtra`); do not inject a timer IRQ mid-instruction.
  `Sound::sync` advances YM after each step. Separate sound tests exercise
  command/reply and timer crossing. CPU tests alone do not verify a combined
  command/deadline collision through a frame and restore on the real board.
- No additional CPU bus hook identified for this one-slot configuration.
  Other BIOS/slot support must handle board ROM selection and empty-slot
  BUSREQ idling in the board scheduler, not fabricate HALTs. Separate opcode
  encryption maps, contention and other boards' interrupt devices are not
  MVS requirements. Prefix-only memory deliberately yields after 64 KiB
  rather than following unbounded recursive dispatch.

## Recheck

```sh
cargo test --locked --offline --lib z80::
cargo test --locked --offline --lib mvs::sound::
```

`toolkit/tests.rs::every_byte_in_all_seven_opcode_spaces` checks 7 × 256 × 4
synthetic cases against existing per-space FBNeo digests (ordered callbacks,
relative ticks, final state). These are fixed observations, not newly
regenerated reference traces. `generated_fbneo_trace_including_every_callback`
checks the [short flat-RAM trace](cpu-traces.md). Neither tests all operand
combinations or proves cartridge, audio, restore or gameplay parity.
