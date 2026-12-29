use super::*;

#[test]
fn midi_pads_manual_toggle_and_slot_change_preserve_position_until_reloop() {
    let (mut app, mut send) = setup("manual-playing");
    let mut pad = |app: &mut Studio, note| {
        send(app, [0x96, note, 127]);
        send(app, [0x86, note, 0]);
    };
    let row = app.library.edit_row(0);
    row.loops[0] = Some([0.25, 1.5]);
    row.loops[1] = Some([0.5, 2.]);
    pad(&mut app, 0x65); // Select slot 2 without activating it.
    assert!(app.audio.edit(|e| e.decks[0].loop_range().is_none()));
    app.audio.edit(|e| {
        e.decks[0].seek(0.1);
        e.decks[0].toggle();
        e.decks[1].toggle();
        e.render(&mut [[0.; 2]; 257], 8000);
    });

    let running = |app: &Studio| {
        app.audio.edit(|e| {
            let state = (e.decks[0].loop_range(), e.decks[0].position);
            e.render(&mut [[0.; 2]; 257], 8000);
            state
        })
    };
    pad(&mut app, 0x62);
    assert_eq!(running(&app), (Some((4000., 16000.)), 8257.));
    pad(&mut app, 0x64);
    assert_eq!(running(&app), (Some((2000., 12000.)), 8514.));
    pad(&mut app, 0x62);
    assert_eq!(running(&app), (None, 8771.));
    pad(&mut app, 0x62);
    assert_eq!(app.audio.edit(|e| e.decks[0].position), 9028.);
    pad(&mut app, 0x63);
    let state = app.audio.edit(|e| {
        (
            e.decks[0].position,
            e.decks[1].position,
            e.decks[0].playing && e.decks[1].playing,
        )
    });
    assert_eq!(state, (2000., 1028., true));
}

#[test]
fn midi_pads_manual_share_ui_slot_and_reset_on_replacement() {
    let (mut app, mut send) = setup("shared-slot");
    let ctx = Context::default();
    app.pads = Some(0);
    app.library.edit_row(0).loops[1] = Some([2., 4.]);
    recovery::click_label(&mut app, &ctx, "L2");
    recovery::click_label(&mut app, &ctx, "Exit loop");
    app.audio.edit(|e| e.decks[0].seek(0.3));
    recovery::click_label(&mut app, &ctx, "Reloop");
    assert_eq!(
        app.audio
            .edit(|e| (e.decks[0].position, e.decks[0].playing)),
        (16000., false)
    );
    app.swap_pads(0, true, 1, 3).unwrap();
    app.library.edit_row(0).loops[4] = Some([2., 11.]);
    for note in [0x65, 0x61] {
        send(&mut app, [0x96, note, 127]);
        send(&mut app, [0x86, note, 0]);
    }
    send(&mut app, [0xb1, 9, 1]);
    send(&mut app, [0x96, 0x66, 127]);
    send(&mut app, [0x86, 0x66, 0]);
    let saved = app.library.rows[0].loops;
    assert_eq!(saved[1], None);
    assert_eq!(saved[3], Some([2., 4.001]));
    assert_eq!(saved[4], Some([2., 11.]));
    assert!(app.can_reloop(0));
    app.double(0);
    assert!(!app.can_reloop(0));
}
