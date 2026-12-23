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

## Driver profiles and slice timing

`MainBus::new` calls `Graphics::configure` with the catalog ID. Of the
current registrations, `NeoInit` selects line rendering for `moshougi`,
`neodrift` and `zedblade`, and a **+3** line adjustment to the IRQ slice
end for `spinmast`. The `crswd2bl` family is not in this catalog.
`Video::begin_frame` applies the driver settings at display start, including
on the first frame after restore. No snapshot fields change: the timer,
IRQ latches, animation, VRAM, palette bytes and selector persist, but
partial drawing, segment suppression and converted colors are transient.

With `USE_SPEEDHACKS`, VRAM data words and **all** video byte writes (even
ignored odd bytes) request a line-mode sprite slice. Status reads do not.
At the next line boundary or timer stop the slice ends six lines behind the
current line. An eligible simultaneous IRQ wins and uses five lines instead.
A masked deadline can end a CPU run without asserting an interrupt.

`NeoFrame` initializes its line-mode last IRQ to one less than the timer at
display start. A replacement deadline earlier than that initial timer cannot
fire during this display. In particular, starting with `NO_IRQ_PENDING`
suppresses all new IRQs in the line loop, **not** the write-triggered slices.
After an IRQ the next deadline must be strictly later than the fired one.
This guard ends at vblank; the ordinary pre-display segments don't use it.

`neo_sprite.cpp` (`NeoSpriteCalcLimit`) optionally latches a single bank
cutoff from display-start VRAM. For each physical line 0–239, including the
hidden top rows, count up to 96 vertically overlapping banks, inheriting
Y and size across chains. X clipping, zoom and transparency do not affect
this count. Render every slice up to the highest qualifying bank on **any**
line, inclusive, using live sprite data. This is not a per-row draw quota.
The pin enables this only for `bstars` and `bstarsh`, neither registered
here. `bstars2` uses all 381 banks. The optional path is device-tested only.

## Remaining limits

- Four-bank game text needs prepared data and `Graphics::alternate_text`
  for `HARDWARE_SNK_ALTERNATE_TEXT`; otherwise it uses row commands.
  This does not implement CMC extraction or add cartridge registrations.
- External blending tables and debug layer masks are not implemented.
  An unanchored chain does not inherit static renderer locals from an
  earlier draw. Repeated `SekRunAdjust` calls within a single segment and
  pathological counter overflow in autoload loops lack parity evidence.

## ROM-free checks

```sh
cargo test --offline --lib mvs::video
cargo test --offline --lib mvs::board::tests
```

The video tests include before/after raster palette changes, restore across
an armed deadline, rejection of stale deadlines, reset and freeze phase,
masked and reprogrammed line deadlines, frame-wide bank cutoff, wrapped
sprite slices and both fixed banking formats. Board tests exercise
port lanes, mirrors, palette selection and IRQ acknowledgement through the
bus. These checks are not cold-boot replay or gameplay acceptance.
