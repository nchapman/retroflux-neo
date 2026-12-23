//! Generated on-chip register traces and programs. Reference protocol: docs/cps3.md.

use super::*;

const FRT: u32 = 0xffff_fe10;
const WDT: u32 = 0xffff_fe80;
const DMA0: u32 = 0xffff_ff80;
const DMAOR: u32 = 0xffff_ffb0;

#[test]
fn generated_register_trace_matches_pinned_timer_irq_and_dma_handlers() {
    let mut trace = blake3::Hasher::new();
    let mut bus = test_bus(&[]);
    for case in 0..256 {
        bus.on_chip = OnChip::default();
        for j in 0..512 {
            bus.store_byte(WORK + j, (13 * j + 5) as u8).unwrap();
        }
        let clock = (case & 3) << 8;
        for (offset, value) in [
            (0x60, 0x0a00_0000),
            (0x64, 0xb1),
            (0x68, 0xb200_0000),
            (0xe0, 0x980),
            (0xe4, 0xb300_0000),
            (0x1a0, 0xb4),
            (0x1a8, 0xb5),
            (0x14, 0x0002_0010 | clock),
            (0x14, 0x0001_0000 | clock),
            (0x10, 0x0e00_fffe),
            (0x80, 0x5aff_0000),
            (0x80, 0xa520_0000 | ((case & 7) << 16)),
            (0x180, 0x2200_0040),
            (0x184, WORK + 0x140),
            (0x188, 8),
            (0x18c, 0x207 | ((case >> 2) << 10)),
            (0x190, WORK + 0x140),
            (0x194, WORK + 0x180),
            (0x198, 2),
            (0x19c, 0x5a05),
            (0x1b0, 7),
        ] {
            bus.store_long(0xffff_fe00 + offset, value).unwrap();
        }
        for t in 0..128 {
            if t == 16 || t == 24 {
                let channel = u32::from(t == 24);
                bus.store_long(DMA0 + 12 + channel * 16, 0).unwrap();
                bus.store_long(DMA0 + 32 + channel * 8, 0xb4 + channel)
                    .unwrap();
            }
            bus.retire(1 + (t * 3) % 8).unwrap();
            if t % 4 == 3 {
                for offset in [0x10, 0x14, 0x80, 0x180, 0x184, 0x188, 0x18c, 0x198, 0x19c] {
                    let value = bus.long(0xffff_fe00 + offset).unwrap();
                    trace.update(&value.to_le_bytes());
                }
                let (level, vector) = bus.on_chip.interrupt(0);
                trace.update(&level.to_le_bytes());
                trace.update(&vector.to_le_bytes());
            }
        }
        for word in &bus.work[..128] {
            trace.update(&word.to_be_bytes());
        }
    }
    assert_eq!(
        trace.finalize().to_hex().as_str(),
        "e677d4fae56080c7dbac56314456c1d9a67dc646c0a48a74db77a377f8c53cd6"
    );
}

#[test]
fn timer_banks_clear_on_a_and_write_zero_to_acknowledge() {
    let mut bus = test_bus(&[]);
    bus.store_byte(0xe000_0060, 12).unwrap(); // mirrored IPRB
    bus.store_byte(0xffff_fe67, 0xff).unwrap();
    bus.store_word(FRT + 4, 2).unwrap();
    bus.store_byte(FRT + 7, 0x10).unwrap();
    bus.store_byte(FRT + 5, 3).unwrap();
    assert_eq!(bus.word(FRT + 4), Ok(3));
    bus.store_byte(FRT + 7, 0).unwrap();
    assert_eq!(bus.word(FRT + 4), Ok(2));
    bus.store_long(FRT, 0x088f_0000).unwrap();
    assert_eq!(bus.long(FRT), Ok(0x0801_0000));
    bus.retire(15).unwrap();
    assert_eq!(bus.on_chip.interrupt(10), (10, 69));
    bus.retire(1).unwrap();
    assert_eq!(bus.long(FRT), Ok(0x0809_0000));
    assert_eq!(bus.on_chip.interrupt(12), (12, 127));
    bus.store_byte(FRT + 1, 1).unwrap();
    assert_eq!(bus.on_chip.interrupt(12), (12, 70));
    bus.retire(16).unwrap();
    assert_eq!(bus.long(FRT), Ok(0x0809_0000));
    assert!(bus.word(FRT + 1).is_err());
    assert!(bus.store_long(FRT + 2, 0).is_err());
    assert!(bus.long(0xffff_ff00).is_err());
}

