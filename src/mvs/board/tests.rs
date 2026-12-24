use super::*;
use crate::{
    catalog::Placement,
    mvs::tests::{banked, fixture},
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
    fast.bus
        .renderer
        .finish(&mut fast.bus.video, &fast.bus.program.graphics);
    assert_eq!(
        (fast.cpu.pc(), fast.cpu.ticks),
        (serial.cpu.pc(), serial.cpu.ticks)
    );
    assert!(fast.screen() == serial.screen());
}

#[test]
fn strobed_byte_poll_matches_steps_up_to_the_calendar_edge() {
    let words = [
        0x13c3, 0x30, 1, // send a byte to the watchdog
        0x1439, 0x32, 1, // read calendar/coins into D2
        0x1002, 0x0200, 0x40, // mask TP in D0
        0x67ec, 0x4e71, 0x60fe,
    ];
    let mut fast = program(&words);
    let mut slow = program(&words);
    #[cfg(feature = "profile")]
    let _ = crate::profile::take_mvs();
    for end in [4097, 93745, 93768] {
        fast.bus.run_end = end;
        fast.cpu.run_slice(&mut fast.bus, end);
        while slow.cpu.ticks < end {
            slow.bus.run_end = slow.cpu.ticks + 1;
            slow.cpu.run_slice(&mut slow.bus, slow.cpu.ticks + 1);
        }
        assert_eq!(fast.cpu.pc(), slow.cpu.pc());
        assert_eq!(fast.cpu.ticks, slow.cpu.ticks);
        assert_eq!(fast.bus.kick, slow.bus.kick);
        assert_eq!(
            fast.bus.calendar.read(fast.cpu.ticks),
            slow.bus.calendar.read(slow.cpu.ticks)
        );
    }
    #[cfg(all(feature = "profile", not(feature = "diagnostics")))]
    assert!(crate::profile::take_mvs().any(|(k, v)| k == "m68k.folded_cycles" && v > 90000));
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
    let mut bytes = vec![0; 240 * 1024];
    boot.save(&mut Writer::new(&mut bytes)).unwrap();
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
