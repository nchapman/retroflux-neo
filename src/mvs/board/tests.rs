use super::*;
use crate::{
    catalog::{Board, Placement},
    mvs::tests::{banked, fixture, protected},
};

fn main_bus() -> MainBus {
    MainBus::new(fixture(Placement::Linear))
}

fn program(words: &[u16]) -> Boot {
    boot_with_program(fixture(Placement::Linear), words)
}

fn boot_with_program(mut bus: ProgramBus, words: &[u16]) -> Boot {
    for (slot, op) in bus.bios[0x80..]
        .as_chunks_mut::<2>()
        .0
        .iter_mut()
        .zip(words)
    {
        slot.copy_from_slice(&op.to_le_bytes());
    }
    Boot::verification(bus)
}

fn snapshot(boot: &Boot) -> Vec<u8> {
    let mut bytes = vec![0; 240 * 1024];
    boot.save(&mut Writer::new(&mut bytes)).unwrap();
    bytes
}

mod panels;
mod slots;
mod transfers;

#[test]
fn video_checkpoint_runs_without_shortening_the_cpu_segment() {
    let mut fast = program(&[0x4e71, 0x60fc]);
    let mut serial = program(&[0x4e71, 0x60fc]);
    fast.run_display().unwrap();
    assert!(fast.bus.renderer.running());
    serial.run_to(16 * LINE).unwrap();
    serial.bus.video.line_zero();
    serial.run_to(40 * LINE).unwrap();
    serial.bus.video.begin_frame(&serial.bus.program.graphics);
    serial.run_to(FRAME).unwrap();
    serial.bus.video.finish(&serial.bus.program.graphics);
    let adopted = fast
        .bus
        .renderer
        .finish(&mut fast.bus.video, &fast.bus.program.graphics);
    assert!(adopted);
    assert_eq!(
        (fast.cpu.pc(), fast.cpu.ticks),
        (serial.cpu.pc(), serial.cpu.ticks)
    );
    assert!(fast.screen() == serial.screen());
}

// Compare one long run with individually scheduled instructions. Returns
// the long run's work counter, in builds that count and keep fast paths.
fn match_steps(load: impl Fn() -> Boot, ends: &[u64], counter: &str) -> Option<u64> {
    let (mut fast, mut slow) = (load(), load());
    #[cfg(feature = "profile")]
    let _ = crate::profile::take_mvs();
    for &end in ends {
        fast.bus.run_end = end;
        fast.cpu.run_slice(&mut fast.bus, end);
    }
    #[cfg(feature = "profile")]
    let count = crate::profile::take_mvs().find_map(|(k, v)| (k == counter).then_some(v));
    #[cfg(feature = "profile")]
    assert!(count.is_some(), "unknown counter {counter}");
    #[cfg(not(feature = "profile"))]
    let (count, _) = (None, counter);
    let end = *ends.last().unwrap();
    while slow.cpu.ticks < end {
        // BRA to itself consumes its whole budget, not one iteration.
        let idle = slow.bus.stable_word(slow.cpu.pc()) == Some(0x60fe);
        slow.bus.run_end = if idle { end } else { slow.cpu.ticks + 1 };
        let until = slow.bus.run_end;
        slow.cpu.run_slice(&mut slow.bus, until);
    }
    let state = |boot: &mut Boot| {
        // Clock the lazy calendar first, as the frame boundary does.
        boot.bus.calendar.advance(boot.cpu.ticks);
        (snapshot(boot), boot.bus.kick)
    };
    assert_eq!(fast.cpu.pc(), slow.cpu.pc());
    assert!(state(&mut fast) == state(&mut slow));
    count.filter(|_| !cfg!(feature = "diagnostics"))
}

