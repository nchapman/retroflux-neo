# MVS acceptance review

`mvs-v1` holds twelve of the [fourteen frozen diagnostics](../diagnostics/frozen.md),
one short route per game. Like the other Retroflux cores' suites, it favors
breadth: routes are gameplay samples, not level completions. It doesn't certify
a game, and [project completion](../../../PLAN.md#what-counts-as-complete) needs much more.

Lock SHA-256: `9d5314027405bd251c3b44f3ab7ab8d9e07facb46447f890b86c4ddbe4b1e3f3`

## Criteria

A route is accepted if it reaches real play from power-on, has reviewed
milestones, and matches the reference on every channel through its last step.
Two reviewers confirmed real play in all twelve from the pictures. Both were
Claude agents, not people.

Two further checks rate how much each route proves. They don't decide
acceptance. A route is strong if it passes both:

1. **Control:** release every P1 input at five points, evenly spaced from
   the start of play to 300 steps before the end. Each time the picture must
   change within 300 steps.
2. **Result:** a score, hit or progress that is absent when P1 does nothing
   from the start of play.

These started as acceptance rules and admitted three routes. The project
owner chose the wider suite and plans to replace weak recordings later.

## Dispositions

| Trial | Control points | Result, played against released | Rating | Disposition |
| --- | ---: | --- | --- | --- |
| `blazstar-pilot-02` | 4/5 | No score in either | Weak | Accepted |
| `bstars2-pilot-01` | 1/5 | No hit, base or run | Weak | Accepted |
| `fatfursp-pilot-01` | 4/5 | No points or provable hit | Weak | Accepted |
| `kof97-pilot-02` | 5/5 | 1,400 points against 0 and a perfect loss | Strong | Accepted |
| `magdrop3-pilot-01` | 1/5 | Holds one balloon; no clear | Weak | Accepted |
| `mvs-pilot-04` | Not run | [Barred by its first review](../README.md#frozen-private-diagnostic) | Not rated | Not accepted |
| `neobombe-pilot-02` | 5/5 | No bomb, block or win by P1 | Weak | Accepted |
| `neodrift-pilot-02` | 5/5 | 194 km/h along the course against 0 at the start | Strong | Accepted |
| `puzzle-pilot-01` | Not run | [Barred by its first review](../README.md#rust-candidate-replay) | Not rated | Not accepted |
| `samsho2-pilot-01` | 3/5 | 500 points and damage against 0 | Weak | Accepted |
| `shocktro-pilot-01` | 5/5 | 208,000 points on deck against 0 at the start | Strong | Accepted |
| `sonicwi2-pilot-01` | 4/5 | 1,800 points against 1,100 | Weak | Accepted |
| `spinmast-pilot-01` | 5/5 | 100 points against 300 | Weak | Accepted |
| `wjammers-pilot-01` | 5/5 | Returns the disc but never scores | Weak | Accepted |

Neo Drift Out is the timed practice stage, driven by P1. Two frozen labels
are loose: at `sonicwi2-pilot-01` step 3,960 the explosion looks like P1's own ship,
and in `spinmast-pilot-01` P1 respawns before step 3,608. The frozen plans keep them.

## Freeze and results

The suite reuses the original recordings and parent ZIPs. After two more
reference replays, its 60,984 steps have the same expected observations as
the twelve diagnostic locks.

- **Replay:** 12 matched, 0 differing, 0 blocked on video, audio, AV metadata
  and system RAM (`mise run verify`).
- **Mismatch check:** without the verification clock KOF '97, Neo Drift Out
  and Shock Troopers fail, first at steps 470, 256 and 254.
- **Lifecycle:** reset, save ownership, battery and full-context replay each
  pass 12/12 (`suite transitions` and `suite saves`).

A snapshot excludes [host-owned save RAM](../../../docs/quality.md). KOF '97
keeps coin counts there, so restoring a state without its save RAM shows the
newer credits. Restoring the save RAM first replayed 13 of 13 tested windows
exactly. Use the project policy, not Lab's plain `state` probe.

## Not covered

All twelve use one slot, the default BIOS, P1 pad controls and no memory card.
[Generated programs](../../../docs/quality.md#generated-programs-against-fbneo)
compare other hardware. New routes need the
[recording gates](../README.md#gates-before-authorizing-a-trial).
