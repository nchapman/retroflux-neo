# Historical arcade recording ledger

For current work use the [five MVS suites](../../../docs/lab-diagnostics.md).
The complete ledger remains here to verify original locks and review history.

**20 distinct games, 76,762 steps.** A fresh offline FBNeo self-replay of
all 20 locks passed: five games each on MVS, CPS-1, CPS-2 and CPS-3.
These are private, reviewed recordings, not project acceptance suites.
For Metal Slug and Puzzle Bobble, see the [MVS review and checksums](../README.md).
The table below tracks subsequent titles. Each row represents one parent,
one cold boot and one approved-model route. Frame numbers are one-based.
A hit is not a round clear; the replay may continue after the event.

## Reference and review

- [Pinned FBNeo RTC build](../../../retroflux.toml), revision
  `88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`, reference BLAKE3
  `aeaa3a1e5c001e6a4bf5ed88cf13884cc6e71e32bda442f06e866db457152750`.
  Use the [pinned Lab](../../../tools/lab.sh) and empty saves.
- Isolate the parent ZIP. Use the [Capcom options](../presets/cps1.json)
  for CPS and [MVS options and firmware](../presets/mvs.json) for Neo Geo.
  Do not supply MVS firmware for Capcom. Use the exact options in each lock.
- Standalone Lab playtest, P1 Classic, approved model, power-on previews.
  Inspect twice with Lab, review the replay visually, label observed events,
  freeze, then run the lock offline with the same reference on both sides.
  Every row passed through its final frame on video, audio, AV and system RAM.
  No attract sequences or menu-only attempts count.

## Reviewed routes

| System | Trial | Steps | Observed gameplay |
| --- | --- | ---: | --- |
| CPS-1 | `ffight-pilot-01` | 5,120 | Guy advances past the barrels (2,480), hits Bred at the phone booth (2,882) and scores again beyond it (4,904). |
| CPS-1 | `sf2-pilot-01` | 4,320 | Blanka kicks Ryu (3,024); Ryu punches Blanka for 500 points (4,044). |
| CPS-1 | `ghouls-pilot-01` | 3,456 | Arthur has 400 points at the skull cart (2,592) and reaches the tree without his armor (3,294). |
| MVS | `wjammers-pilot-01` | 4,928 | Korea has the disc (4,200); Italy takes a 3–0 lead on the beach court (4,704). |
| MVS | `samsho2-pilot-01` | 4,928 | Haohmaru faces Charlotte (2,184); he reaches 500 points with 31 on the timer (4,928). |
| CPS-1 | `1941-pilot-02` | 2,304 | P1 bombs the ships (1,584) and reaches the falls with 11,000 points (2,016). |
| CPS-1 | `strider-pilot-03` | 3,920 | Hiryu strikes a rooftop guard (2,640), respawns (3,200) and hits another soldier (3,920). |
| MVS | `blazstar-pilot-02` | 6,384 | P1 holds fire facing the red formation (5,656), explodes (5,936) and respawns (6,008). No points scored. |
| CPS-2 | `avsp-pilot-03` | 3,360 | Schaefer falls near the barrels (2,496); after Continue (2,816) P1 resumes as Predator Hunter (3,008). |
| CPS-3 | `redearth-pilot-03` | 4,230 | Leo faces Hauzer (1,620), reaches 1,100 EXP (2,925) and gets caught in flames (3,240). |
| CPS-2 | `19xx-pilot-01` | 2,870 | Formation explodes with P1 at 3,000 points (1,400); score reaches 6,200 (1,715) before Continue (2,030). |
| CPS-2 | `spf2t-pilot-01` | 3,960 | Ryu faces Morrigan (1,100); after a gem clear the right board warns of three counters (2,640). |
| CPS-2 | `ddsom-pilot-01` | 4,620 | The Fighter faces a shield-bearing enemy (2,156) and is cornered at low health (3,432). |
| CPS-2 | `sfa3-pilot-03` | 4,480 | Ryu versus Dan begins (3,500); Dan lands a three-hit combo (3,745) and Ryu falls (4,095). |
| CPS-3 | `sfiii3-pilot-03` | 1,890 | Twelve hits Alex for 1,900 total (1,332), crosses sides and reaches 2,600 points (1,764). |
| CPS-3 | `jojo-pilot-03` | 2,088 | P1 lands a kick (1,368) and activates Stand (1,620); the opponent answers with a three-hit combo (2,034). |
| CPS-3 | `sfiii2-pilot-03` | 2,088 | Alex earns a 1,000-point Tech Bonus against Necro (1,008) and attacks from the right (1,710). |
| CPS-3 | `sfiii-pilot-01` | 2,088 | Dudley is down as Ken fires a projectile (1,116), then knocks out Ken with a punch at 3,700 points (1,962). |

The first Strider and 1941 attempts stayed in attract mode. The successful
1941 run used 24-step holds. For Strider and Blazing Star, the approved model
continued its own inspected recording with `--prefix-input` in a fresh trial:
2,480 + 1,440 and 4,816 + 1,568 steps respectively. Each combined recording
was inspected and replayed from power-on. The model held right + B throughout
the Strider extension and B throughout the Blazing Star extension. These are
useful combat and respawn checks, not evidence of varied tactics.

Alien vs. Predator and Red Earth each took three trials. Earlier recordings
reproduced intro sequences or a test menu, not player-controlled combat.
For the successful pilots we used `--prefer-new-views` and reminded the model
to release Select and Start. These are player hints, not forced inputs.

