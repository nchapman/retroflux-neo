# Roadmap

1. **Here — recording preparation.** ROM-free SDK machine and export only.
   Pinned MVS boot and [private pilot](suites/gameplay/README.md#frozen-private-diagnostic)
   verified on the RTC build. Pulse caught the expected mismatch.
2. **Qualify coverage.** Have another reviewer reproduce the frozen
   diagnostic offline. Enemy defeat and scrolling beyond the bridge crate
   remain uncovered. Require fresh authorization for further model play.
3. **First machine slice (later).** Test a generated board fixture through
   native and export, including input, RAM, pixels, sound, unload and
   cross-restore. Trace an instruction crossing vblank. Start reset vectors,
   mapping and scheduler against the pinned source; work from the first
   failing boundary to the pilot, not from game-specific shortcuts.
4. **Acceptance.** Add reviewed routes across genres and board variants only
   after the pilot. Check state, persistence and performance separately.
   Report every frozen case and every blocker. No extrapolation to other
   FBNeo systems or physical cabinets.