#[test]
fn strobed_byte_polls_match_steps_up_to_the_calendar_edge() {
    const BEQ: u16 = 0x6700;
    const BNE: u16 = 0x6600;
    const BMI: u16 = 0x6b00;
    // Each loop sends D3 to the watchdog and reads calendar/coins into D2.
    for (d3, body, branch, folds) in [
        // MOVE.B D2,D0; ANDI.B #TP,D0
        (0, &[0x1002, 0x0200, 0x40][..], BEQ, true),
        // Mask with AND.B D3,D0 instead.
        (0x40, &[0x1002, 0xc003], BEQ, true),
        // EOR.B D3,D0 toggles a masked bit, then a positive or negative result.
        (1, &[0x1002, 0xb700, 0x0200, 0x41], BEQ, true),
        (2, &[0x1002, 0x0200, 0, 0xb700], BNE, true),
        (0x80, &[0x1002, 0x0200, 0, 0xb700], BMI, true),
        // D4 alternates, so no iteration is a fixed point.
        (1, &[0xb704, 0x1002, 0x0200, 0x40], BEQ, false),
        // A NOP and a longword AND are outside the proof.
        (0, &[0x4e71, 0x1002, 0x0200, 0x40], BEQ, false),
        (0x40, &[0x1002, 0xc083, 0x0200, 0x40], BEQ, false),
    ] {
        let mut words = vec![0x7600 | d3, 0x13c3, 0x30, 1, 0x1439, 0x32, 1];
        words.extend(body);
        words.push(branch | (0x100 - 2 * words.len() as u16));
        words.extend([0x4e71, 0x60fe]);
        for ends in [&[4097][..], &[4097, 93745], &[4097, 93745, 93768], &[95000]] {
            let folded = match_steps(|| program(&words), ends, "m68k.folded_cycles");
            if *ends.last().unwrap() > 93750
                && let Some(folded) = folded
            {
                assert_eq!(folded > 90000, folds, "{body:x?}: {folded}");
            }
        }
    }
}

// Enter cartridge code, where hot loops are eligible for predecoding.
fn cartridge_program(words: &[u16]) -> Boot {
    let mut bus = fixture(Placement::Linear);
    let code = bus.cart[0x200..].as_chunks_mut::<2>().0;
    for (slot, op) in code.iter_mut().zip(words) {
        slot.copy_from_slice(&op.to_le_bytes());
    }
    boot_with_program(bus, &[0x4ef9, 0, 0x200]) // JMP $200
}

#[test]
fn hot_cartridge_loops_match_steps_even_when_operands_are_mirrored() {
    for (compare, batches) in [
        ([0x0010, 0x0002], true),  // an unrelated byte
        ([0x0011, 0x0001], false), // the counter through a RAM mirror
        ([0x0010, 0x0001], false), // the counter itself
    ] {
        // ADDQ.B #1,$100001; CMPI.B #200,compare; BNE.S start
        let [high, low] = compare;
        let words = [0x5239, 0x0010, 1, 0x0c39, 200, high, low, 0x66f0, 0x60fe];
        let folded = match_steps(
            || cartridge_program(&words),
            &[3001, 20000],
            "m68k.folded_cycles",
        );
        if let Some(folded) = folded {
            assert_eq!(folded > 10000, batches, "{compare:x?}: {folded}");
        }
    }
}

#[test]
fn word_streams_to_video_memory_match_individual_writes() {
    let prologue = [
        0x41f9, 0x0010, 0x0000, // LEA $100000,A0
        0x43f9, 0x003c, 0x0002, // LEA VRAM data,A1
        0x33fc, 0x0003, 0x003c, 0x0004, // MOVE.W #3,modulo
        0x33fc, 0x7000, 0x003c, 0x0000, // MOVE.W #$7000,address
        0x30fc, 0x1234, 0x30bc, 0x8765, // MOVE.W #x,(A0)+; MOVE.W #y,(A0)
        0x41f9, 0x0010, 0x0000, 0x707f, // LEA $100000,A0; MOVEQ #127,D0
    ];
    for body in [
        &[0x3298, 0x3298, 0x3298, 0x3298, 0x51c8, 0xfff6][..],
        &[0x32bc, 0x2222, 0x32bc, 0x8000, 0x51c8, 0xfff6],
        &[0x4251, 0x51c8, 0xfffc],
    ] {
        let words = [&prologue[..], body, &[0x60fe]].concat();
        for ends in [&[1531][..], &[1531, 20000]] {
            let streamed = match_steps(|| program(&words), ends, "m68k.traced");
            assert_ne!(streamed, Some(0), "{body:x?}");
        }
    }
}