Street Fighter Alpha 3 reached the fight at the end of its second trial.
The model added 980 steps holding right + L to that 3,500-step prefix. Dan
landed the combo, not the player. Third Strike stayed at half credit on the
40-step retry. The successful run used 18-step holds. JoJo’s Venture and
Second Impact also reached combat with 18-step holds after earlier attempts
stalled in the input test, title or demo. These are observations about the
routes, not a requirement to change emulator timing.

## Rust candidate results

Lab candidate `de6712ea9e4b41837fe0d195752635f0af49cc41f1b047049b00ee829e90dfcc`
against the pinned reference: **10 matched, 0 differing, 10 blocked**.
Every MVS and CPS-1 route matched video, audio, AV and system RAM from
power-on through its final step. Every CPS-2 and CPS-3 route stopped at
frame 0 (`candidate worker: failed to fill whole buffer`); neither board
has a game loader connected to the export. These are diagnostics, not
project acceptance cases.

For the candidate run, replace the second `"$ORACLE"` below with the Rust
export and omit the reference-only candidate options. On MVS use the
[verification clock and firmware](../README.md#rust-candidate-replay).
For example, reproduce the first block with `TRIAL=19xx-pilot-01`:

```sh
mise run lab -- suite run ".retroflux/trials/$TRIAL/lock.json" --reference "$ORACLE" --candidate "$CORE"
```

On the ten matches, `suite transitions --replay-memory system` also passed
reset and 60-step midpoint continuation. MVS added `--host-owned-saves`:
full-context restore, save ownership and battery persistence passed on all
five. CPS-1 skipped battery checks because it exposes no save RAM.

### Adapter and lifecycle comparison

A separate private probe compared the SDK and Rust export to an uninterrupted
native witness on all ten working routes. Cold reload and bidirectional
snapshot exchange passed at step 0, step 1, each quarter and the penultimate
step (60 pairs). MVS additionally restored 64 KiB of backup RAM from disk
at each checkpoint. Both hosts rejected a damaged snapshot on each route.
After reset, the adapters exchanged states again and replayed the complete
input stream. Video, PCM, AV, system RAM and applicable backup RAM matched
for 45,088 steps before reset and another 45,088 after reset. This measures
adapter consistency, not post-reset agreement with FBNeo.

## Lock SHA-256

Verify the private lock before replay. The lock binds the recording,
content, options, milestones and expected observations.

| Parent | SHA-256 of lock.json |
| --- | --- |
| `ffight` | `f95711eac78c0e2bcc5d9e8f109339df3cf40e47dbe5e9635c79dee6941418ae` |
| `sf2` | `74bcbc9db35c708154fad45e521515862be3ca63afb9d14314de23a227273cc2` |
| `ghouls` | `f57cff4da008429b2ab110b9a11e47aefa6e927bcfe410e3372514b791d5463f` |
| `wjammers` | `bfa8563e495aa8916ba5383832605ab7c54c328148f30a075d84e98308136186` |
| `samsho2` | `d69c5a6e36da699bd5b2f54bcf58ad789c8b4d809e9411f7c9ebf4c8e8c67f6c` |
| `1941` | `e0ba3d831d3e72a12f6810dfb9eb079228bc9151dcb48c1b55a12a4ee18dedf1` |
| `strider` | `0c70bb7f54e30973c63634060474477d4fadfcd068a6d4d504538cddc415ddb4` |
| `blazstar` | `f2fc02c5d8a057fbad63cfa9f307749d8851736de5aa8786fdb4a942f0820267` |
| `avsp` | `053dc73b9d5354a7045ea5f49bf38496f2aece4de6a1b39d622bd7f19ffa1a7e` |
| `redearth` | `e9c86d172ee7ebb582ff007709b2ce0317ded850d2b8668213914d094a2409a9` |
| `19xx` | `a6f9b51d2189c97531e61a11bac0bfd4c6bcfd1c88796d7b4fe3ce0042a96658` |
| `spf2t` | `52e1406c22c6f50f4d21402ca4e27d704896fdb60a913487108df843fff17e31` |
| `ddsom` | `c2186f155b895943ddc295bb4f2737bc1f5efbbf75e22adb2f6704625eec181a` |
| `sfa3` | `0e89dbed8601412c5f1cfd0134acb89a0ba477356ef6aeaf5913c6f82e83d2b8` |
| `sfiii3` | `14312d3c2409fe87b6c73fa0110c4e09d1ffbcf618f5903bcf975b2f6b45c3c6` |
| `jojo` | `0e2e1caf271c03655716b31c53c94c3a5f2695fadeef358d6db49c9bc1e57db1` |
| `sfiii2` | `4e6282bc88541cdce7cded848527451791bccc0b6b8b6f80f3829243eca6264b` |
| `sfiii` | `e92acdf97ac12c0cccef1bf6cf93ed0a78cbd280b1e71fbc9b07097430ad3f42` |

## Offline replay

Use the authorized files only. Follow the [MVS replay procedure](../README.md#frozen-private-diagnostic)
for Neo Geo. For Capcom, set `ORACLE` to the verified library and `TRIAL`
to the reviewed trial name above. From the port root in Bash:

```bash
d=.retroflux/trials/${TRIAL:?}
shasum -a 256 "$d/lock.json" "${ORACLE:?}"  # check both pins before execution
opts=()
while IFS= read -r option; do
  opts+=(--candidate-option "$option")
done < <(python3 -c 'import json,sys; print(*json.load(open(sys.argv[1]))["plan"]["reference_options"], sep="\n")' "$d/lock.json")
mise run lab -- suite run "$d/lock.json" --reference "$ORACLE" --candidate "$ORACLE" "${opts[@]}"
```
