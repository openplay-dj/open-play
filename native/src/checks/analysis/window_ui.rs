use super::*;

#[test]
fn analysis_window_in_browser_import_settings() {
    let (set, mut app) = Set::build("window-ui");
    let ctx = Context::default();
    view::style(&ctx);
    let click = |app: &mut Studio, label| click_label(app, &ctx, label);
    let open = |app: &mut Studio| {
        click(app, "Library ▾");
        click(app, "Analyze…");
    };

    assert_eq!(app.library.import_analysis.fields().window_seconds, None);
    open(&mut app);
    click(&mut app, "First");
    click(&mut app, "180 s");
    frame(&mut app, &ctx, vec![Event::Text("6".into())]);
    click(&mut app, "Save import fields");
    assert_eq!(app.library.import_analysis.fields().window_seconds, Some(6));
    drop(app);

    let mut app = set.open();
    assert_eq!(app.library.import_analysis.fields().window_seconds, Some(6));
    open(&mut app);
    click(&mut app, "Full track");
    click(&mut app, "Cancel");
    assert_eq!(app.library.import_analysis.fields().window_seconds, Some(6));
    open(&mut app);
    click(&mut app, "Full track");
    click(&mut app, "Save import fields");
    assert_eq!(app.library.import_analysis.fields().window_seconds, None);
    assert!(!app.audible && !app.analyzing());
}
