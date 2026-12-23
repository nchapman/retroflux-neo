# Frozen Neo Geo MVS gameplay

Five private recordings cover 25,968 steps. See the [first two pilots](../README.md)
for Metal Slug and Puzzle Bobble. The three additional routes below use the
same [MVS options and firmware](../presets/mvs.json). These are diagnostics,
not acceptance cases.

## Reference and review

- [Pinned FBNeo RTC build](../../../retroflux.toml), revision
  `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`, reference BLAKE3
  `aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750`.
- Isolated parent ZIP, empty saves, P1 Classic, approved model, power-on
  previews. Each recording was inspected twice with Lab, visually reviewed,
  labeled, frozen and replayed offline against the reference itself.
  All five matched video, audio, AV metadata and system RAM through the
  final step.

## Reviewed routes

Frames are one-based. Each row is a cold boot and one player route.

| Trial | Steps | Observed gameplay |
| --- | ---: | --- |
| `wjammers-pilot-01` | 4,928 | Korea has the disc (4,200); Italy takes a 3–0 lead on the beach court (4,704). |
| `samsho2-pilot-01` | 4,928 | Haohmaru faces Charlotte (2,184); he reaches 500 points with 31 on the timer (4,928). |
| `blazstar-pilot-02` | 6,384 | P1 holds fire facing the red formation (5,656), explodes (5,936) and respawns (6,008). No points scored. |

For Blazing Star the model continued its own inspected 4,816-step recording
using `--prefix-input` in a fresh trial. It held B for another 1,568 steps.
The combined recording was inspected and replayed from power-on.

## Rust candidate results

Against the same reference, candidate BLAKE3
`de6712ea9e4b41837fe0d195752635f0af49cc41f1b047049b00ee829e90dfcc`
matched all five routes. Reset and 60-step midpoint continuation passed
with `suite transitions --replay-memory system`. With `--host-owned-saves`,
full-context restore, save ownership and battery persistence passed.
See [offline replay and native/export results](../../../docs/lab-diagnostics.md).

## Lock SHA-256

Verify the private lock before replay. It binds the recording, content,
options, milestones and expected observations.

| Parent | SHA-256 of lock.json |
| --- | --- |
| `wjammers` | `bfa8563e495aa8916ba5383832605ab7c54c328148f30a075d84e98308136186` |
| `samsho2` | `d69c5a6e36da699bd5b2f54bcf58ad789c8b4d809e9411f7c9ebf4c8e8c67f6c` |
| `blazstar` | `f2fc02c5d8a057fbad63cfa9f307749d8851736de5aa8786fdb4a942f0820267` |
