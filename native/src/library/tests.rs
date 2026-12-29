use super::*;

#[test]
fn snapshot_shares_previews_and_index_until_edited() -> Result<(), String> {
    let mut lib = Library::open(None)?;
    let row = lib.add("original.wav".into());
    lib.set_preview(row, &[[0.5; 3]; BINS], 2.);
    let snapshot = lib.clone();
    assert!(Arc::ptr_eq(&lib.rows[row], &snapshot.rows[row]));
    lib.edit_row(row).cues[0] = Some(1.);
    assert_eq!(snapshot.rows[row].cues[0], None);
    assert!(!Arc::ptr_eq(&lib.rows[row], &snapshot.rows[row]));
    let old = &snapshot.rows[row].path;
    assert_eq!(lib.add(old.clone()), row);
    assert!(Arc::ptr_eq(&lib.by_path, &snapshot.by_path));
    assert!(Arc::ptr_eq(
        &lib.rows[row].overview,
        &snapshot.rows[row].overview
    ));
    lib.relink(row, "moved.wav".into())?;
    assert_eq!(lib.index(old), None);
    assert_eq!(snapshot.index(old), Some(row));
    assert!(lib.rows[row].overview.is_empty());
    assert_eq!(snapshot.rows[row].overview[0], [0.5; 3]);
    Ok(())
}

#[test]
fn preserves_rows_across_moves_and_restarts() {
    let root = std::env::temp_dir().join(format!("open-play-library-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let file = root.join("state/library.json");
    let old = root.join("original.wav");
    let moved = root.join("moved.wav");
    let other = root.join("other.wav");
    let mut library = Library::open(Some(file.clone())).unwrap();
    let first = library.add(old.clone());
    assert_eq!(library.add(old.clone()), first);
    assert_eq!(library.add(other.clone()), 1);
    let set = library.create_crate("Warm up").unwrap();
    library.toggle_member(set, first).unwrap();
    library.rename_crate(set, "Opening").unwrap();
    library.set_preview(first, &[[1.0; 3]], 1.0);
    library.save().unwrap();
    assert!(library.relink(first, other).is_err());
    assert_eq!(library.rows[first].path, old);
    library.relink(first, moved.clone()).unwrap();
    assert!(library.rows[first].overview.is_empty());
    assert_eq!(library.rows[first].seconds, 0.0);
    let mut bins = vec![[0.0; 3]; BINS * 2];
    bins[0][0] = 1.0;
    bins.last_mut().unwrap()[2] = 1.0;
    library.set_preview(first, &bins, 45.5);
    library.save().unwrap();

    let mut reopened = Library::open(Some(file.clone())).unwrap();
    assert_eq!(reopened.add(moved), first);
    assert_eq!(reopened.add(old), 2);
    assert_eq!(reopened.crates()[set].name, "Opening");
    assert_eq!(reopened.crates()[set].tracks, [first]);
    let row = &reopened.rows[first];
    assert_eq!(row.seconds, 45.5);
    assert_eq!(row.overview.len(), BINS);
    assert!((row.overview[0][0] - std::f32::consts::FRAC_1_SQRT_2).abs() < 0.002);
    assert_eq!(row.overview[BINS - 1][2], row.overview[0][0]);

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let prior = fs::read(&file).unwrap();
        reopened.add(root.join(std::ffi::OsStr::from_bytes(b"\xff.wav")));
        assert!(reopened.save().is_err());
        assert_eq!(fs::read(&file).unwrap(), prior);
        library.save().unwrap();
    }

    fs::write(&file, b"broken").unwrap();
    assert!(Library::open(Some(file.clone())).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"broken");
    fs::remove_dir_all(root).unwrap();
}