#[test]
fn service_coin_and_auxiliary_switches_reach_the_active_low_input_port() {
    let mut bus = main_bus();
    bus.input.coins = 0x1d;
    assert_eq!(bus.read8(0, 0x320001) & 0x3f, 2);
}

#[test]
fn card_contacts_byte_lanes_mirrors_and_protection_follow_the_board_wiring() {
    for (mode, status, word) in [
        (Card::Absent, 0xfe, 0xffff),
        (Card::Normal, 0x8e, 0xff34),
        (Card::NormalProtected, 0xce, 0xffab),
        (Card::Wide, 0x8e, 0x1234),
        (Card::WideProtected, 0xce, 0x89ab),
    ] {
        let mut machine = program(&[0x60fe]);
        machine.mount_card(mode);
        if mode != Card::Absent {
            machine.backup()[0x2fffe..].copy_from_slice(&[0x89, 0xab]);
        }
        let bus = &mut machine.bus;
        bus.input.buttons = 1;
        assert_eq!(bus.read8(0, 0x380000), status);
        bus.write16(0, 0xbffffe, 0x1234);
        assert_eq!(bus.read16(0, 0x81fffe), word);
        assert_eq!(
            bus.read16(0, 0x800000),
            if mode == Card::Absent {
                0xffff
            } else if matches!(mode, Card::Normal | Card::NormalProtected) {
                0xff00
            } else {
                0
            }
        );
        assert_eq!(bus.read16(0, 0xd0fffe), 0);
        machine.reset();
        assert_eq!(machine.bus.read16(0, 0x83fffe), word);
    }
}

#[test]
fn cpu_writes_a_card_word_without_unlocking_backup_ram() {
    let mut machine = program(&[
        0x33fc, 0x1234, 0x0080, 0x0000, // MOVE.W #$1234,card
        0x33f9, 0x0082, 0x0000, 0x0010, 0x0000, // MOVE.W mirror,work RAM
        0x60fe,
    ]);
    machine.mount_card(Card::Normal);
    machine.advance(Inputs::default()).unwrap();
    assert_eq!(&machine.system_ram()[..2], &[0x34, 0xff]);
    assert_eq!(&machine.backup()[0x10000..0x10002], &[0, 0x34]);
}

#[test]
fn execute_cold_boot_reads_p1_and_reaches_the_sound_latch() {
    let mut boot = program(&[
        0x1039, 0x0030, 0x0000, // MOVE.B P1,D0
        0x13c0, 0x0010, 0x0001, // MOVE.B D0,work RAM+1
        0x13c0, 0x0032, 0x0000, // MOVE.B D0,sound command
        0x60ec, // BRA start
    ]);
    let mut input = Inputs::default();
    for (n, buttons) in [0x81, 0, 0x18].into_iter().enumerate() {
        input.players[0] = buttons;
        let end = boot.advance(input).unwrap();
        let budget = FRAME * (n as u64 + 1);
        assert!((budget..budget + 16).contains(&end.cycles));
        assert_eq!(end.stack, 0x10ff00);
        assert_eq!(boot.system_ram()[..2], [!buttons, 0]);
        assert_eq!(end.command.unwrap().1, !buttons);
    }
}

#[test]
fn reject_a_cold_checkpoint_with_phantom_processor_carry() {
    let mut boot = Boot::verification(ProgramBus::self_test());
    boot.cpu.ticks = 12;
    let bytes = snapshot(&boot);
    let mut fresh = Boot::verification(ProgramBus::self_test());
    assert!(
        fresh
            .restore(Reader::new(&bytes), bytes.len(), false)
            .is_err()
    );
}

