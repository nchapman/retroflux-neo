use super::*;

fn write(p: &mut Ports, address: u32, value: u16) {
    let [hi, lo] = value.to_be_bytes();
    assert!(p.write(address, hi));
    assert!(p.write(address + 1, lo));
}

#[test]
fn every_counter_mirror_decodes_to_the_same_three_registers() {
    let mut ctl = Controller::default();
    let p = ctl.ports();
    write(p, 0x800150, 0x81a5);
    write(p, 0x800152, 0x805b);
    write(p, 0x80014e, 0x0103);
    let mut mirrors = 0;
    ctl.run_frame(|event, p| {
        if event == Event::Interrupt(2) {
            for base in (0x800000..0x808000).step_by(0x200) {
                let values = [0x14e, 0x150, 0x152].map(|reg| {
                    u16::from_be_bytes([
                        p.read(base + reg, 0).unwrap(),
                        p.read(base + reg + 1, 30).unwrap(),
                    ])
                });
                assert_eq!(values, [0x103, 0x1a4, 0x5a], "mirror {base:x}");
                mirrors += 1;
            }
        }
    });
    assert_eq!(mirrors, 64);
}

#[test]
fn only_the_six_counter_bytes_respond_and_each_mirror_can_reload() {
    let mut ports = Ports::default();
    for address in 0x800000..0x808000 {
        let responds = (0x14e..=0x153).contains(&(address % 512));
        assert_eq!(ports.read(address, 0).is_some(), responds, "{address:x}");
    }
    for mirror in 0..64 {
        let base = 0x800000 + mirror * 512;
        for (reg, seed) in [(0x150, 0x100), (0x152, 0x80)] {
            let value = seed + mirror as u16;
            write(&mut ports, base + reg, 0x8000 | value);
            let high = ports.read(0x800000 + reg, 0).unwrap();
            let low = ports.read(0x807e01 + reg, 0).unwrap();
            assert_eq!(u16::from_be_bytes([high, low]), value);
        }
    }
}

#[test]
fn counter_reads_and_register_splits_match_pinned_raster_frame() {
    // CpsRunRasterFrame(2) with no instruction overshoot.
    let mut ctl = Controller::default();
    for (phase, (a, b, h)) in [(0, 1, 0), (17, 14, 59), (34, 27, 118)]
        .into_iter()
        .enumerate()
    {
        let p = ctl.ports();
        write(p, 0x800150, a);
        write(p, 0x800152, 0x8000 | b);
        write(p, 0x80014e, h);
        let mut interrupts = Vec::new();
        let mut now = 0;
        let mut step = 0u16;
        let frame = ctl.run_frame(|event, p| match event {
            Event::RunTo(end) => {
                assert!(end > now);
                now = end;
                step += 1;
                p.write(0x800114, step as u8);
            }
            Event::Interrupt(level) => {
                // Low bytes must remain latched while the beam advances.
                let values = [0x804150, 0x804152, 0x80414e].map(|addr| {
                    u16::from_be_bytes([
                        p.read(addr, now).unwrap(),
                        p.read(addr + 1, now + 50).unwrap(),
                    ])
                });
                interrupts.push((level, now, values));
            }
        });
        assert_eq!(now, 197886);
        let splits: Vec<_> = frame
            .raster
            .iter()
            .map(|s| (s.start, s.registers[21]))
            .collect();
        match phase {
            0 => {
                assert_eq!(
                    interrupts,
                    [
                        (6, 0, [511, 0, 0]),
                        (4, 16616, [0, 1, 0]),
                        (4, 17371, [511, 0, 0])
                    ]
                );
                assert_eq!(splits, [(0, 6)]);
            }
            1 => {
                assert_eq!(
                    interrupts,
                    [
                        (2, 0, [272, 13, 59]),
                        (4, 9903, [259, 0, 3]),
                        (4, 27275, [3, 0, 3]),
                        (4, 29541, [0, 509, 3])
                    ]
                );
                assert_eq!(splits, [(0, 42), (1, 9)]);
            }
            _ => {
                assert_eq!(
                    interrupts,
                    [
                        (2, 0, [289, 26, 118]),
                        (4, 37183, [7, 0, 2]),
                        (4, 42470, [0, 505, 2])
                    ]
                );
                assert_eq!(splits, [(0, 50), (11, 58), (18, 8)]);
            }
        }
    }
}

#[test]
fn blank_and_raster_interrupts_are_separate_when_delayed() {
    let mut ctl = Controller::default();
    write(ctl.ports(), 0x800150, 0x8001);
    write(ctl.ports(), 0x80014e, 256);
    let mut events = Vec::new();
    ctl.run_frame(|event, _| events.push(event));
    assert_eq!(
        &events[..4],
        &[
            Event::Interrupt(2),
            Event::RunTo(377),
            Event::Interrupt(4),
            Event::RunTo(755)
        ]
    );
}

#[test]
fn inactive_window_and_active_mirrors_preserve_both_banks_on_reset() {
    let mut ctl = Controller::default();
    let p = ctl.ports();
    write(p, 0x700000, 0xabcd);
    write(p, 0x708000, 0x4567);
    assert_eq!(p.read(0x700000, 0), None);
    assert_eq!(p.read(0x70e001, 0), Some(0x67));
    assert!(p.write(0x8040e1, 1));
    assert_eq!(p.read(0x70a000, 0), Some(0xab));
    let frame = ctl.run_frame(|_, _| {});
    assert_eq!(word(frame.objects, 0), 0x4567);
    ctl.reset();
    assert_eq!(ctl.ports().read(0x70c000, 0), Some(0x45));
    let frame = ctl.run_frame(|_, _| {});
    assert_eq!(word(frame.objects, 0), 0xabcd);
}

#[test]
fn output_latches_at_blank_and_palette_updates_only_on_low_pointer_write() {
    let mut ctl = Controller::default();
    let p = ctl.ports();
    assert!(!p.write(0x804040, 0x80));
    assert!(!p.write(0x930000, 0));
    write(p, 0x400008, 0x1234);
    write(p, 0x900000, 0xf0f0);
    write(p, 0x804170, 1);
    p.write(0x80410a, 0x90);
    let frame = ctl.run_frame(|event, p| {
        if event == Event::RunTo(755) {
            write(p, 0x400008, 0x5678);
        }
    });
    assert_eq!(&frame.output[8..10], &[0x12, 0x34]);
    assert_eq!(frame.palette[0], 0);
    ctl.ports().write(0x80410b, 0);
    write(ctl.ports(), 0x900000, 0xf00f);
    let frame = ctl.run_frame(|_, _| {});
    assert_eq!(&frame.output[8..10], &[0x56, 0x78]);
    assert_eq!(frame.palette[0], 0x00ff00);
}
