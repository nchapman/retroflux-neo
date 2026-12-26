# MVS cartridge slots and firmware

A normal game ZIP still loads one cartridge. To populate a rack, use a
single ZIP with two to six complete, self-contained game ZIPs as entries.
Use exact root names `slot1.zip` through `slot6.zip`. Slot 1 and at least
one other are required. No manifest, directories or other entries. Omit
a number to leave a hole. Every child must independently pass the normal
[cartridge checks](mvs.md#cartridge-coverage). Children cannot themselves
be racks. The host reads in memory only, checks headers, sizes and CRCs,
and caps each child at 128 MiB and the container at 769 MiB. A game with its
own system ROM (`irrmaze`) can only run alone.

Both hosts use this convention. It is a Retroflux transport, not a claim
about the FBNeo frontend. Use the standard panel. The guest BIOS interprets
the two Select contacts and issues the actual slot strobe. The parent
system uses 320×224, 4:3, independent of individual cartridge widths.

| Highest occupied connector | Board | `300081` bit 6 | `320001` bit 5 |
| --- | ---: | ---: | ---: |
| 1 or 2 | 1 or 2 | 0 | 0 |
| 3 or 4 | 4 | 1 | 0 |
| 5 or 6 | 6 | 1 | 1 |

## Firmware

`neogeo.zip` is read from the game's own directory or, if it isn't there, from
the host's system directory. As in FBNeo, chips are matched by size and CRC and everything
else in the archive is ignored. Three chips are required: `sp-s3.sp1`
(`91b64be3`), `sm1.sm1` (`94416d67`) and `sfix.sfix` (`c2ea0cfd`).

`retroflux_ng_bios` is a startup option. The default `asia-europe-v6`
matches the frozen routes. The others are FBNeo's remaining original MVS
BIOSes and the Universe BIOS versions it runs on MVS hardware;
[socket identities](../src/catalog.rs) list them all. If the chosen chip is
absent, the core uses the first one present from the same group (Asia/Europe,
USA, Japan or Universe), then the default. A snapshot belongs to the BIOS
that actually ran.

A CRC identifies a chip but doesn't authenticate it. As with a game ZIP, a
crafted `neogeo.zip` can run its own code on the emulated machine.

Differences from FBNeo:

- AES, development, Deck and NeoOpen BIOSes are unsupported.
- One `neogeo.zip` is used. Chips are never combined from two of them, or
  taken from a game ZIP, and `system/fbneo` isn't searched.
- The file must not be a symbolic link.
- If two entries have the very same name, only the last is seen.
- libretro hosts report that validation failed, not which chip is missing or
  that another BIOS was substituted. Native callers get the missing chips.

The setting does not populate connectors. For example `usa-v5-4` selects
the four-slot US system ROM; slot 3 or 4 must still be populated for the
hardware to report four slots.

At index zero SM1 is checked but not mapped. On older configurations
`3a000b` selects board text and maps SM1 at Z80 `0000–7fff`; `3a001b`
restores game text and M1. The four upper bank windows, Z80 registers
and work RAM are unaffected. Reset starts with M1.

## Bus and continuation

Writes to `380021` are zero-based. An invalid number selects the first
connector. A populated selection first synchronizes the old Z80, rebinds
the program, graphics, M1 and sample regions and reinstalls default banks.
A repeated selection also remaps. BIOS, SFIX, work RAM and SRAM belong
to the motherboard. Empty positions expose the BIOS reset vectors, zero
the rest of the first KiB and return open bus elsewhere in the cartridge
windows. They hold Z80 BUSREQ without replacing the previous sample ROMs.

Reset retains the selected connector. Snapshots record the ordered
cartridge identities including holes, selected slot, last populated slot
and BIOS index. Validate all before changing mappings. Restore must not
issue another hardware strobe, which would erase bank choices and VRAM
selectors. This explicit topology check extends the pin's `NeoScan`;
these are not cross-emulator states. The original one-slot, BIOS-zero
encoding consumes zero padding for its new configuration fields.

## Evidence

Source: Team FB Neo and contributors, [pinned revision and terms](reference.md),
`src/burn/drv/neogeo/d_neogeo.cpp` (BurnDrvNeoGeoMVS, neoFakeDIPList,
neogeoRomDesc) and `neo_run.cpp` (NeoInit, NeoLoad68KBIOS, NeoFrame,
NeoUpdateVector, MapVectorTable, NeoMapActiveCartridge, NeoZ80MapROM,
WriteIO1, neogeoReset, NeoScan). Tests use generated media and programs:

```sh
cargo test --locked --lib -- media::tests mvs::board::tests::slots mvs::sound:: mvs::video::
```

These tests do not establish gameplay parity on a multi-slot cabinet
or another BIOS. FBNeo's libretro build can't load a multi-slot cabinet, so
slot switching has no binary comparison. `mise run probe -- firmware` compares
ten other one-slot BIOS positions. All fourteen frozen recordings exercise one slot and index 0.