#[test]
fn dedicated_delta_samples_reach_the_board_mixer() {
    fn play(delta: Option<Vec<u8>>) -> Vec<[i16; 2]> {
        let mut program = ProgramBus::self_test();
        program.samples = vec![0x77; 512];
        program.delta = delta;
        program.sound.clear();
        for (reg, data) in [
            (0x11, 0x40),
            (0x12, 1),
            (0x14, 1),
            (0x1a, 0x40),
            (0x1b, 255),
            (0x10, 0x80),
        ] {
            program
                .sound
                .extend([0x3e, reg, 0xd3, 4, 0x3e, data, 0xd3, 5]);
        }
        program.sound.push(0x76);
        let mut boot = Boot::verification(program);
        boot.advance(Inputs::default()).unwrap();
        boot.audio().to_vec()
    }
    assert!(play(None).iter().any(|&[_, r]| r > 0));
    assert!(play(Some(vec![0xff; 512])).iter().any(|&[_, r]| r < 0));
}

#[test]
fn remapping_a_lagging_sound_cpu_can_render_old_audio_before_reset() {
    // An ADPCM-A voice and a running timer A. The interrupt remains masked.
    fn reboot(timer: bool, late: bool) -> Vec<[i16; 2]> {
        let mut program = ProgramBus::self_test();
        program.samples = vec![0x77; 0x10000];
        program.sound.clear();
        for (port, reg, data) in [
            (4, 0x24, 255),
            (4, 0x25, 3),
            (4, 0x27, u8::from(timer)),
            (6, 1, 63),
            (6, 8, 0xdf),
            (6, 0x20, 0xff),
            (6, 0, 1),
        ] {
            program
                .sound
                .extend([0x3e, reg, 0xd3, port, 0x3e, data, 0xd3, port + 1]);
        }
        program.sound.push(0x76);
        let mut boot = Boot::verification(program);
        let end = boot.advance(Inputs::default()).unwrap();
        // Arrange a reset with the Z80 exactly caught up or a cycle behind.
        boot.cpu.ticks = 3 * (end.sound_cycles + u64::from(late));
        boot.reset();
        boot.advance(Inputs::default()).unwrap();
        boot.audio().to_vec()
    }

    let caught_up = reboot(true, false);
    let lagging = reboot(true, true);
    assert!(caught_up != lagging);
    assert!(reboot(false, false) == reboot(false, true));
}

#[test]
fn mirrors_keep_word_byte_lanes_and_sram_write_protection() {
    let mut bus = main_bus();
    bus.write16(0, 0x100020, 0x3456);
    assert_eq!(bus.read8(0, 0x1a0020), 0x34);
    assert_eq!(bus.read8(0, 0x1f0021), 0x56);
    assert_eq!(&bus.ram[32..34], &[0x56, 0x34]);
    bus.write16(0, 0xd00020, 0x3456);
    assert_eq!(bus.read16(0, 0xdf0020), 0);
    bus.write8(0, 0x3a001d, 0);
    bus.write16(0, 0xdf0020, 0xabcd);
    bus.write8(0, 0x3a000d, 0xff);
    bus.write8(0, 0xd00020, 0xff);
    assert_eq!(bus.read16(0, 0xd00020), 0xabcd);
}

#[test]
fn a_new_power_on_reads_the_last_backup_without_restoring_volatile_ram() {
    // Publish the previous boot count to work RAM, then increment the
    // battery word through a different mirror and lock it again.
    let boot = || {
        program(&[
            0x3039, 0x00d0, 0xfffe, // MOVE.W $d0fffe,D0
            0x33c0, 0x0010, 0x0000, // MOVE.W D0,$100000
            0x5240, // ADDQ.W #1,D0
            0x13fc, 0, 0x003a, 0x001d, // enable writes
            0x33c0, 0x00df, 0xfffe, // MOVE.W D0,$dffffe
            0x13fc, 0, 0x003a, 0x000d, // disable writes
            0x33fc, 0, 0x00d0, 0xfffe, // ignored while locked
            0x60fe, // BRA here
        ])
    };
    let mut disk = vec![0; 65536];
    for previous in 0..=2 {
        let mut board = boot();
        board.backup().copy_from_slice(&disk);
        assert_eq!(&board.system_ram()[..2], &[0, 0]);
        board.advance(Inputs::default()).unwrap();
        assert_eq!(&board.system_ram()[..2], &[previous, 0]);
        disk.copy_from_slice(board.backup());
        assert_eq!(&disk[65534..], &[previous + 1, 0]);
        assert!(disk[..65534].iter().all(|&v| v == 0));
    }
}

