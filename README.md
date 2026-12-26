# Retroflux NG

Retroflux NG is a **Neo Geo MVS emulator in Rust**. The native Retroflux
core and libretro export run the same machine. We port behavior from
[pinned FBNeo](docs/reference.md), from the BIOS reset vector to the pixels
and stereo samples delivered to the host.

## What works

The Rust export matched **70,712 steps across 14 frozen gameplay routes**.
Every step compared video, audio, AV metadata and system RAM. These are
[diagnostics](docs/lab-diagnostics.md), not full-game tests. Twelve reviewed
routes form the [acceptance suite](suites/gameplay/acceptance/review.md).

The [cartridge catalog](docs/mvs.md#cartridge-coverage) covers 234 of the
675 drivers labeled Neo Geo MVS at the pin. Recognition means the ROM layout
is known, not that the game can be finished. The current verification setup uses the
Europe/Asia v6 one-slot BIOS. AES, CD and other arcade systems are out of scope.

## Build without ROMs

Install [mise](https://mise.jdx.dev/) and a C compiler/linker. On Linux also
install `pkg-config`, `libasound2-dev` and `libudev-dev`. Review `mise.toml`, then:

```sh
mise trust
mise install
mise run check
mise run build:export
```

With Retroflux on your PATH, run the built-in MVS test program
(macOS shown; use `.so` on Linux):

```sh
retroflux run --core target/release/libretroflux_ng_libretro.dylib --headless --frames 60
```

With no content, the core runs generated 68000 and Z80 programs, not a game.
For a cartridge, supply a supported, self-contained game ZIP and put the
`neogeo.zip` beside the game or in the host's system directory. A complete
one for current FBNeo will do: chips are found by size and CRC, so names,
order and extra files don't matter. See
[firmware](docs/mvs-slots.md#firmware). No games or firmware are included.

## Work on the emulator

- [Roadmap](ROADMAP.md) — next hardware work and how to test it.
- [Port plan](PLAN.md) and [architecture](docs/architecture.md) — scope,
  device ownership and timing across one frame.
- [Cabinet controls and memory cards](docs/mvs-cabinet.md) — startup
  options, bindings and save sizes. Back up saves before enabling a card.
- [MVS evidence](docs/mvs.md) and [offline replay](docs/lab-diagnostics.md)
  — reproduce results without generating recordings.
- [Quality checks](docs/quality.md) — conformance, profiling and benchmarks.
- [Source, licenses and attribution](docs/reference.md) — read before
  porting or distributing. `NOTICE-Retroflux` covers starter material only.
  Both packages have publishing disabled.

## License

**Noncommercial use only.** This is a port of FBNeo with a 68000 derived from
Genesis Plus GX, and both sets of terms apply: the [FBNeo license](LICENSE-FBNeo),
including its MAME and Final Burn notices, and the
[Genesis Plus GX license](LICENSE-Genesis-Plus-GX.txt). They restrict selling and
commercial use and require source for modified versions. See the
[file-by-file sources](docs/reference.md). [MIT](NOTICE-Retroflux) covers only the
original Retroflux starter material.
