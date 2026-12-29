# MVS cabinet wiring and persistent storage

The host selects wiring at load. By default
(`retroflux_ng_panel=auto`) a single cartridge gets the controls it was made
for, and a rack gets two joysticks. The fourteen
[frozen routes](lab-diagnostics.md) use standard wiring and
`retroflux_ng_card=disabled`.
A different wiring configuration requires a new session and a matching
snapshot. It does not authorize a new cartridge layout.

## Controls

RetroPad directions and B/A/Y/X drive directions and A/B/C/D respectively.
Select inserts a coin, Start starts, L is the cabinet's separate Select
line. On the first pad of each pair, R drives Service and L2 drives Test.
These supplemental bindings are host choices. The bus uses active-low
reads and latches contacts once per interval.

| Panel option | Physical wiring and host input |
| --- | --- |
| `standard` | Two joysticks. |
| `four-player` | Ports 3 and 4 on the second bank. Writes to `380061` and `3800e1` switch the entire bank, including coin and diagnostic lines. |
| `neotap` | The low and high three-bit selectors at `380001` independently choose a player for each socket and echo bit 2 onto Select. Hard DIP 3 is on, as in the pin. |
| `ftc1b` | Shared player-pair selector and button loopback. Hard DIP 2 (four players) is on, as in the pin. |
| `paddle` | Each port's mouse X or left stick decrements its encoder. Selector zero reads position, other selectors read the stick. |
| `trackball` | P1's mouse, left stick or D-pad increments two counters. The second socket carries mouse buttons and the two players' A/B buttons. |
| `mahjong` | Keyboard A–N and O/P/Q/R/S for Pon/Chi/Kan/Ron/Reach. Row selects 1, 2 and 4 on socket one. |
| `gambling` | Slot sense lines are not forced. R2, L3 and R3 drive operator, clear-credit and hopper-out contacts. This wiring also enables the extra RAM and input aperture below. |

The panel option selects electrical behavior, not a full peripheral driver.
The generic input descriptors advertise the default two pads. Host device
availability and binding support vary. `mise run probe` [compares](quality.md#generated-programs-against-fbneo)
each panel's ports and strobes with the pin. FBNeo's frontend gives no way to
press the mahjong keys, Service, Test, the gambling contacts, or Select on the
gambling and trackball sets, so those are only device-tested. That is not gameplay verification for these panels.

## Cabinet output latch

`WriteIO1` stores the complement of each byte written to `380041`.
`NeoScan` preserves it and `neogeoReset` leaves it alone. It occupies
one byte of trailing snapshot padding (zero for older states). The pin
comments out the display transfers and feedback at `380031`, so this
does not advertise a host-visible marquee or numeric display.

## Gambling cartridge wiring

This panel changes the **save size and cartridge map**. Keep its saves
separate. `NeoMapActiveCartridge` maps another 8 KiB of battery-backed
RAM at `200000–201fff`, independent of the motherboard write lock.
The remaining data aperture reads open except for the active-low contacts
at `280001` and status 3 at `2c0001`. The corresponding even word reads
zero-extend, unlike two byte reads. Opcode fetches above RAM retain the
program mapping. The contacts here are the pin's `NeoButton2` byte
(coin/service and operator switches, **not** player two's stick).

An aligned long at `201ffe` uses a single direct mapping in
`m68000_intf.cpp`. The low word reaches the next allocation in
`neo_run.cpp` (`RAMIndex`), the first two card bytes, even though a
separate word at `202000` reads open. Without a mounted card those two
bytes are volatile snapshot state, not an extra host save region.
The V-Liner boards use this wiring. Their coin inputs are not connected to
`320001`, where the usual coin and service bits read as released.

## Memory card

**Back up existing saves before changing the card option.** Disabled uses the
original 65,536-byte backup RAM. Enabled appends a 131,072-byte card image
to the same host save region. The full image is 196,608 bytes. The
gambling profile inserts 8,192 bytes after motherboard SRAM and before
the optional card, for 73,728 or 204,800 bytes respectively. The first
64 KiB keep their original offsets. Use separate host saves for these two
sizes. This raw layout is not FBNeo's on-disk memory card file format.

`normal` connects odd addresses only. `1mbit` connects both lanes. Append
`-protected` to either value for read-only guest access. The entire image,
including disconnected bytes, survives a round trip. Card data mirrors
through `800000–bfffff` every `20000` hex bytes. SRAM write protection
does not gate the card. Presence and write enable drive bits 4–6 of
`380000`. Reset does not eject or clear storage. Restore persistent bytes
before loading a volatile checkpoint. Live insertion and ejection are not
offered by the adapter.

## Source and checks

Team FB Neo and contributors, [pinned source and terms](reference.md).
See `burn/drv/neogeo/neo_run.cpp`: controller setup in `NeoInit`,
`NeoStandardInputs`, `NeoFrame`, `ReadInput1/2/3`, `WriteIO1`, the card
byte handlers, `neogeoReset` and `NeoScan`. See `d_neogeo.cpp` for DIP
bits and input tables, `cpu/m68000_intf.h` for split big-endian word
transfers and `burner/libretro/retro_input.cpp` for relative axis scaling.
The controller latch, bank and fractional positions are volatile. Card
contents and SRAM belong to the host.

```sh
cargo test --locked --lib mvs::board::tests
cargo test --locked --test snapshots --test adapter
```