#[test]
fn cold_boot_drives_native_width_and_the_palette_backdrop() {
    let mut boot = program(&[
        0x33fc, 0x8000, 0x0040, 0x1ffe, // MOVE.W #dark-bit,background
        0x60fe, // BRA here
    ]);
    boot.advance(Inputs::default()).unwrap();
    let (width, pixels) = boot.screen();
    assert_eq!((width, pixels.len()), (320, 320 * 224));
    assert!(pixels.iter().all(|&p| p == 0x040404));
    boot.bus.write8(FRAME, 0x3a0011, 0);
    boot.advance(Inputs::default()).unwrap();
    assert!(boot.screen().1.iter().all(|&p| p == 0x020202));
}

#[test]
fn ignored_video_byte_still_requests_a_line_slice() {
    let mut bus = main_bus();
    bus.video.line_by_line = true;
    bus.video.begin();
    bus.write8(40 * LINE, 0x3c0003, 0xab);
    assert!(bus.video.poll(41 * LINE));
    assert_eq!(bus.read16(41 * LINE, 0x3c0002), 0);
}

#[test]
fn video_ports_wrap_within_bank_and_only_smear_the_even_byte() {
    let mut bus = main_bus();
    bus.write16(0, 0x3c0000, 0x8000);
    bus.write16(0, 0x3c0004, 0xffff);
    bus.write8(0, 0x3c0002, 0x12);
    bus.write8(0, 0x3c0003, 0x23);
    bus.write16(0, 0x3c0002, 0x4567);
    for (address, value) in [(0x8000, 0x1212), (0xffff, 0x4567), (0x7fff, 0)] {
        bus.write16(0, 0x3c0000, address);
        assert_eq!(bus.read16(0, 0x3c0002), value);
        assert_eq!(bus.read8(0, 0x3c0003), 0xff);
    }
}

#[test]
fn palette_bank_does_not_retarget_high_mirrors() {
    let mut bus = main_bus();
    bus.write16(0, 0x400022, 0x9876);
    bus.write8(0, 0x3a000f, 0);
    bus.write16(0, 0x420022, 0xabcd);
    assert_eq!(bus.read16(0, 0x400022), 0xabcd);
    assert_eq!(bus.read16(0, 0x420022), 0x9876);
    assert_eq!(bus.read16(0, 0x402022), 0xffff);
    bus.write8(0, 0x3a001f, 0);
    assert_eq!(bus.read16(0, 0x400022), 0x9876);
}

#[test]
fn display_status_rolls_over_and_irq_lines_require_device_acknowledge() {
    let mut bus = main_bus();
    assert_eq!(bus.read16(0, 0x3c0006), 496 << 7);
    assert_eq!(bus.read16(16 * LINE, 0x3c0006), 248 << 7);
    bus.write16(0, 0x3c0006, 0x30);
    bus.write16(0, 0x3c000a, 2);
    bus.video.poll(19);
    assert_eq!(bus.irq(), 0);
    bus.video.poll(20);
    assert_eq!(bus.irq(), 2);
    bus.acknowledge(2);
    assert_eq!(bus.irq(), 2);
    bus.video.vblank(FRAME);
    assert_eq!(bus.irq(), 1);
    bus.write16(FRAME, 0x3c000c, 4);
    assert_eq!(bus.irq(), 2);
    bus.write16(FRAME, 0x3c000c, 2);
    assert_eq!(bus.irq(), 0);
}

