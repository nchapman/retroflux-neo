# CPS-1 board and lifecycle evidence

> Historical arcade work. For current scope and coverage see [Neo Geo MVS](mvs.md#cartridge-coverage).

See the [layout inventory](arcade-inventory.md#standard-cps-1-revisions) for
revisions beyond the original parent probes.

Standard CPS-1 supports mixed byte and word graphics banks, star planes,
FM-only sound and the four-way cabinet gate. The latter saves its prior
axis with the board. For vertical displays the raw capture remains 384 × 224
with 3:4 aspect; this checks the libretro payload, not frontend rotation.

## CPS-1 main board

`cps::ProgramBus::load` validates the Final Fight and Street Fighter II
parents, including present optional PLDs. Both private archives passed:
`reset_fetch` returned SSP/PC `00ff1000/0005e7ac` for Final Fight and
`00000000/0000040e` for Street Fighter II. Do not apply the MVS stack
check to these boards.

For a board-only comparison, pass the loaded program to `cps::Boot::new`.
For each cold boot, compare `system_ram()` after each `advance` with
FBNeo's system memory after the corresponding step. Use the pinned
verification build, default DIPs, no firmware, fresh save and system
directories, 100% CPU speed, native refresh, fixed skip 0, 48 kHz sound
and patched sets disabled. Leave the cabinet untouched for this probe.

| Parent | Steps | Steps RAM changed | RAM differences | Nonuniform images | Video differences |
| --- | ---: | ---: | ---: | ---: | ---: |
| Final Fight | 5,120 | 5,018 | 0 | 5,080 | 0 |
| Street Fighter II | 5,120 | 5,037 | 0 | 5,025 | 0 |

The private probe compared every byte of work RAM and every presented
image. Step 1 has no video callback. For steps 2–5,120, normalize
`screen()` from XRGB8888 to Lab's 384 × 224 RGBA capture with opaque
alpha. The oracle reports 4:3, 59.63 Hz and 805 stereo pairs per frame
(48,002.15 Hz). Compare every `audio()` pair as little-endian signed
16-bit PCM, including step 1. The final YM2151 + OKI mix matched the
pinned core on all 5,120 steps of each parent (3,396 non-silent frames
in Final Fight, 4,152 in Street Fighter II). Both channels were identical
on these boots; synthetic tests exercise separate panning. This does
**not** establish gameplay parity. Each parent ran in a
fresh process without a player; neither counts as a route.

A separate observer-only relink captured the sound CPU clock, PC,
MSM6295 busy flags and the stereo buffer between OKI rendering and
YM2151 mixing. Across the same 5,120 steps per game, the Rust clocks,
PCs, flags and `adpcm()` samples matched on every step, including 2,486
non-silent OKI frames in Final Fight and 3,964 in Street Fighter II.
Use default linear sample interpolation. Each 805-sample mono block
must equal both reference channels before FM. This diagnostic relink
is **not** the pinned oracle for gameplay or mixed audio.

## CPS-1 adapter and reset probe

Use the [pinned oracle](../retroflux.toml), default DIPs and the five
[reference settings](../suites/gameplay/presets/cps1.json) for both. Each
parent is self-contained: no firmware, RTC or battery storage.

| Parent | SHA-256 of private archive | Classic pad (P1 and P2) |
| --- | --- | --- |
| `ffight` | `a7cc8894488ee126851ee1f45eccb99e6da96f63b5bbd31689adaf08f7a37eab` | B attack, A jump, Y special |
| `sf2` | `4abbfccd30caf163f18064bf8c27b2780f370d67d34ee802999dcbb7e6436a30` | Y/X/L punches, B/A/R kicks (weak to strong); L2/R2 triple punch/kick |

Use D-pad, Select for coin and Start for each player. The SDK descriptors
are static; they name pad positions, not the buttons on every cabinet.
The Lab preset contains only Final Fight. After reviewing the model pilot,
we recorded Street Fighter II separately. Both [frozen gameplay routes](../suites/gameplay/diagnostics/frozen.md)
matched the Rust export on video, audio, AV and system RAM.

On both parents the pinned FBNeo build vs native, and Rust export vs
native, matched each step on video, audio, AV and system RAM for 5,120
untouched steps, warm reset and 5,120 further steps. Compare RAM immediately
after reset, too. Reset consumes one hidden interval, not a new power-on.
Final Fight previously diverged on audio at step 2,441 after reset: two
YM2151 deadlines fell in the same terminal Z80 T-state. The timer test
covers this without game data.

In a separate probe, cold-reload both Rust hosts at steps 0, 1, 131,
2,370, 2,440, 3,000 and 4,133 and exchange 327,680-byte snapshots.
Compare with an uninterrupted machine through step 5,120 and exchange
again immediately after reset. Both parents matched, including another
5,120 steps of native/export continuation. Corrupt states were rejected;
the native state remained unchanged, and the libretro host retired its
session. Do not load FBNeo snapshots into Rust.
