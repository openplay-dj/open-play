use super::*;
use serde_json::json;
use std::fs;

fn assert_levels(app: &Studio, volume: f32, db: f32, headroom: bool) {
    app.audio.edit(|e| {
        assert_eq!(e.master, volume);
        assert_eq!(e.mixer.master_volume, volume);
        assert_eq!(e.mixer.master_db, db);
        assert_eq!(e.mixer.master_headroom, headroom);
        assert!(e.decks.iter().all(|d| !d.playing));
    });
}

#[test]
fn master_restore_applies_staged_levels_and_keeps_omitted_values() {
    let dir = std::env::temp_dir().join(format!("openplay-master-restore-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let state = dir.join("live.json");
    let backup = dir.join("set.json");
    let mut app = Studio::new(4, Some(state.clone()), false).unwrap();
    let levels = |master_volume, master_db, master_headroom| engine::MixerSettings {
        master_volume,
        master_db,
        master_headroom,
        ..Default::default()
    };
    app.mixer_settings(levels(0.5, -6., true));
    app.export_backup(backup.clone()).unwrap();
    let mut data: serde_json::Value = serde_json::from_slice(&fs::read(&backup).unwrap()).unwrap();
    app.mixer_settings(levels(0.25, -9., false));
    settle_writer(&mut app);
    app.stage_restore(backup.clone()).unwrap();
    assert_levels(&app, 0.25, -9., false);
    app.apply_restore().unwrap();
    assert_levels(&app, 0.5, -6., true);
    drop(app);
    let mut app = Studio::new(2, Some(state.clone()), false).unwrap();
    assert_levels(&app, 0.5, -6., true);
    let unchanged = fs::read(&state).unwrap();
    for invalid in [
        json!({"master_volume":1.1}),
        json!({"master_db":-13}),
        json!({"master_db":null}),
        json!({"master_headroom":null}),
        json!({"master_headroom":1}),
        json!({"unknown_control":false}),
    ] {
        data["mixer"] = invalid;
        fs::write(&backup, data.to_string()).unwrap();
        assert!(app.stage_restore(backup.clone()).is_err());
        assert!(app.restore_summary().is_none());
        assert_levels(&app, 0.5, -6., true);
        assert_eq!(fs::read(&state).unwrap(), unchanged);
    }
    data.as_object_mut().unwrap().remove("mixer");
    fs::write(&backup, data.to_string()).unwrap();
    app.stage_restore(backup.clone()).unwrap();
    app.apply_restore().unwrap();
    assert_levels(&app, 0.5, -6., true);
    data["mixer"] = json!({"master_volume":0.0, "mono":true});
    fs::write(&backup, data.to_string()).unwrap();
    app.stage_restore(backup.clone()).unwrap();
    app.apply_restore().unwrap();
    assert_levels(&app, 0., -6., true);
    data["mixer"]["master_headroom"] = json!(false);
    fs::write(&backup, data.to_string()).unwrap();
    app.stage_restore(backup).unwrap();
    app.apply_restore().unwrap();
    assert_levels(&app, 0., -6., false);
    drop(app);
    let app = Studio::new(2, Some(state), false).unwrap();
    assert_levels(&app, 0., -6., false);
    assert!(app.audio.edit(|e| e.mixer.mono));
    drop(app);
    fs::remove_dir_all(dir).unwrap();
}
