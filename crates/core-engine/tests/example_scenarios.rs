use core_engine::CascadeScenario;
use std::fs;
use std::path::PathBuf;

#[test]
fn all_example_scenarios_deserialize_and_compile() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples")
        .join("scenarios");

    let mut json_count = 0usize;
    let entries = fs::read_dir(&dir).expect("examples/scenarios dizini okunabilmeli");
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("Senaryo JSON okunabilmeli");
        let mut scenario: CascadeScenario = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("{} deserialize hatası: {e}", path.display()));
        scenario
            .rebuild_caches()
            .unwrap_or_else(|e| panic!("{} formül/tablo derleme hatası: {e}", path.display()));
        assert!(
            !scenario.stages.is_empty(),
            "{} en az 1 kaskat adımı içermeli",
            path.display()
        );
        assert!(
            scenario.loop_hz >= core_engine::MIN_LOOP_HZ
                && scenario.loop_hz <= core_engine::MAX_LOOP_HZ,
            "{} geçersiz loop_hz: {}",
            path.display(),
            scenario.loop_hz
        );
        json_count += 1;
    }
    assert_eq!(json_count, 3, "Tam olarak 3 örnek senaryo JSON doğrulanmalı");
}
