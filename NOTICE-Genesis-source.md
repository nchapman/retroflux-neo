# Genesis Plus GX Rust port

Source notice from retroflux-genesis at
`4713de3f1a4f70e5087cd4d49ed01344845599e6`. The Neo diagnostic uses
only the MC68000 and Z80 portions, modified for arcade execution. Other Genesis
devices listed in the original notice below are not included. Preserve
the [unaltered Musashi notice](src/m68k/NOTICE) in source and binaries.
Keep the [Portable Z80 and GX notices](src/z80.rs) intact and retain
credits and change markings in each Z80 file.

Behavior and timing are ported from [Genesis Plus GX 1.7.4, revision
51348f65738b0c75f4b8b4488fbc67645e3769af](https://github.com/ekeeke/Genesis-Plus-GX/tree/51348f65738b0c75f4b8b4488fbc67645e3769af).
These are modified implementations in Rust, not the upstream release.

See [the complete upstream license and notices](LICENSE-Genesis-Plus-GX.txt).
The default terms prohibit sale and commercial use and require complete
corresponding source for redistribution of modifications, including components
used to build binaries subject to the stated system exception. File-specific
terms also apply. The Retroflux SDK notice is separate.

- System, memory, cartridge and I/O: `core/{loadrom,system,genesis,mem68k,memz80,io_ctrl}.c`, `core/cart_hw/{sms_cart,md_cart,sram}.c`, `core/input_hw/gamepad.c`, and `libretro/libretro.c`. Copyright (C) 1998–2003 Charles Mac Donald; (C) 2007–2019, 2007–2025, 2007–2026 Eke-Eke (Genesis Plus GX).
- CPU, video and sound: see individual Rust modules for upstream files, contributors, modifications and additional notices.
