# Frozen Neo Geo MVS gameplay

Fourteen private recordings cover 70,712 steps. See the [first two pilots](../README.md)
for Metal Slug and Puzzle Bobble. The routes below use the
same [MVS options and firmware](../presets/mvs.json). The [acceptance review](../acceptance/review.md)
gives each one's disposition.

## Reference and review

- [Pinned FBNeo RTC build](../../../retroflux.toml), revision
  `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`, reference BLAKE3
  `aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750`.
- Original five: isolated parent ZIP, empty saves, P1 Classic, approved model, power-on
  previews. Each recording was inspected twice with Lab, visually reviewed,
  labeled, frozen and replayed offline against the reference itself.
  All five matched video, audio, AV metadata and system RAM through the
  final step.

- Batch 02: the nine supplied trials passed Lab reference inspection.
  Their lock, recording and parent ZIP hashes match the supplied batch
  pins. The gameplay descriptions below come from the frozen milestones.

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

### Batch 02

| Trial | Steps | Recorded gameplay |
| --- | ---: | --- |
| `bstars2-pilot-01` | 4,800 | Sasuke faces Joey in the top of the first (1,584). Kirikaze swings and the second out appears; score remains 0-0 (4,800). |
| `fatfursp-pilot-01` | 4,944 | Cheng faces Andy Bogard on the waterfront (2,064). The next round starts at night (3,408). |
| `kof97-pilot-02` | 6,076 | P1 Kyo is knocked down in the mirror match (3,479). Goro Daimon faces Kyo in round two (6,076). |
| `magdrop3-pilot-01` | 4,224 | P1 pulls down the green ball from the center column (2,338). The left stack reaches P1 without a scoring clear (4,224). |
| `neodrift-pilot-02` | 5,632 | The Celica accelerates from the practice start (4,884). P1 reaches 194 km/h with 47.20 seconds left (5,632). |
| `shocktro-pilot-01` | 4,944 | P1 fires up the gangplank (3,936). P1 fires toward two soldiers on deck with the timer at 94 (4,800). |
| `sonicwi2-pilot-01` | 4,136 | P1 enters Stage 1 over the forest (1,320). An explosion reveals power-ups with P1 at 1800 points (3,960). |
| `spinmast-pilot-01` | 4,356 | P1 appears beside the fuel truck and soldiers (1,188). P1 respawns at 100 points with no reserve lives (3,608). |
| `neobombe-pilot-02` | 5,632 | Black starts battle 1-1 in the upper left (4,752). A bomb explodes on the right while Black stays by the pool (5,192). |

## Rust candidate results

The [audited Rust export](../../../docs/mvs-milestone.md) matched all
14 routes, including the nine in batch 02, on all four channels.

Earlier, candidate BLAKE3
`de6712ea9e4b41837fe0d195752635f0af49cc41f1b047049b00ee829e90dfcc`
matched the original five routes. Reset and 60-step midpoint continuation passed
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
| `bstars2` | `1937923a4ac2dc3a91447ce03b8f420931e586ebe18219908cc42d5e203e0758` |
| `fatfursp` | `2040d73b05d69ed57baa0c7283dcce6d79826bb32c9117393ed9584bd7508c8c` |
| `kof97` | `75b859ad24b5d4be899d77a29196abe657083611b5c80c8a3a20a7fb118d7812` |
| `magdrop3` | `4cf05d3c1473b7287b1191029c3bb475ffc2f9ef9398d99c05ba71b289e6ade3` |
| `neodrift` | `f22addb7ea9c70c1c56fa1e09e17918f77f2d5b8e54735633411351fde43a6b3` |
| `shocktro` | `d662b6a8b9dd6a97a38d802d2de364a24215d05c6079e4cfc7c95b1ff676ae11` |
| `sonicwi2` | `48c4b93e373bd4dca206812e83862bae107e0d4d9291ae91bc0891b513985a33` |
| `spinmast` | `3786fbebb90fdb2bc41cd3f83c4910fcb1565e2c2522726a324487e7a26bb51c` |
| `neobombe` | `84655f706de0b55cf5ffe10420704611b7e19ae61c0782d635b45d122851e79c` |
