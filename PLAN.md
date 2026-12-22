# Retroflux Neo — FBNeo arcade port

The project covers FBNeo arcade boards, including Neo Geo, Capcom CPS,
Sega, Konami, Cave and Toaplan. Organize coverage by hardware family and
driver variant, not by title count. Keep firmware, memory maps, controller
layouts and clock policies specific to the hardware that needs them.

See the [proposed architecture](docs/architecture.md) for machine boundaries,
CPU reuse decisions and implementation gates across the first families.

## First experiment: Neo Geo MVS

Match the pinned software FBNeo core, including its quirks, from cold boot
through a reviewed event. Follow [port verification](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/docs/port-verification.md).
The synthetic SDK fixture still rejects games.

### MVS reset probe

With authorized files from the [two pilots](suites/gameplay/README.md),
run once for each parent. Use the reviewed parent and firmware hashes;
member CRC checks identify a layout, not a trusted archive.

```sh
mise exec -- cargo run --locked --release --features diagnostics --example mvs_reset -- "$PARENT" "$BIOS"
```

The diagnostic validates the complete parent and the three required board
members, assembles the 68000 program and checks reset SSP, PC and first fetch.
Both private parents reached the Europe/Asia v6 BIOS entry. It does **not**
execute that instruction, render a frame or run through the SDK adapters.
Only the selected BIOS payload is backed; the rest of the BIOS aperture and
non-ROM devices are not modeled yet. No game data is written.

The [first CPU comparisons](docs/cpu-traces.md) show that the guest CPUs
cannot be dropped in unchanged. Next: test the remaining fault, interrupt
and budget cases and complete the [CPU reuse gates](docs/architecture.md#timing-and-cpu-reuse) before wiring
a processor. Exercise a generated fixture across both adapters before
enabling game content. Keep the fixed RTC epoch verification-only.

### Metal Slug pilot handoff

- **This pilot only:** Neo Geo MVS, one slot, P1 digital, Metal Slug parent. Exclude
  AES, CD, other boards, clones, other regions, UniBIOS, linked/multi-slot
  cabinets, unusual peripherals, multiplayer, cheats and ROM patches. Port
  maintainer reviews scope and pin changes; independent replay reviewer pending.
- **Reference:** libretro/FBNeo `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`
  plus the [published calendar patch](docs/reference.md#private-verification-build).
  [Source map and license constraints](docs/reference.md). [Private build pin](retroflux.toml)
  for macOS arm64 only; no redistribution.
- **Start:** Europe/Asia v6 MVS BIOS, clean storage, card disabled, default
  DIPs, Classic P1, P2 idle. [Preset](suites/gameplay/presets/mvs.json)
  requests normal CPU speed, native refresh, no fixed skip, 48 kHz audio.
  In verification only, start the RTC at 2018-06-01 00:00:00 (Friday),
  then tick from emulated cycles. No initial save state. Confirm the BIOS
  selection and resolved settings before acceptance.
- **Step:** frame 0 is loaded, before input. One Lab step is one `retro_run`.
  Track the input latch, 12 MHz 68000 cycles and synchronized 4 MHz Z80,
  raster/vblank IRQs, sprite/fix output and YM2610 drain. `NeoFrame` budgets
  from 15625 / 264 Hz and carries CPU excess cycles into the next frame.
  Check actual presentation (driver declares 304×224, 4:3), duplicates and
  stereo sample counts. The wrapper rounds an audio segment per step and
  reports its rate using the core's centi-Hz timing, not necessarily 48000.
- **Suite:** `mvs-pilot-04` is a private diagnostic, not the proposed
  `mvs-v1` acceptance suite. Mission 1, bridge contact and respawn verified. [Setup, generation, review and replay](suites/gameplay/README.md).
  Reuse an approved lock if supplied; never regenerate a missing asset.
- **Oracle and gap:** reference self-run: 1 matched, 0 differing, 0 blocked
  through frame 5,120 (video, audio, AV timing/geometry and system RAM).
  No candidate comparison yet. Keep all channels and shutdown checks.
- **Integration:** `mise run check` and export conformance cover the starter
  only. Native/export parity, cross-restore, reset, NVRAM ownership and disk
  persistence, RTC, invalid-state rejection and performance are unmeasured
  for MVS. Test separately; never compare opaque states between emulators.
- **Next test:** isolate clock rollover in a generated fixture. Reuse the
  frozen inputs for verification. The model did not defeat an enemy and
  advance past the bridge crate; that coverage remains open.