#[test]
fn watchdog_restart_retains_work_and_backup_ram_and_runs_one_interval() {
    let mut boot = program(&[
        0x5279, 0x0010, 0,      // ADDQ.W #1,work
        0x60fe, // no watchdog strobes
    ]);
    boot.bus.backup[3] = 0x42;
    boot.bus.watchdog = 8 * FRAME;
    boot.bus.writable = true;
    boot.advance(Inputs::default()).unwrap();
    assert!(boot.bus.writable); // exactly eight frames is not an expiry
    let end = boot.advance(Inputs::default()).unwrap();
    assert!(!boot.bus.writable);
    assert_eq!(&boot.system_ram()[..2], &[2, 0]);
    assert_eq!(boot.bus.backup[3], 0x42);
    assert!((2 * FRAME..2 * FRAME + 16).contains(&end.cycles));
    assert!(boot.bus.watchdog < FRAME + 16);
    boot.reset();
    assert_eq!(&boot.system_ram()[..2], &[0, 0]);
}

#[test]
fn idle_branch_consumes_the_remaining_sek_budget_before_charging_its_cycles() {
    let mut boot = program(&[0x60fe]);
    boot.run_to(16 * LINE).unwrap();
    assert_eq!(boot.cpu.ticks, 16 * LINE + 10);
}

#[test]
fn a_second_relative_reload_subtracts_from_the_already_shortened_budget() {
    let mut boot = program(&[
        0x33fc, 0x30, 0x003c, 6, 0x33fc, 72, 0x003c, 10, // at 20: deadline 180
        0x33fc, 67, 0x003c, 10, // at 40: deadline 190
        0x60fe,
    ]);
    // Two SekRunAdjust calls relative to the same segment: 200-20-10.
    boot.bus.segment = 200;
    boot.bus.run_end = 200;
    boot.cpu.run_slice(&mut boot.bus, 200);
    assert_eq!(boot.cpu.ticks, 180); // run to 170, then charge BRA
    assert_eq!(boot.bus.video.deadline(), Some(190));
    boot.run_to(200).unwrap();
    assert_eq!(boot.bus.irq(), 0); // BRA overshoots to exactly 200
    boot.run_to(220).unwrap();
    assert_eq!(boot.bus.irq(), 2);
}

#[test]
fn relative_timer_shortens_an_active_run_before_the_idle_loop() {
    let mut boot = program(&[
        0x33fc, 0x30, 0x003c, 6, // enable relative scanline interrupt
        0x33fc, 32, 0x003c, 10, // due at 20 + (32 + 8) * 2
        0x60fe,
    ]);
    boot.run_to(105).unwrap();
    assert_eq!(boot.cpu.ticks, 110);
    // The instruction overshot the timer; poll only on the next run.
    assert_eq!(boot.bus.irq(), 0);
    boot.run_to(200).unwrap();
    assert_eq!(boot.bus.irq(), 2);
}

#[test]
fn watchdog_counts_only_the_time_after_the_last_kick() {
    let mut boot = program(&[
        0x13fc, 0, 0x0030, 1,      // MOVE.B #0,watchdog
        0x60f6, // BRA start
    ]);
    boot.advance(Inputs::default()).unwrap();
    assert!(boot.bus.watchdog <= 30);
}

#[test]
fn program_bank_writes_use_either_lane_and_remap_on_slot_select_and_reset() {
    let mut boot = Boot::verification(banked());
    let bus = &mut boot.bus;
    bus.write8(0, 0x2fffef, 1);
    assert_eq!(bus.read16(0, 0x200000), 0x6666);
    bus.write8(0, 0x2ffff0, 0xf9);
    assert_eq!(bus.read16(0, 0x2ffffe), 0xaaaa);
    assert_eq!(bus.read16(0, 0x080000), 0x7777);
    bus.write8(0, 0x2fffff, 7); // absent bank falls back to the first
    assert_eq!(bus.read16(0, 0x200000), 0x6666);
    bus.write16(0, 0x2ffffe, 0x0201);
    assert_eq!(bus.read8(0, 0x200000), 0xaa);
    bus.write8(0, 0x380021, 0xff);
    assert_eq!(bus.read16(0, 0x200000), 0x6666);
    bus.write8(0, 0x2fffff, 1);
    boot.reset();
    assert_eq!(boot.bus.read16(0, 0x200000), 0x6666);
}

