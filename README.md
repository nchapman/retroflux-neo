# Retroflux NG

A Neo Geo arcade (MVS) emulator for Retroflux, RetroArch and other libretro
frontends, ported from [FBNeo](https://github.com/libretro/FBNeo) to Rust.

It recognizes 305 cartridge sets, counting regional and alternate versions
separately. [Download the v0.2.0 technical preview](https://github.com/nchapman/retroflux-ng/releases/tag/v0.2.0)
or [build it](#build). Verify the ZIP against `SHA256SUMS`. No games or BIOS
files are included. Noncommercial use only. Keep the notices and matching
`source-vendored.tar.gz` archive with the binaries when redistributing.

Choose from six builds: Linux x86-64, Linux ARM64 (glibc 2.28+), Linux ARMv7,
macOS ARM64, Windows x86-64 and Android ARM64.

## Quick start

You need two things of your own:

- **A game ZIP** made for current FBNeo, with every file the game uses
  ("non-merged"). Leave it zipped. A ZIP with missing or extra files won't load.
- **`neogeo.zip`**, the BIOS. Any complete one for current FBNeo will do. Put it
  next to the game or in your frontend's system directory.

### RetroArch

1. Extract the release ZIP, or [build the core](#build) and [generate its info file](#retroarch-info-file).
2. Put the library in **Cores** and the `.info` file in **Core Info**.
3. Choose **Load Core** and select Retroflux NG, then **Load Content** and
   open your game ZIP.

### Retroflux

From the extracted ZIP, with [Retroflux](https://github.com/nchapman/retroflux)
on your PATH (macOS shown; use `.so` on Linux):

```sh
retroflux run --core ./retroflux_ng_libretro.dylib game.zip
```

## Controls

This is an arcade machine: insert a coin with Select, then press Start.

| Neo Geo | RetroPad | Retroflux keyboard |
| --- | --- | --- |
| Joystick | D-pad | Arrow keys |
| A / B | B / A | Z / X |
| C / D | Y / X | A / S |
| Coin | Select | Right Shift |
| Start | Start | Enter |

Games made for a paddle, trackball, mahjong panel or gambling cabinet get
those controls automatically. See [cabinet controls](docs/mvs-cabinet.md#controls)
for their bindings and the service buttons.

## Settings

Changes take effect the next time you load a game.

| Core option | Default | What it does |
| --- | --- | --- |
| `retroflux_ng_bios` | `asia-europe-v6` | Chooses the BIOS, including US, Japanese and Universe versions, if it's in your `neogeo.zip`. |
| `retroflux_ng_panel` | `auto` | Overrides the controls, for example `four-player`. |
| `retroflux_ng_card` | `disabled` | Adds a memory card. **Back up your saves first:** this changes the save file's size. |

The remaining option, the power-on clock, is for testing. Leave it on `utc`.
You can also put [several games in one cabinet](docs/mvs-slots.md).

## Saves

Your frontend stores the cabinet's battery-backed memory, and the memory card
if you enable one. Save states are separate and don't include either. They
only load with the same game, BIOS and settings, and FBNeo's states won't work.

## Compatibility

- **Games:** the [catalog](docs/mvs.md#cartridge-coverage) covers 298 of the
  675 arcade sets in the FBNeo version we port. Most of the rest are hacks,
  homebrew and bootlegs. The [full list](src/catalog/sets.rs) uses FBNeo's
  short names.
- **Startup:** we ran 294 sets beside FBNeo for 2,400 frames (about 40 seconds)
  and 289 matched in picture, sound and memory. The [other five](docs/mvs.md#boot-comparison)
  need a different setup to compare. They matched too, three of them in picture
  and sound only.
- **Gameplay:** 14 [recorded sessions](docs/lab-diagnostics.md) match FBNeo on
  all 70,712 frames. They are short routes, not full playthroughs.
- **Untested:** nine alternate versions are recognized but have never been
  run, because we don't have their ROMs.

Home console (AES) mode and Neo Geo CD aren't supported yet. Both are
[planned](ROADMAP.md#after-mvs) once the official arcade games are done.

## Build

Install [mise](https://mise.jdx.dev/) and a C compiler. On Debian or Ubuntu,
also install `pkg-config`, `libasound2-dev` and `libudev-dev`. Review
[mise.toml](mise.toml), then run this from a checkout:

```sh
mise trust
mise install
mise run build:export
```

The library is written to `target/release/`: `libretroflux_ng_libretro.dylib`
on macOS or `libretroflux_ng_libretro.so` on Linux. To try it without a game,
run it with no content; it plays a small built-in test program.

### RetroArch info file

This writes `target/retroflux_ng_libretro.info` (macOS shown). The first run
also builds the Retroflux Lab tool:

```sh
mise run lab -- core-info --core target/release/libretroflux_ng_libretro.dylib \
  --metadata libretro/core-info.toml --output-dir target
```

## Development

`mise run check` runs formatting, lint, documentation and tests. It needs no
ROMs, BIOS or reference emulator. Keep all of those out of Git.

`mise run doctor:public` checks plans and pins. With trusted private inputs,
run `mise run build:export` then `mise run doctor`. `mise run verify` rebuilds
and replays all 52 routes: 12 in `mvs-v1` and 40 in `shared-ng`.
See [gameplay acceptance](suites/gameplay/README.md#shared-gameplay-acceptance)
for setup and a focused Metal Slug replay.

- [Architecture](docs/architecture.md) and [port plan](PLAN.md): how the machine
  fits together.
- [Hardware and test results](docs/mvs.md): what is emulated and how it was checked.
- [Quality checks](docs/quality.md): comparisons with FBNeo, coverage and benchmarks.
- [Roadmap](ROADMAP.md): what's next.
- [Sources and attribution](docs/reference.md): read this before porting code or
  distributing a build.

## License

**Noncommercial use only.** This is a port of FBNeo with a 68000 derived from
Genesis Plus GX, and both sets of terms apply: the [FBNeo license](LICENSE-FBNeo),
including its MAME and Final Burn notices, and the
[Genesis Plus GX license](LICENSE-Genesis-Plus-GX.txt). They restrict selling and
commercial use and require source for modified versions. See the
[file-by-file sources](docs/reference.md). [MIT](NOTICE-Retroflux) covers only the
original Retroflux starter material.
