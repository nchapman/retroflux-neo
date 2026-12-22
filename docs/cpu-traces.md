# CPU reuse gate: compare the backends before wiring the board

**Decision: don't link the Genesis machine or reuse either CPU unchanged.**
Their tested register operations overlap, but their bus timing and interrupt
boundaries are observably different. Use separate arcade execution policies.
These are direct processor tests, not Rust candidate parity or evidence that
all instructions, address faults or interrupt modes agree.

## Reproduce locally

Use trusted clean checkouts of [libretro/FBNeo](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src/cpu)
and `retroflux-genesis` at `4713de3f1a4f70e5087cd4d49ed01344845599e6`.
This compiles and runs native code, including the guest's build dependencies.
Use a little-endian Unix machine with C and C++ compilers, Python 3 and the
Genesis lockfile dependencies cached. From the port root:

```sh
mise exec -- python3 tools/cpu-trace/run.py "$FBNEO_SOURCE" "$GENESIS_SOURCE"
```

The runner checks tracked revisions and diffs, not the trustworthiness of
untracked files or build configuration. Use only reviewed trees. It builds
the FBNeo backends directly, asks Cargo for the locked Genesis dependencies
offline, and compiles the guest modules in place via temporary symlinks.
No ROMs, firmware, user configuration, model service or gameplay are used.
Keep local binaries private. The generated flat RAM is **not** an MVS map.
The standalone probes bypass FBNeo's `Sek`/`Zet` board wrappers, so account
for their cycle carry and line behavior separately when wiring a board.

Each `s` boundary is reset or a **call**, not necessarily one instruction.
Request one cycle from FBNeo; step once in Genesis. Divide the Genesis
master timestamps by seven or fifteen, not by the video frequency. Report
relative ticks and bus transactions (`r`/`w` memory, `I`/`O` ports, `i`
interrupt acknowledge, `b`/`B` 68000 bytes). Decompose long transfers into
ordered words in the test bus. The runner rejects changes to the selected
observations; a successful exit means it reproduced **differences**.

## Observed at the pins

| Generated boundary | FBNeo | Genesis |
| --- | --- | --- |
| 68000 reset | Reads words at 0, 2, 4, 6 and 8 (prefetch); no charged execution cycles | Same reads; 40 cycles |
| Lower mask, MOVEQ, ADDQ, word and long stores | 16, 4, 8, 12, 24 cycles; writes 4, `0x1122`, `0x3344` | Same ordered accesses and relative times |
| NOP calls 12 and 44 | 4 cycles each | 6 cycles each due to refresh |
| Level 2 before call 45 | Acknowledge, vector, stack; handler fetch at tick 44, first NOP included, 48 cycles | Same vector and stacked PC; 56 cycles at this phase, first handler fetch next call |
| Z80 load SP, load A, OUT, IN, store, EI, HALT | 10, 7, 11, 11, 13, 4, 4 cycles. First opcode read at tick 0 | Same totals, ports and data, but first opcode read at tick 4 |
| IRQ pending before EI | HALT executes before IRQ. Return PC `0x000e`, handler `0x38` NOP included: 17 cycles | Same saved PC; 13 cycles, handler on next call |
| NMI before call 10 | Return PC `0x003a`; 15 cycles including NOP at `0x66` | Return PC `0x0039`; 11 cycles, handler on next call |

The NMI stacks different PCs because the IRQ calls retired different amounts
of work, not because of a demonstrated RETN bug. The Z80 test uses the reset
vector byte `0xff`; it cannot validate an arbitrary external interrupt vector.
Test that separately before using it for e.g. Pac-Man. The MVS FM interrupt
line in `neogeoFMIRQHandler` does not itself establish the vector byte.

For the next implementation, preserve a run-to-budget operation that can
overshoot and finish the first handler instruction, rather than applying a
constant cycle correction to individual guest steps. Do not insert Genesis
DRAM refresh or E-clock waits. Verify data faults, IRQ timing on SR writes,
stop/wake, vector selection and sound-command boundaries with further probes.
Trace from `m68k_pulse_reset` and `m68k_execute` in `m68k/m68kcpu.c`,
`Z80Execute` in `z80/z80.cpp` and the board-facing interfaces in
`m68000_intf.cpp` and `z80_intf.cpp`.

## File review and limits

The trace tool still builds both Genesis CPUs unmodified in a private
noncommercial comparison. Separately, Neo's [board diagnostic](reference.md#board-diagnostic-provenance)
now uses a local fork of the reviewed 68000 and Z80 files. No CPU has been
extracted into a shared library or shipped. [FBNeo notices and restrictions](reference.md#terms-before-implementation-or-redistribution)
apply to the pinned source, including the CPU-specific notices. The generated
programs and diagnostic buses are new. This review is not release clearance.

| Genesis files under `src/` | Provenance and obligations to preserve |
| --- | --- |
| `m68k.rs`, `m68k/NOTICE` | Musashi 3.32 by Karl Stenerud via Eke-Eke's Genesis Plus GX `51348f65738b0c75f4b8b4488fbc67645e3769af`. Retain the unaltered notice in source and binaries, including its embedded form. Noncommercial only under supplied terms. |
| `m68k/alu.rs`, `control.rs`, `decode.rs`, `ea.rs`, `timing.rs`, `tests.rs` | Treat arithmetic, control, decoder, address modes, folded timing tables and behavioral tests as parts of the same port, not MIT toolkit files. Preserve GX credits, conditions and complete corresponding source obligations for modified redistribution. |
| `z80.rs` | Juergen Buchmueller's Portable Z80 with GX changes. Noncommercial, retain full notice and credit, mark changed files. Notice reserves retroactive changes. Keep both full upstream notices in this file. |
| `z80/alu.rs`, `base.rs`, `extended.rs`, `tests.rs` | Same terms. Marked each file, including behavioral tests, as modified for Neo; preserve module credits and full parent notice. |
| `z80/toolkit.rs`, `toolkit/arithmetic.rs`, `toolkit/tests.rs` | These particular CPU patterns, arithmetic and tests belong to the licensed port, not to the SDK. Preserve Buchmueller and GX credit, per-file modification headers and complete corresponding source obligations. |

Keep `NOTICE-Genesis-Plus-GX.md`, `LICENSE-Genesis-Plus-GX.txt` and the
component notices together when assessing reuse. The package license file
alone is not the Musashi notice. Do not change the guest, repin the SDK or
move these components into the MIT toolkit on the strength of these probes.