#[test]
fn snapshot_restores_the_executing_program_bank_and_rejects_absent_pages() {
    fn machine() -> Boot {
        let mut media = banked();
        // MOVE.W #1,$2ffff0; JMP $200000. Only the selected page loops.
        let words = [0x33fc_u16, 1, 0x002f, 0xfff0, 0x4ef9, 0x0020, 0];
        media.cart[0x200000..0x200002].copy_from_slice(&0x60fe_u16.to_le_bytes());
        boot_with_program(media, &words)
    }

    let mut boot = machine();
    assert_eq!(boot.advance(Inputs::default()).unwrap().pc, 0x200000);
    let mut bytes = vec![0; 240 * 1024];
    let mut writer = Writer::new(&mut bytes);
    boot.save(&mut writer).unwrap();
    // Locate the bank latch by changing only the selected program page.
    boot.bus.write8(boot.cpu.ticks, 0x2fffff, 0);
    let mut other = vec![0; bytes.len()];
    boot.save(&mut Writer::new(&mut other)).unwrap();
    boot.bus.write8(boot.cpu.ticks, 0x2fffff, 1);
    let latch = bytes.iter().zip(&other).position(|(a, b)| a != b).unwrap();
    assert_eq!(bytes[latch], 1);
    let mut fresh = machine();
    for invalid in [2, 9, 255] {
        bytes[latch] = invalid;
        assert!(
            fresh
                .restore(Reader::new(&bytes), bytes.len(), true)
                .is_err()
        );
        assert_eq!(fresh.bus.read16(0, 0x200000), 0x6666);
        assert_eq!(fresh.start, 0);
    }
    bytes[latch] = 1;
    fresh
        .restore(Reader::new(&bytes), bytes.len(), true)
        .unwrap();
    assert_eq!(fresh.bus.read16(0, 0x200000), 0x60fe);
    assert_eq!(
        fresh.advance(Inputs::default()),
        boot.advance(Inputs::default())
    );
}

#[test]
fn restore_rejects_frame_boundaries_the_scheduler_cannot_produce() {
    let running = || {
        let mut boot = Boot::verification(ProgramBus::self_test());
        boot.advance(Inputs::default()).unwrap();
        boot
    };
    let restore =
        |boot: &mut Boot, bytes: &[u8]| boot.restore(Reader::new(bytes), bytes.len(), true);
    let mut target = running();
    let before = snapshot(&target);
    restore(&mut target, &before).unwrap();
    let cases: [fn(&mut Boot); 8] = [
        |boot| boot.start += 1,
        // Otherwise valid boundaries: too late, then before the first frame.
        |boot| {
            boot.start = (i64::MAX as u64 / FRAME + 1) * FRAME;
            boot.cpu.ticks = boot.start;
        },
        |boot| {
            boot.start = 0;
            boot.cpu.ticks = 0;
        },
        |boot| boot.cpu.ticks = boot.start - 1,
        |boot| boot.cpu.ticks = boot.start + LINE + 1,
        |boot| boot.bus.watchdog = 10 * FRAME + 1,
        |boot| boot.bus.reply_reads = 1 << 63,
        |boot| boot.bus.command = Some((boot.cpu.ticks + 1, 0)),
    ];
    for (i, corrupt) in cases.into_iter().enumerate() {
        let mut source = running();
        corrupt(&mut source);
        let error = restore(&mut target, &snapshot(&source)).unwrap_err();
        assert_eq!(error.to_string(), "invalid MVS frame boundary", "case {i}");
        assert!(snapshot(&target) == before, "case {i}");
    }
}

#[test]
fn restore_rejects_a_command_value_without_a_command() {
    let mut boot = program(&[0x13fc, 0x5a, 0x0032, 0, 0x60fe]); // send $5a
    boot.advance(Inputs::default()).unwrap();
    let mut bytes = snapshot(&boot);
    boot.bus.command = None;
    let flag = bytes.iter().zip(snapshot(&boot)).position(|(a, b)| *a != b);
    bytes[flag.unwrap()] = 0;
    let error = boot
        .restore(Reader::new(&bytes), bytes.len(), true)
        .unwrap_err();
    assert_eq!(error.to_string(), "invalid MVS frame boundary");
}
