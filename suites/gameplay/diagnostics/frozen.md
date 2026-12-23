# Frozen arcade gameplay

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

**Separate candidate result:** The Rust export matched `ffight` and `sf2` on all four channels through the final frame. Reference self-replay
alone does not test the Rust emulator. For the two original MVS candidate
runs see [Rust candidate replay](../README.md#rust-candidate-replay).

## Lock SHA-256

Verify the private lock before replay. The lock binds the recording,
content, options, milestones and expected observations.

| Parent | SHA-256 of lock.json |
| --- | --- |
| `ffight` | `f95711eac78c0e2bcc5d9e8f109339df3cf40e47dbe5e9635c79dee6941418ae` |
| `sf2` | `74bcbc9db35c708154fad45e521515862be3ca63afb9d14314de23a227273cc2` |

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
