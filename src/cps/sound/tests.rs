use super::*;

#[test]
fn writes_finish_old_latch_reads_before_replacing_the_command() {
    let mut program = vec![0; 0x10000];
    program[..13].copy_from_slice(&[
        0x3a, 8, 0xf0, 0x32, 0, 0xd0, // first read to RAM
        0x3a, 8, 0xf0, 0x32, 1, 0xd0, // second read
        0x76,
    ]);
    let mut sound = Sound::new(Roms {
        program,
        ..Default::default()
    });
    sound.latch(0, 0x12);
    sound.latch(50, 0x34);
    assert_eq!(sound.cycles(), 26);
    sound.sync(140);
    assert_eq!(&sound.bus.ram[..2], &[0x12, 0x34]);
}

#[test]
fn out_of_range_banks_fall_back_to_the_first_rom_page() {
    let program = (0..0x10000).map(|a| (a >> 14) as u8).collect();
    let mut bus = Sound::new(Roms {
        program,
        ..Default::default()
    })
    .bus;
    assert_eq!(bus.read(0, 0x8000), 2);
    bus.write(0, 0xf004, 0x11);
    assert_eq!(bus.read(0, 0xbfff), 3);
    bus.write(0, 0xf004, 2);
    assert_eq!(bus.read(0, 0xbfff), 0);
    assert_eq!(bus.read(0, 0x7fff), 1);
}

#[test]
fn timer_period_changes_only_apply_on_reload_and_flags_clear_independently() {
    let mut bus = Sound::new(Roms::default()).bus;
    for (reg, v) in [(0x10, 255), (0x11, 3), (0x12, 255), (0x14, 15), (0x11, 2)] {
        bus.write(0, 0xf000, reg);
        bus.write(0, 0xf001, v);
    }
    bus.timers.advance(0, false);
    bus.timers.advance(71, false);
    assert!(!bus.irq());
    bus.timers.advance(75, false);
    assert_eq!(bus.read(75, 0xf001), 1);
    bus.write(76, 0xf000, 0x14);
    bus.write(76, 0xf001, 0x1f);
    bus.timers.advance(76, false);
    bus.timers.advance(218, false);
    assert!(!bus.irq());
    bus.timers.advance(219, false);
    assert!(bus.irq());
    bus.timers.advance(1145, false);
    assert_eq!(bus.read(1145, 0xf001), 3);
    bus.write(1146, 0xf001, 0x20);
    assert_eq!(bus.read(1146, 0xf001), 1);
    bus.write(1147, 0xf001, 0x10);
    bus.timers.advance(4000, false);
    assert!(!bus.irq());
}

#[test]
fn timer_segment_collects_both_expiries_in_its_last_t_state() {
    let mut sound = Sound::new(Roms::default());
    // B starts at zero; start A 1072 cycles later. The NOP ending
    // at 1144 crosses A (1143.52) and leaves B (1144.28) inside the
    // final T-state accounted for by BurnTimerUpdate.
    for (reg, v) in [(0x10, 255), (0x11, 3), (0x12, 255), (0x14, 14)] {
        sound.bus.write(0, 0xf000, reg);
        sound.bus.write(0, 0xf001, v);
    }
    sound.sync(2680);
    sound.bus.write(1072, 0xf001, 15);
    sound.sync(2860);
    assert_eq!(sound.cycles(), 1144);
    assert_eq!(sound.bus.read(1144, 0xf001), 3);
}

#[test]
fn crossing_instruction_retires_before_timer_irq_and_starts_the_next_period() {
    let mut program = vec![0; 0x10000];
    program[..4].copy_from_slice(&[0xfb, 0x76, 0x18, 0xfd]); // EI, HALT, loop
    program[0x38..0x3e].copy_from_slice(&[0x3e, 0x55, 0x32, 0, 0xd0, 0x76]);
    let mut sound = Sound::new(Roms {
        program,
        ..Default::default()
    });
    for (reg, v) in [(0x10, 255), (0x11, 3), (0x14, 5)] {
        sound.bus.write(2, 0xf000, reg);
        sound.bus.write(2, 0xf001, v);
    }
    sound.sync(180);
    assert!(!sound.bus.irq());
    sound.sync(185);
    assert_eq!(sound.cycles(), 76);
    assert_eq!(sound.bus.timers.deadlines[0].map(|d| d.cycle), Some(147));
    assert_eq!(sound.bus.ram[0], 0);
    sound.sync(300);
    assert_eq!(sound.bus.ram[0], 0x55);
}

