# MVS 68000: CPU and Sek boundaries

Reference: [libretro/FBNeo 88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src).
Paths below are relative to its `src/`. This is a comparison to **the configured
emulator**, not a claim about physical 68000 behavior. See [component terms](cpu-traces.md#file-review-and-limits): Karl Stenerud's Musashi 3.32, via Eke-Eke's
Genesis Plus GX fork, noncommercial, retain the [embedded notice](../src/m68k/NOTICE)
and GX terms. No FBNeo code imported or linked into the Rust core.

## Which CPU runs

`burner/libretro/Makefile.neogeo` selects `cpu/m68000_intf.cpp`,
`cpu/m68k/m68kcpu.c` and generated `m68kops.c` (`m68kmake.c` + `m68k_in.c`).
`m68000_intf.h` enables Musashi; the libretro build here does not select the
optional A68K assembler. `burn/drv/neogeo/neo_run.cpp` initializes Sek CPU 0
as `0x68000`. Cartridge `NeoSekRun` calls `SekRun`, which calls `m68k_execute`,
not `m68k_executeMD`. `m68kconf.h` enables prefetch, separate program reads
and interrupt acknowledge, disables trace exceptions and address errors.
The MVS path does not install the CD interrupt callback. Sek defaults allow
TAS writes; RESET instruction, RTE and CMPI.L callbacks have no board effect.

## Coverage and evidence

Run `cargo test --locked --lib m68k::tests::` for the permanent ROM-free
regressions. [CPU traces](cpu-traces.md) describe the separate short native
probe and its one-cycle call convention.

| Source paths and families | Rust checks and observations |
| --- | --- |
| `m68kcpu.c` reset, `m68kcpu.h` immediate reads, EA and stack helpers | `ea.rs`, `reset_prefetch_and_checkpoint_preserve_next_bus_access`, soft reset, odd PC/stack, byte A7 stride, brief index and PC base. SSP then PC then word at 8, no reset charge. Preserve CCR on reset. Mask bus addresses to 24 bits, not register values. |
| `m68k_in.c` lines 0–3, 4 | `decode.rs`, `control.rs`: immediate/bit/MOVEP, MOVE/MOVEA, unary, control, MOVEM, CHK, privileged and status operations. Tests distinguish ordered operands, reversed predecrement word stores, stack selection and faulting vs resume PC. |
| Lines 5–7 | Quick arithmetic, Scc/DBcc, branches, BSR and MOVEQ. Tests enumerate conditions over NZVC, displacement consumption, DBRA expiry, return address, and self-branch budget. `ff` is a byte displacement here. |
| Lines 8, 9, B–E | `alu.rs`, `decode.rs`: logical, compare, ADD/SUB including X and address forms, decimal, EXG, multiply/divide, shifts and rotates. Tests cover carry/borrow, signed overflow, sticky Z, valid packed BCD plus selected invalid digits, divide exceptions, count zero and full rotations. Keep `retroflux_cpu` width-specific arithmetic and decoder. No evidence for changing these flags. |
| Illegal encodings, lines A/F, cycle tables | `timing.rs`, `base_cycles_and_illegal_encodings_match_fbneo` (per-line normalized cost digests), `every_encoding_executes_or_vectors_and_advances_time`, exception and MOVE16 tests. Preserve the shared table's zero-cost `f620`–`f627`, illegal `f518`, fixed MUL/DIV and per-register MOVEM/per-count shift costs. |
| `SekScan`, `m68k_context_size_no_pointers` | Reference saves CPU context separately from pending lines and board cycle state. Rust serializes architectural registers, inactive SP, prefetch, STOP, sampled IRQ and ticks, not native pointers. Tests restore a stale prefetched opcode and held level 7, and reject an invalid level. No cross-emulator state format. |

### One-off differential sweep

Compared the pinned C core directly to the production Rust module on a
synthetic flat bus, independently initialized on both sides. **16,777,216
matching call results, 0 differences** (65,536 opcodes × 256 seeds) after the
bus change. Compared cycles, PC, SR, D0–D7, A0–A7 and a 32-bit rolling digest
of ordered access kind, 24-bit address, written value and relative tick.
Not a proof of memory equality: no separate read-value or inactive-SP
comparison, digest collisions possible. No media, game input or recording.

Reconstruction details for the disposable probes:

- Use the C build flags from `tools/cpu-trace/run.py`, default Sek callback
  effects above, no IRQ, `m68k_execute(1)` versus `step`. Split longs into
  ordered words; alias program/data. Start the access digest at zero **after**
  reset. For each field multiply by 37 then add the field modulo 2³²; kinds
  byte read, word read, byte write, word write = 0 through 3, read value field 0.
- For each seed byte `s`, fill 4097 bytes with `s` (word starts masked by
  `0xfff`, one extra byte for odd words). Big-endian reset SSP `0x800`, PC
  `0x100`; opcode at `0x100`, NOP at `0x104`. Set USP `0x680`, CCR `s & 31`,
  supervisor iff bit 5 is clear, interrupt mask 0. Dn = `s * 0x01010101 +
  n * 0x23456789` modulo 2³². An = `0x300 + (8+n)*64` for n = 0…6.
- This samples correlated operands, not all operand pairs or multi-instruction
  histories. It **cannot** detect fetch/data aliasing, long-handler selection,
  IRQ scheduling or actual cartridge behavior. Those need separate checks.

## Differences fixed at the CPU/bus boundary

`m68kconf.h` maps immediate and PC-relative reads to `M68KFetch*`. `SekMapHandler`
can replace `MAP_READ` without `MAP_FETCH` (e.g. `fatfury2InstallHanders`,
`kogInstallHandlers` in `burn/drv/neogeo/d_neogeo.cpp`). Previously the CPU
used data reads even for reset and opcodes. With an overlaid data word `abcd`,
reset incorrectly loaded both SSP and PC as `abcdabcd`. The CPU now routes
prefetch (including reset and extension words), PC-displaced/indexed operands
and PC-relative MOVEM through `Bus::fetch8/16/32`. Address-only LEA/JMP/PEA
do not read the target. See `reset_and_program_operands_bypass_the_data_overlay`.

Sek's `ReadLong`, `FetchLong`, `WriteLong` select a mapping at the starting
address. Even default handler macros in `m68000_intf.h` call the **same**
handler for both words. The CPU used to force two independently mapped word
calls, bypassing any long handler. `irq_uses_data_long_handlers_for_vector_and_stacked_pc`
failed at the vector (wrong PC and 48 instead of 56 cycles). Data longs now
use `Bus::read32/write32`, including exception vectors and stacked PC. The
explicit low-word-first MOVE.L and MOVEM.L predecrement stores remain two
word calls as in `m68k_in.c`, despite generic PD simulation being off.

## IRQ timing and board transfers

- `NeoIRQUpdate` and the frame loop drive held ACK levels (cartridge vblank 1,
  raster 2). Sek acknowledge autovectors and does **not** clear ACK. Software
  updates the pending sources; Sek has one current line, not an implicit
  highest-level arbiter. `m68ki_exception_interrupt` wakes STOP, acknowledges,
  saves old SR, clears T, selects supervisor SP, raises mask, reads the vector
  (zero target falls back to vector 15), stacks PC then old SR and charges 44.
  Entry at call start still executes the first handler opcode. Full SR writes
  poll synchronously before the opcode base cost. `rte_reenters_a_held_mvs_irq_until_software_acknowledges`
  checks entry + immediate reentry + RTE = 108 cycles. Level 7 edge tests are
  generic CPU coverage, not evidence of an MVS level 7 source.
- `m68k_execute` checks IRQ at **call entry** and SR loads, not on every loop
  iteration. `run_slice` does the same. STOP and idle BRA/JMP consume the
  remaining budget before their base cost. `Boot::run_to` bounds each call
  by the next segment or timer, including masked deadlines. Enabling a
  pending timer or writing a relative reload subtracts the difference
  between segment and deadline from the current budget (`SekRunAdjust`).
  An exhausted budget returns after the current instruction.
- The proposed CLR.B encoding `42fa` has reserved size bits. Both it and
  actual PC-relative CLR destinations (`423a`, `427b`) take vector 4 in
  34 cycles before operand dispatch. MOVE destinations are validated by
  the high ten bits (`GROUP[op >> 6]`), not the low source column. The
  extension-fetch boundary test also checks `35c0` and `37c0`, as well as
  `50fa`, `e0fb`, `d13a` and `08fb` (condition, shift, add and bit families).
  The review concern about reaching `store(Ea::Value)` overlooks the
  `timing::cycles` guard **before** `execute` in `M68k::dispatch`. The pin's
  `m68k_in.c` alterable masks exclude the two PC-relative forms. The
  regression checks vector 4, the 34-cycle charge and no extension refill,
  not just the absence of a panic. `every_encoding_executes_or_vectors_and_advances_time`
  also checks all 65,536 opcodes against the illegal-vector bus sequence.
  Making those operands writable would break the pinned behavior.
- `m68000_intf.cpp` (ReadLong, FetchLong, WriteLong) selects one mapping
  for an even long. `MainBus` follows contiguous physical bytes across the
  P-ROM window, two vector copies, BIOS padding, palette, work RAM and
  backup RAM. See `neo_run.cpp` RAMIndex, ROMIndex, MapVectorTable and
  NeoMapActiveCartridge. The Z80 RAM immediately follows work RAM. Handler
  writes keep the original bank, palette, video, SRAM or card device.
  SRAM word writes use raw offsets; palette words drop address bit zero.
  Predecrement stores still issue two separate words in reverse order.
  Generated transfer tests live in `src/mvs/board/tests/transfers.rs`.
  These checks do not establish behavior for nonstandard cartridge maps.
- A handler chosen by an odd first address also supplies the second byte. An
  odd word at the end of unmapped space reads `ffff` and an odd write there
  stops, instead of reaching the next device. An odd long in directly mapped
  memory is four separate byte reads. `mise run probe -- edges` compares
  transfers across region boundaries with the pin. It skips the first 16 bytes
  of work RAM and its mirrors, which hold the results.
- One difference is deliberate. The pin's SRAM handler (`neogeoWriteWordSRAM`)
  writes an odd word at `d0ffff`, or a mirror of it, one byte past the 64 KiB
  array, into the next allocation. Rust does the same when a card or the
  gambling RAM follows, and otherwise drops that byte.
