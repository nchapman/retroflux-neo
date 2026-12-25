# MVS acceptance review

`mvs-v1` holds three of the [fourteen frozen diagnostics](../diagnostics/frozen.md).
It checks player-driven play from a cold boot. It doesn't certify a game,
and [project completion](../../../PLAN.md#what-counts-as-complete) needs much more.

Lock SHA-256: `ddf152852d7365a7138b02cb033a73b48e32c0032292fc74a8ba31ca0e4d8c2f`

## Criteria

Set before measuring. A route needs all three:

1. **Play:** it reaches real play from power-on, not a menu or demo.
2. **Control:** release every P1 input at five points, evenly spaced from
   the start of play to 300 steps before the end. Each time the picture must
   change within 300 steps.
3. **Result:** a score, hit or progress that is absent when P1 does nothing
   from the start of play.

The input-release replays ran on the pinned FBNeo core. A second reviewer
judged 1 and 3 from the pictures without seeing the first verdict, and
accepted the same three plus Samurai Shodown II and Aero Fighters 2, which
fail 2. Both reviewers were Claude agents, not people.

## Dispositions

| Trial | Control points | Result, played against released | Disposition |
| --- | ---: | --- | --- |
| `blazstar-pilot-02` | 4/5 | No score in either | Diagnostic only |
| `bstars2-pilot-01` | 1/5 | No hit, base or run | Diagnostic only |
| `fatfursp-pilot-01` | 4/5 | No points or provable hit | Diagnostic only |
| `kof97-pilot-02` | 5/5 | 1,400 points against 0 and a perfect loss | Accepted |
| `magdrop3-pilot-01` | 1/5 | Holds one balloon; no clear | Diagnostic only |
| `mvs-pilot-04` | Not run | [Barred by its first review](../README.md#frozen-private-diagnostic) | Diagnostic only |
| `neobombe-pilot-02` | 5/5 | No bomb, block or win by P1 | Diagnostic only |
| `neodrift-pilot-02` | 5/5 | 194 km/h along the course against 0 at the start | Accepted |
| `puzzle-pilot-01` | Not run | [Barred by its first review](../README.md#rust-candidate-replay) | Diagnostic only |
| `samsho2-pilot-01` | 3/5 | 500 points and damage against 0 | Diagnostic only |
| `shocktro-pilot-01` | 5/5 | 208,000 points on deck against 0 at the start | Accepted |
| `sonicwi2-pilot-01` | 4/5 | 1,800 points against 1,100 | Diagnostic only |
| `spinmast-pilot-01` | 5/5 | 100 points against 300 | Diagnostic only |
| `wjammers-pilot-01` | 5/5 | Returns the disc but never scores | Diagnostic only |

Neo Drift Out is the timed practice stage, driven by P1. Two frozen labels
are loose: at `sonicwi2` step 3,960 the explosion looks like P1's own ship,
and `spinmast` respawns before step 3,608. Neither route is in this suite.

## Freeze and results

The suite reuses the original recordings and parent ZIPs. After two more
reference replays, its 16,652 steps have the same expected observations as
the three diagnostic locks.

- **Replay:** 3 matched, 0 differing, 0 blocked on video, audio, AV metadata
  and system RAM (`mise run verify`).
- **Mismatch check:** without the verification clock all three cases fail,
  first at steps 470, 256 and 254.
- **Lifecycle:** reset, save ownership, battery and full-context replay each
  pass 3/3 (`suite transitions` and `suite saves`).

A snapshot excludes [host-owned save RAM](../../../docs/quality.md). KOF '97
keeps coin counts there, so restoring a state without its save RAM shows the
newer credits. Restoring the save RAM first replayed 13 of 13 tested windows
exactly. Use the project policy, not Lab's plain `state` probe.

## Not covered

All three use one slot, the default BIOS, P1 pad controls and no memory card.
[Generated programs](../../../docs/quality.md#generated-programs-against-fbneo)
compare other hardware. New routes need the
[recording gates](../README.md#gates-before-authorizing-a-trial).
