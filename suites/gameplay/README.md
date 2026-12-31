# MVS recording runbook

**Verification build only.** See [acceptance](#shared-gameplay-acceptance). Start with the
[fourteen MVS diagnostics](../../docs/lab-diagnostics.md). Reuse the approved
locks and exact inputs offline. The first two pilots below document the
recording process; do not regenerate them.
The pilots used [SDK and Lab revision b849c51](https://github.com/nchapman/retroflux/blob/b849c518b06e27063c3b895ec0eb8c48230013de/docs/projects.md).
The SDK and [Lab](../../tools/lab.sh) now share one revision. The adapter
declares `neogeo.zip` as a bounded archive and opts into sibling BIOS lookup
for libretro. Native hosts still pass the archive bytes explicitly.
This does not change the frozen inputs.

## Shared gameplay acceptance

`mise run verify` requires 52 gameplay routes: the original 12 in
[`mvs-v1`](acceptance/review.md) plus 40 in `shared-ng`. The 12/12 result
in the review covers only `mvs-v1`, including its system RAM comparisons.
The shared routes compare video, audio and AV metadata from power-on.
They are not neutral boot tests. Keep the ZIP archives intact and use the pinned verification clock.

With trusted `retroflux.local.toml` paths and the private inputs installed,
rebuild and replay the pilot by suite **and** case (IDs can repeat):

```sh
mise run build:export
mise run lab -- --local retroflux.local.toml suite run --suite shared-ng --case mslug
```

Use `--fast` instead of `--case mslug` for the fast subset. Neither
replaces full verification. Lab exits 0 for a match, 1 for differences and
2 for blocked or invalid runs; the highest status wins across suites.

### Restore shared-ng on a new checkout

From the port root, set `ROM_LIBRARY` to the absolute path of the exact
approved library. Use a **new** ignored workspace only. Copy the recordings
and approved review; link only the media directory. No new recording is needed.

```sh
(
  set -eu
  umask 077
  src=../retroflux-sdk/regressions/ng
  dest=.retroflux/gameplay/shared-ng
  test -d "${ROM_LIBRARY:?}"
  test -d "$src/recordings"
  test -f "$src/baseline.json"
  mkdir -p .retroflux/gameplay
  mkdir "$dest"
  cp -R "$src/recordings" "$dest/recordings"
  cp "$src/baseline.json" "$dest/review.json"
  ln -s "${ROM_LIBRARY:?}" "$dest/roms"
  mise run lab -- --local retroflux.local.toml suite freeze --suite shared-ng
)
```

Project freeze enforces the committed `--expect-lock-sha256` pin. Stop on
any mismatch; never repin or overwrite an existing workspace.

## Frozen private diagnostic

Reuse `mvs-pilot-04` / `mslug-mission1` offline. This was a cold launch of
the midnight verification build, **not** a state load. The approved model
made 128 decisions × 40 steps using power-on previews. Replay review:

| Frame | Observed event |
| ---: | --- |
| 2,321 | Start consumes the credit |
| 2,600 | Mission 1 Start banner |
| 3,010 | P1 has advanced to the bridge crate beside soldiers |
| 3,050 | A soldier strikes P1 |
| 3,230 | P1 returns with one fewer life |

The model held right + B for most of the route and stalled at the crate.
**No verified enemy defeat or advance past the crate.** Do not promote
this case to acceptance. Inspection and freeze each replayed twice. Five
offline self-runs (including three alternate time zones/offsets) each
matched 1/1, 0 differing, 0 blocked through frame 5,120 on video, audio,
AV metadata and system RAM. There were 1,666 distinct video observations.
This is reference reproducibility, not candidate parity.

Private asset checksums (SHA-256):

- Parent archive: `0d09f2d95277ff63d491e36082bd417becf7e88758b1e72d24d12c6f71b1f5ef`
- Input: `c62e65efe73e9e1b55a9e9d11c361f95ddeff3b9a68b72fa6b93f5ecc2daedf7`
- Lock file: `aa7d0a7c31655eb152d3743f57caf8871a19ff30e84eec3b32c46e77fe581828`

Lab suite checksum: `ed88be699cb944ee748a7169c3c1869201cc20db257ecfa8e183438f3cd73451`.
Verify [build](../../retroflux.toml), [firmware](presets/mvs.json) and
private file identities before execution. With approved `ORACLE` and `BIOS`
paths and the existing trial layout, run in Bash:

```bash
d=.retroflux/trials/mvs-pilot-04
self=()
while IFS= read -r option; do
  self+=(--candidate-option "$option")
done < <(python3 -c 'import json,sys; print(*json.load(open(sys.argv[1]))["plan"]["reference_options"], sep="\n")' "$d/lock.json")
mise run lab -- suite run "$d/lock.json" --reference "$ORACLE" --candidate "$ORACLE" \
  --firmware "neogeo.zip=$BIOS" "${self[@]}" --verbose-core-logs
```

## Second MVS diagnostic: Puzzle Bobble

Use the same offline command above with `d=.retroflux/trials/puzzle-pilot-01`.
The isolated `pbobblen` parent matched all 13 members of the pinned
`BurnDrvPbobblen` definition. Same BIOS, RTC verification build and core
options as Metal Slug; 320×224 rather than 304×224.

The approved model selected Start after two credits. Round 1 appeared at
936. Most decisions were idle; do not attribute the automatic shots or
score to model skill. Decision 121 selected right + B. At frame 4,335 the
red bubble is in flight and aim is rotating right; at 4,356 it has attached
below a green bubble. No round clear claimed.

Inspection, freeze and offline self-comparison passed through all 4,608
steps (3,885 distinct video observations; 1 matched, 0 differing, 0 blocked).
Seven additional fresh launches with varied local time offsets matched every
step of video, audio, AV metadata and system RAM. This completes the initial
MVS reference pair, not the implementation or an acceptance suite.

- Parent SHA-256: `fe120e71d02c89e94a2c780853baaa0232d296aaea1836f968cb965aca045838`
- Input SHA-256: `0e67938048950206fef0663d88ce0f74b1fc61180136393d302b65e4f706c96c`
- Lock SHA-256: `2905e46abfeb3637caa17d6d3ef48fd187322d85be5dd6fb9e15c21ecba9ac93`
- Lab suite checksum: `d5c68499e0f9f2ae14ef94a599e99c3f02a6caa4c59cb5d2688bd92070191620`

## Rust candidate replay

With the authorized files and both existing locks above, run offline:

```bash
mise run build:export
core=target/release/libretroflux_ng_libretro.dylib
for trial in mvs-pilot-04 puzzle-pilot-01; do
  mise run lab -- suite run ".retroflux/trials/$trial/lock.json" \
    --reference "$ORACLE" --candidate "$core" --firmware "neogeo.zip=$BIOS" \
    --candidate-option retroflux_ng_clock=verification
done
```

On macOS arm64 the Rust export matched both diagnostics on every step:
`mslug-mission1` through 5,120 and `pbobblen-round1` through 4,608, each
1 passed, 0 failed, 0 blocked on video, audio, AV and system RAM. The
candidate has its own option namespace. Do not pass FBNeo flags to it.
Use fresh storage. The verification clock starts at the patched epoch,
not at host UTC; both modes tick from CPU cycles.

Do not promote the trials or count them as coverage for other hardware.

## MVS lifecycle probe

The private host check uses the same approved inputs and cold settings as
above. No FBNeo state or save is imported. Protocol and results on both
routes:

1. Run one native witness uninterrupted. In parallel run a second native
   session and the Rust export. After 0, 1, 936, 2,600, 3,010 and 4,335
   completed steps, compare all three volatile states. Write the 64 KiB
   backup image to a temporary file. Close both test sessions.
2. Reload both from cold, verify the initial states match the original cold
   state, read the backup file into each host and restore each machine's
   snapshot into the **opposite** adapter. Recapture and compare. All twelve
   checkpoint pairs passed, including before the skipped first presentation.
3. Compare the two test sessions to the witness on every step: video, PCM,
   AV, system RAM and backup RAM. Zero differences through 5,120 and 4,608.
   Final backup images contained 243 and 144 nonzero bytes respectively.
4. Reset both test machines, confirm backup retention, exchange checkpoints
   again and replay **all** inputs from the start. Native and export matched
   on all five channels. Both exports rejected a damaged state.

A separate probe ran the pinned FBNeo and native sessions from cold,
reset each at the last step and replayed the entire recording without
reloading. RAM matched immediately after reset and all four oracle channels
matched every subsequent step (5,120 and 4,608). These are reset continuations,
not new model routes. In both cases reset advances a hidden interval and
the next AV query causes a skipped presentation. A diagnostic relink found
938 music samples already queued just before chip reset on Metal Slug but
only one on Puzzle Bobble. Accounting for the final Z80 synchronization
removed the remaining 402 Metal Slug PCM differences in the first 720 steps.

Snapshot v1 is 245,760 bytes, including a BLAKE3 damage check and zero
padding. Each cartridge with RAM of its own (PVC boards) adds 8,192. It binds the set, pinned BIOS profile and clock policy. CPU carry,
stick history, calendar, RAM, video registers, pending IRQs, sound banks,
chip counters and the resampler tail travel with the machine. ROMs, derived
palette, consumed presentation buffers and host-owned SRAM do not. Restore
the corresponding SRAM separately to reproduce a branch. ROM-free checks:
`tests/snapshots.rs` and `lab conformance --core "$core" --require-state --require-save`.

### Power-on with retained backup RAM

A fresh process with only the previous save is a different test from
reset or snapshot restore. On macOS arm64 with Neo `03997b0`, replay
each frozen recording twice per adapter using the pins above:

1. Start with empty storage. Compare FBNeo against native Rust, then
   the Rust export against a separate native witness. At every step
   compare video, signed PCM, AV metadata and all system RAM. Also
   compare the Rust hosts' backup RAM each step.
2. Persist each Rust host's 65,536-byte save region separately. Close
   FBNeo and compare its raw `fbneo/<set>.fs` byte for byte with the
   native image. FBNeo writes this on disk, not via libretro save RAM.
   See `BurnNvramSave` and `BurnNvramLoad` in `src/burner/nvram.cpp`
   and the MVS `ACB_NVRAM` scan in `neo_run.cpp` at the
   [pinned revision](../../docs/reference.md).
3. Start new processes with the same clock policy and each host's **own**
   save. Restore Rust backup RAM before step one; let FBNeo load its
   file. Do not restore a snapshot or exchange images. Replay the same
   frozen inputs from the beginning and repeat both comparisons.

Both comparisons had zero differing frames on both launches and all
four final image comparisons matched. Against its own empty-storage
run, each relaunch first differed at step 39 (5,082 changed steps out
of 5,120 for Metal Slug, 4,570 out of 4,608 for Puzzle Bobble). Thus
the saves affected execution. These relaunches aren't new gameplay
routes and must not replace the empty-storage baselines.

| Case | Launch | SHA-256 of the entire backup at exit |
| --- | --- | --- |
| Metal Slug | Empty | `ec61fc4fc1bc4d1360e70cb8b4833ba92ae8f80482e8f55447dbd8a0c85d7ff6` |
| Metal Slug | Retained | `5f8d4cc13bc9040d888c64384000960776ad6addc82b7170e22de59c0599dbed` |
| Puzzle Bobble | Empty | `3b7e4d80422d89feae6124ef440aee7ebf54d65733c53ff57306f31213c94747` |
| Puzzle Bobble | Retained | `b200478243551ffc8d0962fb4a48edc9a179801f63ce348053ef1bb92f7b1640` |

The [ROM-free board test](../../src/mvs/board/tests.rs) exercises three
power-ons using only a battery-backed counter, including mirrored access,
byte order and the write-enable latch.

## MVS gameplay timing

For each private lock, use the Rust replay command above, replacing
`suite run` with `suite bench --verify-first --trials 5`. On M4 Max,
macOS arm64, alternating order, whole route, parity checked before timing:

| Case | Frames per trial | Rust mean µs | Rust p99 µs | FBNeo mean µs | Rust / FBNeo mean time |
| --- | ---: | ---: | ---: | ---: | ---: |
| Metal Slug | 5,120 | 414.71 | 661.79 | 219.61 | 1.89× |
| Puzzle Bobble | 4,608 | 372.78 | 669.17 | 188.04 | 1.98× |

The Rust export is slower than the oracle but well under the 59.18 Hz
frame budget on this machine. This is a gameplay baseline, not a CPU
revision comparison or a result for other boards. Candidate BLAKE3:
`6f99eb92f872093f232496c09da9654eee6190aeeacdc61b53062c4d1b2af6c7`.

## Why the stock trials stopped

Neither attempt produced an input file. Do not inspect, freeze or promote
the partial logs. There is no Mission 1 event to label.

- `mvs-pilot-01`: resumed checkpoint preview differed in video at frame 17.
- `mvs-pilot-02`: standalone playtest with the same preset and approved
  model, `--preview replay --preview-jobs 8`. After 52 decisions (832 steps),
  Lab rejected the power-on prefix at frame 514. Offline replay of the
  logged inputs showed one credit at 512, Start consuming it at 513, then
  How to Play at 528 and still at 832. This is not controlled combat.

The pinned Lab did not identify the failing channel for the second attempt.
Offline probes replayed only those logged decisions in fresh workers. All
240 ordinary repeats matched the baseline video, audio and AV metadata.
Varying worker-local time offsets reproduced **audio** drift in 9 of 120
runs: 56 differing frames, first at 514 and last at 777, with identical
video and AV metadata. This reproduces the frame, not proof of the original
channel. A separate RAM probe found the first difference at frames 670,
609, 550 and 490 for launches near local seconds 49, 50, 51 and 52
respectively. At 490 only system RAM byte `0xf2fa` differed (`86` vs
`8c` hex); audio diverged at 514. See the [clock source](../../docs/reference.md).
A clean short boot or a favorable launch time is not a fix. See the
[offline replay investigation](../../docs/reference.md#offline-replay-investigation)
for the full minute sweep, shared initial-state control and separate
checkpoint failure.

The [verification build](../../docs/reference.md#private-verification-build)
fixes the initial calendar only. Follow [RTC verification](https://github.com/nchapman/retroflux/blob/b849c518b06e27063c3b895ec0eb8c48230013de/docs/rtc-verification.md)
when implementing the candidate. Use power-on replay for previews: the
pinned project generator does not expose that switch. Pulse self-replay passed both synthetic cases;
the stride-2 negative control caught pixel (1, 0) at frame 2 as expected.

## Gates before authorizing a trial

1. Read [source and license notes](../../docs/reference.md). Independently
   trust the pinned FBNeo verification build, including its published patch.
   Record OS/architecture, compiler, build target, flags, notices and binary
   SHA-256. Keep instrumented builds separate. Loading a core runs native code.
2. Use authorized private assets only. Copy `retroflux.local.example.toml`
   to ignored `retroflux.local.toml` and review every path. Set `ORACLE` and
   `BIOS` in your local shell to those same reference and firmware files.
   `paths.content/mvs/` must contain only the matching parent `mslug.zip`,
   without BIOS members. Keep `neogeo.zip` separate. Do not unzip, rename,
   repack or use single-member selection. Inventory both archives and their
   member names, sizes and CRCs privately; hash the actual container bytes.
3. Run these **only after approval**, from the port root:

   ```sh
   shasum -a 256 "$ORACLE" "$BIOS" "$GAME"  # GAME is the isolated mslug.zip
   mise run lab -- firmware --firmware "neogeo.zip=$BIOS"
   ```

   Check the returned `firmware` object (size + BLAKE3) against
   [presets/mvs.json](presets/mvs.json). A local mapping alone **does not**
   stage a file. Lab gives each worker a clean save directory and a fresh
   system directory with only pinned firmware. Check `[reference]`
   in `retroflux.toml` against the real library SHA-256. Never use a source hash,
   placeholder or digest of an untrusted download. Review both pins together.
4. Confirm real boot rather than an FBNeo error screen, `mslug` driver,
   `sp-s3.sp1` selected, no fallback, fresh NVRAM, default DIPs and P1
   Classic layout. Check effective options, frame rate, stereo and 64 KiB
   system RAM. Block on unsupported archive handling, missing observations,
   uncontrolled clock drift or unexpected options. Do not silently switch
   BIOS, mode, player or comparison channels.

## One future trial, then stop for review

Require explicit approval for the model and sending goals and screen previews
to its trusted endpoint. Without permission or endpoint **stop**. No scripts,
manual recordings, `first` or novelty. Keep endpoints, captures, local paths,
reports, locks and recordings private. In Bash, with the reviewed local file:

```bash
lab() { mise run lab -- --local retroflux.local.toml "$@"; }
# Run in a fresh shell. Verify hashes first; export the reviewed mappings.
set -eu
umask 077
: "${DECISION_URL:?approved endpoint required}"
for f in "${ORACLE:?}" "${BIOS:?}" "${GAME:?}"; do
  [[ -f $f && -r $f ]]
done
[[ ${GAME##*/} == mslug.zip ]]
export ORACLE BIOS GAME DECISION_URL
trial=${NEW_TRIAL:?use a fresh trial name}
[[ $trial =~ ^[a-zA-Z0-9][a-zA-Z0-9_-]*$ ]]
d=.retroflux/trials/$trial
mkdir -p .retroflux/trials
mkdir "$d" "$d/recordings"
ln -s "$(dirname "$(realpath "$GAME")")" "$d/roms"
cp suites/gameplay/presets/mvs.json "$d/plan.json"
python3 - "$d" <<'PY'
import json, os, subprocess, sys
from pathlib import Path
trial = Path(sys.argv[1])
plan = json.loads((trial / 'plan.json').read_text())
case, = plan['cases']
args = ['sh', 'tools/lab.sh', 'playtest', '--core', os.environ['ORACLE'],
        '--firmware', 'neogeo.zip=' + os.environ['BIOS'],
        '--record-input', trial / case['recording'], '--preview', 'replay',
        '--preview-jobs', '8', '--decisions', str(case['decisions']),
        '--hold', str(case['hold']), '--goal', case['goal'], '--player', 'model',
        '--endpoint', os.environ['DECISION_URL']]
for option in plan['reference_options']:
    args.extend(['--set-option', option])
for choice in case['choices']:
    args.extend(['--choice', choice])
with (trial / 'playtest.log').open('xb') as log:
    sys.exit(subprocess.call(args + [trial / case['content']], stdout=log, stderr=log))
PY
lab suite inspect --trial "$trial"
```

`inspect` replays twice. Read `$d/review.json` and watch the full recording
with the same pinned frontend and reference options. Use a new empty system
directory with just the verified BIOS; replay starts without user saves.

```bash
sys=$(mktemp -d)
cp "$BIOS" "$sys/neogeo.zip"
opts=() self=()
while IFS= read -r option; do
  opts+=(--set-option "$option")
  self+=(--candidate-option "$option")
done < <(python3 -c 'import json,sys; print(*json.load(open(sys.argv[1]))["reference_options"], sep="\n")' "$d/plan.json")
retroflux run --core "$ORACLE" --system-dir "$sys" "${opts[@]}" \
  --replay-input "$d/recordings/mslug-mission1.rfr" "$d/roms/mslug.zip"
```

The budget is 128 decisions × 40 steps. The earlier 16-step trial
(`mvs-pilot-03`) passed inspection through frame 2,048, but never left
How to Play. Do not count or freeze it. Verify Select → credit, release,
Start → Mission 1, then P1 movement, fire, enemy defeat and scrolling beyond
it. Reject menus and attract demos even if repeatable. If unsuccessful,
revise the preset and retry in a fresh trial, never overwrite. In the trial's
`plan.json` add `milestones` to the case with one-based `frame` and `label`
for events actually observed. No batch before review.

```bash
lab suite freeze --trial "$trial"
# Offline self-check: the candidate side does not inherit reference options.
mise run lab -- suite run "$d/lock.json" --reference "$ORACLE" --candidate "$ORACLE" \
  --firmware "neogeo.zip=$BIOS" "${self[@]}" --verbose-core-logs
```

Freeze repeats the review replays. Recheck cold launches at different times;
require an independent offline reproduction. Record build, exact content,
firmware, recording and lock identities, milestones, channel results and
any first differing boundary. Verify the comparison detects a known mismatch
separately using the [Pulse procedure](https://github.com/nchapman/retroflux/blob/b849c518b06e27063c3b895ec0eb8c48230013de/docs/suites.md#try-the-whole-loop-without-a-rom).
A reference self-match is not candidate parity.

## Promotion and replay

`mvs-v1` is frozen. Promote later routes in a new suite against the same
[criteria](acceptance/review.md#criteria), and never rewrite its pins. Install
the new suite privately at `.retroflux/gameplay/$new/`, keeping relative
paths. Commit only a reviewed portable copy of `plan.json` as
`suites/gameplay/acceptance/$new.json`, its SHA-256 manifest below and a
`[suites.$new]` table. Arrange private access to the exact inputs;
regenerating does not recover a lock.

```bash
new=mvs-v2 # must not exist yet
test ! -e "suites/gameplay/acceptance/$new.sha256" &&
  shasum -a 256 "suites/gameplay/acceptance/$new.json" \
    ".retroflux/gameplay/$new/lock.json" > "suites/gameplay/acceptance/$new.sha256"
```

Check the registered suites:

```bash
mise run doctor:public
# After configuring a trusted candidate and verification clock:
mise run build:export
mise run doctor
lab suite run --suite mvs-v1 --fast
lab suite run --suite mvs-v1 --case kof97-gameplay
mise run verify
lab suite transitions --suite mvs-v1
lab suite saves --suite mvs-v1
```

Report matched, differing and blocked counts separately. Only a complete
strict acceptance run counts. Track broader routes under `compatibility/`
and live clock investigations under `diagnostics/`, not as substitutes.
