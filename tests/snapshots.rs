use native_retroflux_ng::Core;
use retroflux_sdk::{Button, Content, Load};
use retroflux_test_host::TestHost;

fn cold() -> TestHost<Core> {
    TestHost::load(Load::content(Content::None).options(&[("retroflux_ng_clock", "verification")]))
        .unwrap()
}

fn direction(host: &mut TestHost<Core>, button: Button) {
    host.input.push([((0, button.control()), 1)].into());
    host.run_frames(1).unwrap();
}

fn same_machine(a: &mut TestHost<Core>, b: &mut TestHost<Core>) {
    assert!(a.capture_state().unwrap() == b.capture_state().unwrap());
    assert!(a.session().system_ram() == b.session().system_ram());
}

#[test]
fn verification_boot_and_restored_branch_match_an_uninterrupted_machine() {
    let (mut witness, mut source) = (cold(), cold());
    same_machine(&mut source, &mut witness);
    for host in [&mut source, &mut witness] {
        host.run_frames(67).unwrap();
        direction(host, Button::Left);
    }
    same_machine(&mut source, &mut witness);
    let checkpoint = source.capture_state().unwrap();
    let mut branch = cold();
    branch.restore_state(&checkpoint).unwrap();
    same_machine(&mut branch, &mut witness);
    for id in [
        Button::Right,
        Button::Right,
        Button::Left,
        Button::Up,
        Button::Down,
    ] {
        direction(&mut witness, id);
        direction(&mut branch, id);
        assert_eq!(branch.video.last_frame(), witness.video.last_frame());
        assert_eq!(branch.audio.samples(), &witness.audio.samples()[68 * 811..]);
        same_machine(&mut branch, &mut witness);
    }
}

#[test]
fn four_player_cabinet_with_card_resumes_on_a_fresh_load() {
    use retroflux_test_host::conformance::{Channel, Checks, Frame};

    let load = Load::content(Content::None).options(&[
        ("retroflux_ng_clock", "verification"),
        ("retroflux_ng_panel", "four-player"),
        ("retroflux_ng_card", "normal"),
    ]);
    Checks::<Core>::new(load, &[Frame::default(); 3])
        .memory(&[Channel::System, Channel::Save])
        .with_state()
        .restore(1)
        .unwrap();
}

#[test]
fn restoring_volatile_state_does_not_roll_back_host_storage() {
    let mut host = cold();
    let state = host.capture_state().unwrap();
    let backup = vec![0x5a; 65536];
    host.restore_save_ram(&backup).unwrap();
    host.run_frames(3).unwrap();
    host.restore_state(&state).unwrap();
    assert!(host.save_ram().unwrap() == backup);
    host.run_frames(1).unwrap();
    assert!(host.save_ram().unwrap() == backup);
}

#[test]
fn memory_card_is_host_owned_and_snapshots_require_the_same_wiring() {
    let load = |mode| {
        TestHost::<Core>::load(Load::content(Content::None).options(&[
            ("retroflux_ng_clock", "verification"),
            ("retroflux_ng_card", mode),
        ]))
        .unwrap()
    };
    let mut host = load("normal");
    let mut disk = host.save_ram().unwrap();
    assert_eq!(disk.len(), 0x30000);
    disk[0xffff] = 0x23;
    disk[0x10001] = 0xab;
    disk[0x2ffff] = 0x45;
    let state = host.capture_state().unwrap();
    host.restore_save_ram(&disk).unwrap();
    host.run_frames(2).unwrap();
    host.reset().unwrap();
    host.restore_state(&state).unwrap();
    host.run_frames(1).unwrap();
    assert!(host.save_ram().unwrap() == disk);
    let mut fresh = load("normal");
    fresh.restore_save_ram(&disk).unwrap();
    fresh.restore_state(&host.capture_state().unwrap()).unwrap();
    fresh.run_frames(1).unwrap();
    assert!(fresh.save_ram().unwrap() == disk);
    for mode in ["disabled", "normal-protected", "1mbit", "1mbit-protected"] {
        let mut other = load(mode);
        let before = other.capture_state().unwrap();
        assert!(other.restore_state(&state).is_err());
        assert!(other.capture_state().unwrap() == before);
    }
}

#[test]
fn bad_length_damage_and_wrong_clock_are_atomic() {
    let (mut host, mut witness) = (cold(), cold());
    let before = host.capture_state().unwrap();
    host.run_frames(6).unwrap();
    witness.run_frames(6).unwrap();
    let mut damaged = before.clone();
    damaged[12345] ^= 1;
    let other = TestHost::<Core>::load(Content::None)
        .unwrap()
        .capture_state()
        .unwrap();
    for invalid in [&before[..17], &damaged, &other] {
        assert!(host.restore_state(invalid).is_err());
        assert!(!host.session().is_failed());
        same_machine(&mut host, &mut witness);
        host.run_frames(1).unwrap();
        witness.run_frames(1).unwrap();
        assert_eq!(host.audio.samples(), witness.audio.samples());
        assert_eq!(host.video.last_frame(), witness.video.last_frame());
    }
}
