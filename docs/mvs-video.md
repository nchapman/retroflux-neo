# MVS video: source comparison and limits

Target: single active cartridge, normal layers, software XRGB8888, 100% CPU
speed, libretro `USE_SPEEDHACKS`. Compared against libretro/FBNeo
`88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab` in the pinned source checkout.
Paths below are under `src/burn/drv/neogeo` unless noted. This is a
source-guided Rust implementation, not a hardware measurement. See the
[reference and rights notes](reference.md) and [full license](../LICENSE-FBNeo)
(Team FB Neo © 2004–2025, Final Burn © 2001 Dave, MAME and contributors;
`burn/devices/resnet.h`, Couriersud, BSD-3-Clause). No upstream tables,
media or recording inputs are needed for the device tests.

## Register and drawing order

- `neo_run.cpp`, `neogeoRead/Write{Word,Byte}Video`: reads repeat every
  eight bytes, writes every sixteen. The VRAM data port increments on
  write only. Its signed word step wraps within the selected 32K-word
  bank. Even byte writes duplicate both lanes, odd writes do not modify
  registers, and odd reads return `ff`. Status combines the line counter
  with the low three animation bits. See also `src/cpu/m68000_intf.h`,
  `SekCurrentScanline`.
- `NeoFrame`: 264 lines of 768 main CPU clocks, starting at physical line
  248. At elapsed line 16 the animation divider ticks unless frozen; it
  advances on **exceeding** the speed setting. At elapsed line 40 update
  palettes, clear with pen `fff`, then render sprite slices in physical
  rows `[16,240)`. A raster IRQ ends a slice five lines behind the current
  line. `NeoRenderText` overlays the whole frame once, after the remaining
  sprites. Vblank then asserts level 1. IRQ acknowledgement is a device
  write, not CPU interrupt entry.
- `NeoConvertIRQPosition`, `NeoIRQUpdate`, `NeoFrame`: two clocks per
  interval unit. A relative low-word write adds eight units, autoload
  adds one to the interval measured from the **deadline**, and vblank
  adds none. An invalid vblank conversion leaves a future timer alone;
  a relative deadline outside signed frame-cycle space is disabled.
  If a deadline remains overdue after firing, the ordinary loop runs to
  the next segment before checking again. This can reassert an acknowledged
  one-shot at line zero and again at display start. Polling on every CPU
  instruction must neither drop that deadline nor fire it continuously.
- `neo_palette.cpp`, `NeoPalWriteByte/Word`, `NeoUpdatePalette`, and
  `neogeo.cpp`, `NeoClearScreen`: changed pens convert immediately with
  the current shadow latch. Unchanged pens wait for the next full rebuild
  of both banks. Changing the palette does not refill an already cleared
  backdrop. The read mapping of the first page changes with the bank;
  higher read mirrors stay on bank zero, unlike writes.
- `neo_sprite.cpp`, `neo_sprite_render.h`, `NeoInitZoomROM`: 381 banks,
  chained X advance and inherited Y/height, cropped 304 or full 320,
  transparent pen zero, attribute flips and four/eight-frame animation.
  Checked all sixteen horizontal selections against the plot branches.
  In a strip larger than 32 tiles the speedhack tries just one extra
  shrunken copy. Entering the second half too early abandons the rest of
  that strip for this slice; a new slice can see it. The regression uses
  height 64, distances 383 and 384, not a captured game frame.
- `neo_text.cpp`, `NeoInitText` and `NeoRenderText`: standard 128 KiB S1
  and SFIX are unbanked. For a prepared 512 KiB game layer the row mode
  reads paired tables at VRAM words `7500`/`7580`; a valid selector
  consumes two displayed rows. Alternate mode reads six inverted two-bit
  selectors per word, beginning at `7501`, using the uncropped column.
  Cartridge remap clears the selector area. SFIX bypasses game banking.

## Wiring and remaining limits

The ordinary board path needs no API or snapshot layout change. The timer,
IRQ latches, animation, VRAM, palette bytes and selector already persist.
Segment suppression, partial drawing and converted colors are transient:
`vblank` ends the segment and `begin` reconstructs the display after load.
Driver settings are not guest state.

The following optional paths have device tests, **not** end-to-end driver
coverage. They default off; these are integration requirements, not claims
that the loader already selects them:

- Set `Video::line_by_line` before `begin()` each frame, including after
  restore, for the line-render profile. `NeoInit` selects it for `moshougi`,
  `neodrift`, `zedblade` and the `crswd2bl` family. With speedhacks, VRAM
  data words request a slice at the next line (six-line lag); status reads
  do not. The board byte handler must additionally set `video.dirty = true`
  on **any** video byte write, even an ignored odd byte, while retaining
  its even-only register write. The existing `poll` → `raster` call handles
  both causes. A simultaneous IRQ takes precedence. `Graphics::raster_adjust`
  is the optional positive line correction (`NeoInit`: 3 for `spinmast`).
- Supply prepared four-bank data and set `Graphics::alternate_text` for
  `HARDWARE_SNK_ALTERNATE_TEXT`; otherwise four-bank data uses row commands.
  This does not implement CMC extraction or add cartridge registrations.
- The optional `bstars`/`bstarsh` frame-wide bank cutoff computed by
  `NeoSpriteCalcLimit`, external blending tables and debug layer masks are
  not implemented. A chain with no initial anchor does not inherit static
  renderer locals from an earlier draw. The scheduler polls at CPU instruction
  boundaries, not a reproduction of every `SekRunAdjust` interaction.
  No claim of equality for pathological counter overflow in autoload loops.

## ROM-free checks

```sh
cargo test --offline --lib mvs::video
cargo test --offline --lib mvs::board::tests
```

The video tests include before/after raster palette changes, restore across
an armed deadline, rejection of stale deadlines, reset and freeze phase,
wrapped sprite slices and both fixed banking formats. Board tests exercise
port lanes, mirrors, palette selection and IRQ acknowledgement through the
bus. These checks are not cold-boot replay or gameplay acceptance.
