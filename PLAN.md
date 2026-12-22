# Retroflux Neo — first experiment

Match the pinned software FBNeo core, including its quirks, from cold boot
through a reviewed event. Follow [port verification](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/docs/port-verification.md).
This milestone prepares recording only. The synthetic bar rejects games.

## Handoff

- **Scope:** Neo Geo MVS, one slot, P1 digital, Metal Slug parent. Exclude
  AES, CD, other boards, clones, other regions, UniBIOS, linked/multi-slot
  cabinets, unusual peripherals, multiplayer, cheats and patches. Port
  maintainer reviews scope and pin changes; independent replay reviewer pending.
- **Reference:** libretro/FBNeo `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`.
  [Source map and license constraints](docs/reference.md). Binary SHA-256,
  host, compiler, flags and build notices pending; no binary authorized.
- **Start:** Europe/Asia v6 MVS BIOS, clean storage, card disabled, default
  DIPs, Classic P1, P2 idle. [Preset](suites/gameplay/presets/mvs.json)
  requests normal CPU speed, native refresh, no fixed skip, 48 kHz audio.
  Check resolved settings, actual BIOS and clock stability before acceptance.
- **Step:** frame 0 is loaded, before input. One Lab step is one `retro_run`.
  Track the input latch, 12 MHz 68000 cycles and synchronized 4 MHz Z80,
  raster/vblank IRQs, sprite/fix output and YM2610 drain. `NeoFrame` budgets
  from 15625 / 264 Hz and carries CPU excess cycles into the next frame.
  Check actual presentation (driver declares 304×224, 4:3), duplicates and
  stereo sample counts. The wrapper rounds an audio segment per step and
  reports its rate using the core's centi-Hz timing, not necessarily 48000.
- **Suite:** proposed `mvs-v1` / `mslug-mission1`; no approved lock, hashes,
  reached events or steps. [Setup, generation, review and replay](suites/gameplay/README.md).
  Reuse an approved lock if supplied; never regenerate a missing asset.
- **Oracle and gap:** self-replay unrun; 0 matched, 0 differing, 1 proposed
  pilot blocked. Require exact video, audio, AV timing/geometry, system RAM
  and shutdown from load to endpoint. No first difference or last match yet.
- **Integration:** `mise run check` and export conformance cover the starter
  only. Native/export parity, cross-restore, reset, NVRAM ownership and disk
  persistence, RTC, invalid-state rejection and performance are unmeasured
  for MVS. Test separately; never compare opaque states between emulators.
- **Next test:** confirm observed boot mode, initial system bytes and first
  frame/sample counts on fresh reference instances; then verify credit →
  Start → controlled movement and enemy defeat, not the attract sequence.
