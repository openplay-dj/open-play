use super::*;
use crate::studio::Quit;

pub(super) fn handle(ctx: &Context, app: &mut Studio) {
    let requested = ctx.input(|i| i.viewport().close_requested());
    if app.quit == Quit::Open {
        if !requested {
            return;
        }
        app.request_quit();
    }
    app.poll_quit();
    if app.quit == Quit::Ready {
        if !requested {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        return;
    }
    if requested {
        ctx.send_viewport_cmd(ViewportCommand::CancelClose);
    }
    let modal = Modal::new(Id::new("quit-library")).show(ctx, |ui| {
        ui.set_width(390.);
        let failed = app.save_error.is_some();
        if let Some(error) = &app.save_error {
            ui.heading("Library changes unsaved");
            ui.label(error);
            ui.label("Quitting without saving will lose changes since the last successful save.");
        } else {
            ui.label("Saving library before quitting…");
            ctx.request_repaint_after(Duration::from_millis(35));
        }
        ui.horizontal(|ui| {
            if ui.button("Keep open").clicked() {
                app.quit = Quit::Open;
            }
            if failed {
                if ui.button("Retry and quit").clicked() {
                    app.request_quit();
                    app.save();
                    ctx.request_repaint();
                }
                if ui.button("Quit without saving").clicked() {
                    app.quit = Quit::Ready;
                    ctx.request_repaint();
                }
            }
        });
    });
    if modal.should_close() {
        app.quit = Quit::Open;
    }
}