#[test]
fn watchdog_requires_keyed_words_and_only_interrupts_in_interval_mode() {
    let mut bus = test_bus(&[]);
    bus.store_word(0xffff_fee2, 0x90).unwrap();
    bus.store_byte(0xffff_fee4, 82).unwrap();
    bus.store_byte(WDT, 0xa5).unwrap();
    bus.store_word(WDT, 0x55ff).unwrap();
    assert_eq!(bus.long(WDT), Ok(0x1f));
    for mode in [0x60, 0x20] {
        bus.store_word(WDT, 0x5aff).unwrap();
        bus.store_word(WDT, 0xa500 | mode).unwrap();
        bus.retire(2).unwrap();
        assert_eq!(bus.on_chip.interrupt(0), (0, 0)); // WDT sampled before base cycle
        bus.retire(1).unwrap();
        assert_eq!(bus.word(WDT), Ok((mode | 0x98) << 8));
        assert_eq!(
            bus.on_chip.interrupt(0),
            if mode == 0x20 { (9, 82) } else { (0, 0) }
        );
        bus.store_word(WDT, 0xa500).unwrap();
        assert_eq!(bus.on_chip.interrupt(0), (0, 0));
    }
}

#[test]
fn external_requests_are_latched_and_fixed_priority_serves_one_unit_per_step() {
    let mut p = Program::new();
    p.emit(&[0xaffe, 0x0009]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    assert!(board.pulse_dreq(2).is_err());
    board.pulse_dreq(1).unwrap();
    board.set_dreq(0, true).unwrap();
    for i in 0..2 {
        let base = DMA0 + 16 * i;
        board.bus.store_long(base, 0).unwrap();
        board.bus.store_long(base + 4, WORK + i * 8).unwrap();
        board.bus.store_long(base + 8, 0xff00_0002).unwrap();
        board.bus.store_long(base + 12, 0x5803).unwrap(); // cannot set TE
    }
    board.bus.store_byte(DMAOR + 3, 7).unwrap();
    assert_eq!(board.bus.long(DMAOR), Ok(1));
    board.cpu.step(&mut board.bus).unwrap();
    assert_eq!(board.system_ram()[..4], [0x400, 0, 0, 0]);
    board.advance(Cabinet::default()).unwrap();
    assert_eq!(board.system_ram()[..4], [0x400, LAST + 1, 0x400, 0]);
    board.pulse_dreq(1).unwrap();
    board.advance(Cabinet::default()).unwrap();
    assert_eq!(board.system_ram()[3], LAST + 1);
    board.reset();
    assert_eq!(board.bus.long(DMAOR), Ok(0));
    assert_eq!(board.bus.long(DMA0 + 12), Ok(0));
}

#[test]
fn generated_program_takes_dma_irq_after_slot_then_timer_and_watchdog() {
    let mut p = Program::new();
    p.words[80] = 0x500;
    p.words[81] = 0x540;
    p.words[82] = 0x580;
    p.load(8, WORK);
    p.store(0xffff_fee2, 0x0fe0);
    p.store(0xffff_fee4, 82 << 8);
    p.store(0xffff_fe60, 13 << 8);
    p.store(0xffff_fe66, 81);
    for (address, value) in [
        (DMA0, 0),
        (DMA0 + 4, WORK + 12),
        (DMA0 + 8, 1),
        (DMA0 + 12, 0xa05),
        (DMA0 + 32, 80),
    ] {
        p.load(1, address);
        p.load(0, value);
        p.emit(&[0x2102]);
    }
    p.load(1, DMAOR);
    p.emit(&[0xe0c0, 0x400e, 0xe001, 0x2102, 0xa000, 0x7201]); // mask 12; DMA; BRA; ADD #1,R2
    p.store(FRT + 4, 6);
    p.store(FRT + 2, 0);
    p.store(FRT, 0x0801);
    p.store(WDT, 0x5ac0);
    p.store(WDT, 0xa520);
    p.emit(&[0xaffe, 0x0009]);
    p.pc = 0x500;
    p.emit(&[0x2822]); // publish R2 only if the slot retired before IRQ entry
    p.store(DMA0 + 14, 0);
    p.store(DMA0 + 34, 80); // refresh the pinned IRQ latch
    p.emit(&[0x002b, 0x0009]);
    p.pc = 0x540;
    p.emit(&[0x7201, 0x1821]);
    p.store(FRT, 0);
    p.emit(&[0x002b, 0x0009]);
    p.pc = 0x580;
    p.emit(&[0x7201, 0x1822]);
    p.store(WDT, 0xa500);
    p.emit(&[0x002b, 0x0009]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    for _ in 0..2 {
        board.advance(Cabinet::default()).unwrap();
        assert_eq!(board.system_ram()[..4], [1, 2, 3, 0x400]);
        board.reset();
        assert_eq!(board.bus.long(WDT), Ok(0x1f));
        assert_eq!(board.bus.long(FRT), Ok(0));
    }
}

#[test]
fn word_dma_yields_to_palette_scheduler_and_invalid_dma_requires_reset() {
    let mut p = Program::new();
    p.words[2] = 2 << 16;
    p.emit(&[0xaffe, 0x0009]);
    let mut board = Board::new(&p.words, &[], [0; 512]).unwrap();
    for destination in [0x040c_00ae, 0] {
        board.bus.store_long(DMA0, 8).unwrap();
        board.bus.store_long(DMA0 + 4, destination).unwrap();
        board.bus.store_long(DMA0 + 8, 1).unwrap();
        board.bus.store_long(DMA0 + 12, 0x601).unwrap();
        board.bus.store_long(DMAOR, 1).unwrap();
        let frame = board.advance(Cabinet::default());
        if destination != 0 {
            assert_eq!(frame.unwrap().transfers, 1);
            assert_eq!(board.bus.word(0x040c_000c), Ok(0));
            assert_eq!(board.bus.long(DMA0 + 12), Ok(0x603));
        } else {
            assert_eq!(frame.err(), Some("unmapped SH-2 word write"));
            assert_eq!(board.bus.long(DMA0 + 12), Ok(0x601));
            assert!(
                board
                    .advance(Cabinet::default())
                    .err()
                    .unwrap()
                    .contains("reset")
            );
        }
        board.reset();
    }
}

#[test]
fn overflow_beats_equal_priority_dma_until_acknowledged() {
    let mut bus = test_bus(&[0x0102_0304]);
    bus.store_byte(0xffff_fe60, 10).unwrap();
    bus.store_byte(0xffff_fe68, 88).unwrap();
    bus.store_word(0xffff_fee2, 0xa00).unwrap();
    bus.store_long(DMA0 + 32, 89).unwrap();
    bus.store_long(DMA0 + 4, WORK).unwrap();
    bus.store_long(DMA0 + 8, 1).unwrap();
    bus.store_long(DMA0 + 12, 0x205).unwrap();
    bus.store_long(DMAOR, 1).unwrap();
    bus.store_long(FRT, 0x0200_ffff).unwrap();
    bus.retire(8).unwrap();
    assert_eq!(bus.on_chip.interrupt(12), (12, 70));
    assert_eq!(bus.on_chip.interrupt(10), (10, 88));
    bus.store_byte(FRT + 1, 0).unwrap();
    assert_eq!(bus.on_chip.interrupt(10), (10, 89));
    bus.store_byte(DMA0 + 15, 0).unwrap();
    assert_eq!(bus.on_chip.interrupt(10), (10, 89));
    bus.store_byte(DMA0 + 35, 89).unwrap();
    assert_eq!(bus.on_chip.interrupt(10), (10, 69));
}
