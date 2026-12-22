use serde_json::Value;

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
