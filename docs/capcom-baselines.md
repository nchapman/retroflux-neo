# CPS-2 and CPS-3 reference boots and device media

> Historical arcade work. For current scope and coverage see [Neo Geo MVS](mvs.md#cartridge-coverage).

The reference runs games. The Rust probes below run generated programs with
device media. See the [CPS-2](cps2.md) and [CPS-3](cps3.md) comparisons.

## CPS-2 and CPS-3 reference baselines

The [pinned RTC build](../retroflux.toml), default DIPs, Classic pads and the
same five [options as CPS-1](../suites/gameplay/presets/cps1.json) booted
each parent in isolation, without external firmware. These tests use
**no player inputs**. They are neither gameplay nor Rust parity. Short
names and controls follow `capcom/d_cps2.cpp`, `cps3/d_cps3.cpp` and
`burner/libretro/retro_input.cpp` at [the reference revision](reference.md).

| Parent | Europe revision | SHA-256 of private archive | Classic pad |
| --- | --- | --- | --- |
| `avsp` | 940520 | `071eec705cb1f9fed8c5f54684e5946e4a1502006b4511575a42134ff5197aec` | Y attack, B jump, A shot; 3 players |
| `sfa3` | 980904 | `48b1bc6f4ea7553b5331d22bdf040cff4ffd867ef6c9220faf6cf1f7799cc3ce` | SF layout |
| `redearth` | 961121 | `26beb691702dc9b31303a9bc021dfe4421a064b4a15bf7a421c37459717856f4` | SF layout |
| `sfiii3` | 990608 | `8b9a0002654f289e37f58c3e26bb4111fde105e75a0834c80fa2e660f4b116d8` | SF layout |

Select inserts a credit; Start and D-pad per player. SF layout: two players,
Y/X/L punches and B/A/R kicks in increasing strength. Both CPS-3 parents
contain a 512 KiB BIOS. SHA-256 of the uncompressed firmware:

- `redearth`: `237c6a50268dcbaae2d21fb577e94f385a54a9064a051d4e7f1c20417f6bba9b`
- `sfiii3`: `17a2364368d57f816f1c04b984df88b44e02225201dc5c8478964319585a3d3f`

Run twice in separate processes with one parent and fresh empty system and
save directories per launch. With the pinned SDK, collect `Capture` video,
audio and AV plus the entire libretro system RAM every step. Run 5,120
steps, call reset, run another 5,120. Both launches matched at every
step for every parent. Step one had no video payload; keep the step.
CPS-2 exposes 65,536 bytes of system RAM and 805 stereo pairs per step;
CPS-3 exposes 524,288 bytes and 806 pairs. Alien vs. Predator stayed
silent throughout; the others produced nonzero samples.

| Parent | Distinct video payloads cold / reset | SHA-256 of 10,240 step records |
| --- | ---: | --- |
| `avsp` | 1,603 / 1,605 | `c06ff1092b494e586fd5bd3701495fd323b2eae12832a9bea930ca2123095954` |
| `sfa3` | 3,391 / 3,265 | `96f1a8fddd9ce7d3abc956c3736f15a7439c8e68b8281aac1758d07d58a5592a` |
| `redearth` | 3,172 / 3,174 | `674f6354de56286e77815b9fe8b39ae1c8ee88d30a4b015aa04d09cdd653d590` |
| `sfiii3` | 2,895 / 2,898 | `494437dec3d9b9273498a599a4019c9316dc2535578bb25df6c417ab4b258148` |

Each step record concatenates four raw BLAKE3 digests in the order above.
Hash present AV as byte 1 followed by the metadata, absent AV as empty.
These diagnostic hashes are not Lab locks.

**Do not reuse saves for cold recording.** Each core session reported zero
libretro save RAM bytes. After 256 steps, reset and 256 more steps, close
the session: CPS-2 saved 128 bytes per game and CPS-3 saved 512. Relaunch
with just that save directory restored. For each parent, two independent
chains produced identical saves and identical relaunch traces, but the
relaunch differed from cold boot. Keep this as a separate persistence test.

## Capcom device media

The diagnostics feature exposes `cps::raster_board::Media` and
`cps3::Media`. Both take the parent ZIP with `Media::load` and attach it
to a generated test program with `media.power_on(program, configuration)`.
Neither selects nor executes a game's main program. The layout ID names
the device regions only. These are **not** additional playable catalog entries.

Private checks validated each of the ten CPS-2/3 locks and recording
content IDs, then ran the associated device regions for 64 frames, resetting
before frame 33. On CPS-2 a 68000 loop incremented work RAM with interrupts
masked; every board produced 384 × 224 and 805 stereo pairs per step and
visited six or seven distinct end-of-frame Z80 PCs. On CPS-3 the SH-2
requested a 256-color DMA from the beginning of the interleaved region and
started the looping voice from the generated board test, then spun with
interrupts masked. Every layout completed two transfers and produced nonzero
PCM in all 64 frames. These are execution checks, not oracle comparisons.
