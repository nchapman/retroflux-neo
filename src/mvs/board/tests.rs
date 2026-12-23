use super::*;
use crate::{catalog::Placement, mvs::tests::fixture};

fn main_bus() -> MainBus {
    MainBus::new(fixture(Placement::Linear))
}

fn program(words: &[u16]) -> Boot {
    let mut bus = fixture(Placement::Linear);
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
fn watchdog_counts_only_the_time_after_the_last_kick() {
    let mut boot = program(&[
        0x13fc, 0, 0x0030, 1,      // MOVE.B #0,watchdog
        0x60f6, // BRA start
    ]);
    boot.advance(Inputs::default()).unwrap();
    assert!(boot.bus.watchdog <= 30);
}
