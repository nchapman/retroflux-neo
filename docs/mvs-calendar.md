# MVS calendar (NEC µPD4990A)

The [Rust device](../src/mvs/calendar.rs) follows libretro/FBNeo
[`88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab`](https://github.com/libretro/FBNeo/tree/88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab/src/burn/drv/neogeo):
`neo_upd4990a.cpp` for the serial protocol, timekeeping and scan, and
`neo_run.cpp` for MVS initialization, bus handlers, reset, frame and scan.
Neither file gives separate RTC terms. © 2004–2025 Team FB Neo; see
[LICENSE-FBNeo](../LICENSE-FBNeo) and the [reference notes](reference.md).

## Connection and time base

- Cold load samples time once. Stock FBNeo uses `BurnGetLocalTime`; ordinary
  Rust sessions use host UTC. The verification build and `Boot::verification`
  start at Friday 2018-06-01 00:00:00. Neither freezes the clock.
- [Main bus](../src/mvs/board.rs) writes at `0x38xx51` and `0x38xxD1` drive
  DATA, CLK and STB on bits 0, 1 and 2. An aligned word uses its low byte.
  Odd reads in `0x320000..=0x33FFFF` return OUT on bit 7 and TP on bit 6
  above six input bits. The even byte is the sound reply.
- At 100% speed the clock counts 12 MHz main CPU cycles. Reads, writes and
  frame end update the counters. FBNeo starts the next frame at the previous
  instruction overshoot; Rust uses absolute CPU ticks so it counts this time
  only once. Host and watchdog resets discard CPU overshoot, not elapsed RTC
  time. `Calendar::rebase` moves only the timestamp, preserving pins, serial
  state, live time, fractional progress and TP. Neither reset calls chip init.

## Serial behavior

Rising STB executes the four command bits. While STB is low, rising CLK
shifts DATA into the command, least significant bit first. In shift mode the
outgoing command bit enters bit 47 of the time register. OUT is the low bit
in shift and set modes, otherwise the second counter's half-period signal.

| Hex | Effect |
| --- | --- |
| 0 | Return to clock output; restart 64 Hz TP, reducing phase modulo the period. |
| 1 | Enable register shifting. |
| 2 | Decode the register into live time without resetting or stopping the counter. |
| 3 | Latch live time and return to clock output. |
| 4–7 | Run TP at 64, 256, 2048 or 4096 Hz, retaining phase modulo the new period. |
| 8–B | Run TP at intervals of 1, 10, 30 or 60 seconds, clearing phase. |
| C–E | Force TP high until wrap, resume, or stop at the current level and phase. |
| F | No effect. |

Time read packs seconds, minutes, hours and day into one 32-bit word, then
weekday, month (one nibble each) and year into the next. Decimal fields accept
non-BCD input. For example, `FA` decodes to 160 and repacks as `100` hex:
the ninth bit is ORed into the next field, not truncated at each byte. Day
cannot spill into weekday, and a ninth year bit never shifts out to OUT.

The pin takes at most one second carry per update and reduces the remainder
by the **TP period**, not one second. Long periods can therefore leave a
whole second pending even at the next zero-cycle access. Midnight uses a
one-based month in a January-first table with a leap adjustment at index 2.
Rust preserves defined entries; for out-of-bounds month indices
12–15 it uses 31 days rather than relying on undefined memory reads.

## Snapshot continuation

`uPD4990AScan` scans the device and ticks per second under MVS driver data,
not the frame-local cycle cursor. The native/export codec keeps its existing
32 bytes: fraction, pins, command, register, period, phase, TP, seven live
counters and two mode tags. The restored CPU timestamp supplies the cursor;
12 MHz is constant for this profile. No battery storage or host time is read
on restore. A forced-high pulse with low TP is unreachable and rejected.
This is not an FBNeo state-file reader or a variable-speed clock model.

Run `cargo test --locked --all-features --lib mvs::calendar` without ROMs.
The generated 68000 program checks both write aliases and the mirrored read
across host and watchdog resets. Serial tests include the non-BCD overlap,
continuation mid-shift with CLK high, a TP wrap and a corrupted snapshot.
`mise run probe -- calendar` [compares](quality.md#generated-programs-against-fbneo)
commands, shifts and rollovers with the pinned core for months 1–12. It leaves
out 31 December, whose rollover also reads past the pin's month table.
