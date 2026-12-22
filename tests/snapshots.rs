use native_retroflux_neo::Core;
use retroflux_sdk::{Content, Control, Device};
use retroflux_test_host::TestHost;

fn cold() -> TestHost<Core> {
    TestHost::load_with_options(Content::None, &[("retroflux_neo_clock", "verification")]).unwrap()
}

fn direction(host: &mut TestHost<Core>, id: u32) {
    let pad = Control {
        device: Device::Joypad,
        index: 0,
        id,
    };
    host.input.push([((0, pad), 1)].into());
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
        direction(host, 6);
    }
    same_machine(&mut source, &mut witness);
    let checkpoint = source.capture_state().unwrap();
    let mut branch = cold();
    branch.restore_state(&checkpoint).unwrap();
    same_machine(&mut branch, &mut witness);
    for id in [7, 7, 6, 4, 5] {
        direction(&mut witness, id);
        direction(&mut branch, id);
        assert_eq!(branch.video.last_frame(), witness.video.last_frame());
        assert_eq!(branch.audio.samples(), &witness.audio.samples()[68 * 811..]);
        same_machine(&mut branch, &mut witness);
    }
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