#[test]
fn running_without_irq_enable_does_not_set_status_but_disabling_does_not_ack() {
    let mut timers = Timers {
        selected: 0x14,
        a: 1023,
        ..Timers::default()
    };
    timers.write(0, 1);
    timers.advance(72, false);
    assert_eq!(timers.status, 0);
    timers.write(76, 5);
    timers.advance(144, false);
    timers.write(145, 0);
    assert_eq!(timers.status, 1);
    timers.write(146, 0x10);
    assert_eq!(timers.status, 0);
}

#[test]
fn multi_channel_command_retains_the_low_table_byte_after_the_first_voice() {
    let mut rom = vec![0; 0x40000];
    rom[0x108..0x10e].copy_from_slice(&[0, 4, 0, 0, 4, 1]);
    rom[8..14].copy_from_slice(&[0, 4, 0, 0, 4, 8]);
    rom[16..22].copy_from_slice(&[0, 0, 0, 4, 0, 0]);
    let mut chip = oki::Oki::new(rom);
    chip.write(0xa1);
    chip.write(0xe0);
    assert_eq!(chip.status(), 14);
    for _ in 0..21 {
        chip.next();
    }
    assert_eq!(chip.status(), 12);
    chip.write(0x82);
    chip.write(0x10);
    assert_eq!(chip.status(), 12);
}

#[test]
fn timer_a_in_csm_mode_keys_the_carrier_without_an_irq() {
    let mut sound = Sound::new(Roms::default());
    for (reg, v) in [
        (0x20, 0x80),
        (0x98, 31),
        (0x10, 255),
        (0x11, 3),
        (0x14, 129),
    ] {
        sound.bus.write(0, 0xf000, reg);
        sound.bus.write(0, 0xf001, v);
    }
    sound.finish(167700, 167700);
    assert!(!sound.bus.irq());
    assert!(sound.stereo.iter().all(|s| s[0] == 0));
    assert!(sound.stereo.iter().any(|s| s[1] != 0));
}

fn sample() -> oki::Oki {
    let mut rom = vec![0; 0x40000];
    rom[8..14].copy_from_slice(&[0, 4, 0, 0, 4, 1]);
    rom[0x400] = 0x7f;
    oki::Oki::new(rom)
}

#[test]
fn high_nibble_first_then_linear_tail_after_busy_flag_drops() {
    let mut chip = sample();
    chip.write(0x81);
    chip.write(0x10);
    let mut out = [0; 25];
    for (i, v) in out.iter_mut().enumerate() {
        *v = chip.next();
        assert_eq!(chip.status(), u8::from(i < 20));
    }
    assert_eq!(
        out,
        [
            0, 0, 0, 0, 0, 0, 0, 14, 36, 58, 80, 102, 124, 124, 76, 28, -20, -68, -115, -163, -139,
            -113, -87, -62, -36
        ]
    );
}

#[test]
fn busy_voice_ignores_retrigger_and_stop_mask_is_selective() {
    let mut chip = sample();
    chip.write(0x81);
    chip.write(0x90);
    assert_eq!(chip.status(), 9);
    for _ in 0..10 {
        chip.next();
    }
    chip.write(0x08);
    assert_eq!(chip.status(), 8);
    chip.write(0x81);
    chip.write(0x83);
    for _ in 0..11 {
        chip.next();
    }
    assert_eq!(chip.status(), 0);
}

#[test]
fn empty_sample_sockets_cannot_restore_an_active_voice() {
    use retroflux_state::{Reader, Writer};
    let mut sampled = Sound::new(Roms::default());
    sampled.bus.oki = sample();
    sampled.bus.write(0, 0xf002, 0x81);
    sampled.bus.write(0, 0xf002, 0x10);
    assert_eq!(sampled.status(), 1);
    let mut state = vec![0; 65536];
    sampled.save(&mut Writer::new(&mut state)).unwrap();
    assert!(sampled.decode(&mut Reader::new(&state), 0, 0).is_ok());
    let mut fm_only = Sound::new(Roms::default());
    assert!(fm_only.decode(&mut Reader::new(&state), 0, 0).is_err());
    fm_only.bus.write(0, 0xf002, 0x81);
    fm_only.bus.write(0, 0xf002, 0x10);
    assert_eq!(fm_only.bus.read(0, 0xf002), 0);
    fm_only.finish(167700, 167700);
    assert_eq!(fm_only.samples(), &[0; 805]);
}
