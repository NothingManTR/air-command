use super::*;
use std::path::Path;

#[test]
fn load_and_validate_baltic_watch_assets() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets_root = manifest_dir.join("../../assets");
    let data = load_game_data(&assets_root, "scenarios/m1_baltic_watch.json")
        .expect("Failed to load and validate Baltic Watch assets");

    assert_eq!(data.theater.id, "baltic_shield");
    assert_eq!(data.theater.dem.cols, 500);
    assert_eq!(data.theater.dem.rows, 500);
    assert_eq!(data.theater.hvas.len(), 3);
    assert!(data.units.contains_key("unit_long_sam"));
    assert!(data.units.contains_key("track_civilian_airliner"));
    assert_eq!(data.escalation_rules.tiers.len(), 5);
}
