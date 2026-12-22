# Roadmap

Target FBNeo's arcade hardware families in this repository. Neo Geo is
the first family under test. A second MVS title adds game coverage, not
another board family.

1. **Here — recording preparation.** ROM-free SDK machine and export only.
   Pinned MVS boot and [private pilot](suites/gameplay/README.md#frozen-private-diagnostic)
   verified on the RTC build. Pulse caught the expected mismatch.
2. **Map board coverage.** Match authorized sets against the pinned FBNeo
   driver definitions, including parent and BIOS dependencies, hardware flags,
   initialization paths and shared devices. Track missing sets and untested
   variants. Select a non-MVS pilot from a different family, such as CPS-1,
   before expanding the MVS campaign. Verify each family's cold starts,
   controls, gameplay event and exact offline replay independently.
3. **Qualify MVS coverage.** Have another reviewer reproduce the frozen
   diagnostic offline. Enemy defeat and scrolling beyond the bridge crate
   remain uncovered. Require fresh authorization for further model play.
4. **First machine slice (later).** Test a generated board fixture through
   native and export, including input, RAM, pixels, sound, unload and
   cross-restore. Trace an instruction crossing vblank. Start reset vectors,
   mapping and scheduler against the pinned source; work from the first
   failing boundary to the pilot, not from game-specific shortcuts.
5. **Acceptance.** Add reviewed routes across genres and board variants only
   after the pilot. Check state, persistence and performance separately.
   Report every frozen case and every blocker. No extrapolation to other
   FBNeo systems or physical cabinets.
