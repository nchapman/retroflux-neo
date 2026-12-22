# Roadmap

1. **Here — recording preparation.** ROM-free SDK machine and export only.
   Pinned MVS boot verified. Clock-dependent replay blocks the pilot.
2. **Qualify one reference.** Resolve [clock drift](suites/gameplay/README.md)
   and verify repeatable fresh starts before another authorized trial.
   Record one authorized model pilot; inspect, watch, label, freeze and
   self-compare. Require independent offline replay and a known mismatch
   check on the SDK's synthetic Pulse fixture before expanding coverage.
3. **First machine slice (later).** Test a generated board fixture through
   native and export, including input, RAM, pixels, sound, unload and
   cross-restore. Trace an instruction crossing vblank. Start reset vectors,
   mapping and scheduler against the pinned source; work from the first
   failing boundary to the pilot, not from game-specific shortcuts.
4. **Acceptance.** Add reviewed routes across genres and board variants only
   after the pilot. Check state, persistence and performance separately.
   Report every frozen case and every blocker. No extrapolation to other
   FBNeo systems or physical cabinets.
