use native_retroflux_ng::Core;
use retroflux_sdk::{Button, Content, Control, Device, Emulator, Load, NativeSession};
use retroflux_test_host::TestHost;

#[test]
fn generated_board_exercises_both_cpus_and_presents_immediately() {
    let mut host = TestHost::<Core>::load(Content::None).unwrap();
    host.input.push([((0, Button::B.control()), 1)].into());
    host.run_frames(1).unwrap();
    assert_eq!(host.session().system_ram()[0], 0xef);
    let av = host.session().av_info();
    assert_eq!((av.frames_per_second, av.sample_rate_hz), (59.18, 47994.98));
    assert_eq!(host.audio.samples().len(), 811);
    assert!(host.audio.samples().iter().any(|s| s.left != 0));
    let image = host
        .video
        .last_frame()
        .expect("self-test has no startup reallocation");
    assert_eq!((image.width, image.height), (320, 224));
    let pressed = image.data[..4].to_vec();
    host.run_frames(1).unwrap();
    assert_eq!(host.session().system_ram()[0], 0xff);
    assert_ne!(host.video.last_frame().unwrap().data[..4], pressed);
}

#[test]
fn relative_controller_selection_reaches_the_running_guest() {
    for (panel, delta, expected) in [
        ("trackball", 2, 0xfd),
        ("trackball", 250, 0x80),
        ("paddle", 2, 0x01),
        ("paddle", -250, 0x7f),
    ] {
        let mut host = TestHost::<Core>::load(
            Load::content(Content::None).options(&[("retroflux_ng_panel", panel)]),
        )
        .unwrap();
        let x = Control {
            device: Device::Mouse,
            index: 0,
            id: 0,
        };
        host.input.push([((0, x), delta)].into());
        host.run_frames(1).unwrap();
        assert_eq!(host.session().system_ram()[0], expected);
        let saved = host.capture_state().unwrap();
        host.reset().unwrap();
        host.run_frames(1).unwrap();
        // The position restarts at zero and the hidden reset frame repeats
        // the last motion once, as in FBNeo.
        assert_eq!(host.session().system_ram()[0], expected);
        host.restore_state(&saved).unwrap();
        host.run_frames(1).unwrap();
        assert_eq!(host.session().system_ram()[0], expected);
    }
}

#[test]
fn reset_executes_a_hidden_interval_without_host_output() {
    let mut host = TestHost::<Core>::load(Content::None).unwrap();
    host.input.push([((0, Button::B.control()), 1)].into());
    host.run_frames(1).unwrap();
    assert_eq!(host.session().system_ram()[0], 0xef);
    host.reset().unwrap();
    // RAM was cleared and the program has sampled the still-held contact
    // again, but the host hasn't stepped. The interval must not present AV.
    assert_eq!(host.session().system_ram()[0], 0xef);
    assert_eq!(host.video.presentations(), 1);
    assert_eq!(host.audio.samples().len(), 811);
    let state = host.capture_state().unwrap();
    host.run_frames(1).unwrap();
    host.restore_state(&state).unwrap();
    host.run_frames(1).unwrap();
    assert_eq!(
        &host.audio.samples()[811..1622],
        &host.audio.samples()[1622..]
    );
}

#[test]
fn host_owns_backup_ram_across_board_reset_and_reload() {
    let mut host = TestHost::<Core>::load(Content::None).unwrap();
    let mut save = host.save_ram().unwrap();
    assert_eq!(save, vec![0; 65536]);
    save[17] = 0x67;
    host.restore_save_ram(&save).unwrap();
    host.run_frames(2).unwrap();
    host.reset().unwrap();
    assert_eq!(host.save_ram().unwrap(), save);
    host.run_frames(2).unwrap();
    assert_eq!(host.save_ram().unwrap(), save);
    let mut fresh = TestHost::<Core>::load(Content::None).unwrap();
    assert_ne!(fresh.save_ram().unwrap(), save);
    fresh.restore_save_ram(&save).unwrap();
    fresh.run_frames(1).unwrap();
    assert_eq!(fresh.save_ram().unwrap(), save);
}

#[test]
fn the_fixed_clock_is_opt_in() {
    let option = Core::OPTIONS[0];
    assert_eq!(option.default, "utc");
    let mut host = TestHost::<Core>::load(
        Load::content(Content::None).options(&[(option.key, "verification")]),
    )
    .unwrap();
    assert!(host.session_mut().set_option(option.key, "utc").is_err());
    assert!(!host.session().is_failed());
}

#[test]
fn every_declared_option_loads_and_unknown_values_fail() {
    let load = |key, value| {
        NativeSession::<Core>::load(Load::content(Content::None).options(&[(key, value)]))
    };
    let mut session = NativeSession::<Core>::load(Content::None).unwrap();
    for option in Core::OPTIONS {
        let alternate = option
            .values
            .iter()
            .find(|&&v| v != option.default)
            .unwrap();
        assert!(session.set_option(option.key, alternate).is_err());
        assert!(!session.is_failed());
        for value in option.values {
            assert!(load(option.key, value).is_ok(), "{value}");
        }
        assert!(load(option.key, "unknown").is_err(), "{}", option.key);
    }
    for (key, value, bytes) in [
        ("retroflux_ng_panel", "standard", 0x10000),
        ("retroflux_ng_panel", "gambling", 0x12000),
        ("retroflux_ng_card", "1mbit", 0x30000),
    ] {
        let mut host =
            TestHost::<Core>::load(Load::content(Content::None).options(&[(key, value)])).unwrap();
        assert_eq!(host.save_ram().unwrap().len(), bytes, "{value}");
    }
}
