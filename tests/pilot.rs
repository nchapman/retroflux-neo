use serde_json::Value;

#[test]
fn cps_pilot_needs_no_bios_and_keeps_all_four_channels() {
    let plan: Value =
        serde_json::from_str(include_str!("../suites/gameplay/presets/cps1.json")).unwrap();
    assert!(plan.get("firmware").is_none());
    let cases = plan["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0]["content"], "roms/ffight.zip");
    assert_eq!(cases[0]["compare"], "video,audio,av,system");
    let choices = cases[0]["choices"].as_array().unwrap();
    for action in ["idle", "select", "start", "b", "right+b"] {
        assert!(choices.iter().any(|c| c == action));
    }
    assert!(choices.len() <= 8);
}

#[test]
fn mvs_pilot_can_release_coin_start_and_play_on_the_classic_pad() {
    let plan: Value = serde_json::from_str(include_str!("../suites/gameplay/presets/mvs.json"))
        .expect("valid MVS preset");
    let options = plan["reference_options"].as_array().unwrap();
    assert!(options.iter().any(|v| v == "fbneo-neogeo-mode=MVS_EUR"));
    let cases = plan["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1, "review one pilot before batching");
    let choices = cases[0]["choices"].as_array().unwrap();
    for input in ["idle", "select", "start", "right", "right+b", "a"] {
        assert!(choices.iter().any(|v| v == input), "missing {input}");
    }
    assert!(choices.len() <= 8, "Lab limits decisions to eight choices");
}
