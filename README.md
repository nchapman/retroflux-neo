# Retroflux Neo — Arcade (FBNeo)

Retroflux Neo ports FBNeo arcade hardware to Rust, one integrated board
family at a time. The [plan](PLAN.md) explains how to port and verify a
subsystem. The [roadmap](ROADMAP.md) starts with CPS-2 integration.
The Rust export matches five [frozen gameplay routes](suites/gameplay/diagnostics/frozen.md#rust-candidate-results)
each on **Neo Geo MVS** (one slot, Europe/Asia) and **standard CPS-1**.
CPS-2 and CPS-3 have hardware diagnostics but no game boot. These results
are not an acceptance suite. See the [source and license notes](docs/reference.md)
and [full driver inventory](docs/arcade-inventory.md).

`src/arcade.rs` connects MVS, CPS-1 and fixed-ROM Namco boards to the [Retroflux SDK](https://github.com/nchapman/retroflux/blob/b6e28c7e5c8a34e2c0f70a4aa0071c7bad9da032/CORE_SDK.md);
`libretro/` exports the same implementation. Supply a supported self-contained ZIP
and, for MVS only, the [pinned](suites/gameplay/presets/mvs.json) `neogeo.zip` via the
host's system directory. No content runs a generated two-CPU board test,
not a game. The separate moving-bar fixture remains a microbenchmark.

Install mise and a C compiler/linker (on Linux also install `pkg-config`,
`libasound2-dev` and `libudev-dev`). Review `mise.toml`, then run:

```sh
mise trust
mise install
mise tasks
mise run check
mise run build:export
```

Run `mise run lab -- suite list` to see gameplay suites. The first Lab run
builds the pinned release with Cargo and caches it across projects. No global
install or sibling checkout is needed. For a trusted development build, set
`RETROFLUX_LAB` to its executable path.

The committed lockfile and Lab launcher pin the same SDK revision.
See [quality checks](docs/quality.md) for coverage, dependency audits,
advisory lints and ROM-free benchmark comparisons.
`mise run build:export` builds the locked workspace in release mode. Try the
export with the Retroflux frontend on PATH (Linux: use `.so`):

```sh
retroflux run --core target/release/libretroflux_neo_libretro.dylib --headless --frames 60
```

Exercise the built library and generate its RetroArch metadata with the
pinned Lab (Linux: use `.so`):

```sh
core=target/release/libretroflux_neo_libretro.dylib
mise run lab -- conformance --core "$core"
mise run lab -- core-info --core "$core" --metadata libretro/core-info.toml --output-dir target
```

Update the declarations as your core changes. These commands execute native
code in-process and do not qualify a release or prove RetroArch support.

Read [PLAN.md](PLAN.md) and [ROADMAP.md](ROADMAP.md) before implementing devices.
Offline replay needs no player. New gameplay recording requires explicit approval. Run
`mise run doctor:public` to check the [20 frozen diagnostics](docs/lab-diagnostics.md)
and their pins without local files. Neither CI nor `check` proves parity.

For acceptance, copy `retroflux.local.example.toml` to `retroflux.local.toml`
and review every path before authorizing it. After `build:export`, run
`mise run doctor` to check local readiness without loading cores.
`mise run verify` rebuilds the candidate and runs all frozen acceptance suites.
Keep binaries, firmware, content, saves, recordings and credentials private.
Loading a core runs native code; use only trusted libraries.
See [gameplay verification](suites/gameplay/README.md) for project commands.

`NOTICE-Retroflux` covers the Retroflux starter material, not your emulator.
Choose and document a license for your work separately. Review dependencies,
reference provenance and redistribution rights before copying or publishing
anything. Both packages start with publishing disabled.
