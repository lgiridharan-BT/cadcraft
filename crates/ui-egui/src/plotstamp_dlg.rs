// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Plot Stamp dialog (PLOTSTAMP typed, the Plot dialog's Plot Stamp Settings... and Options ▸
//! Plot and Publish): which fields a plot stamp prints. It floats over the dialog that opened it
//! and changes the settings through the PLOTSTAMP JSON form, so they apply at once.

use egui::RichText;
use serde_json::{Map, Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// Open the dialog for a typed or menu PLOTSTAMP; `None` if `id` isn't PLOTSTAMP or the call
/// carries parameters (those run the JSON form).
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "plotstamp" || !params.is_null() {
        return None;
    }
    app.ui.plot_stamp_open = true;
    Some(Ok(Value::Null))
}

fn request_id() -> egui::Id {
    egui::Id::unique("cc_plotstamp_request")
}

/// Open the dialog from a dialog that has no `CadApp` at hand (the Plot dialog's button).
pub fn request(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(request_id(), true));
}

/// Draw the dialog if it is open (every frame, after the dialogs).
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    if ctx.data_mut(|d| d.remove_temp::<bool>(request_id())).unwrap_or(false) {
        app.ui.plot_stamp_open = true;
    }
    if !app.ui.plot_stamp_open {
        return;
    }
    let f = cadcraft_engine::cmd::plotstamp::fields();
    let mut open = true;
    let mut close = false;
    let mut changes = Map::new();
    let center = ctx.content_rect().center();
    egui::Window::new(crate::tl!("Plot Stamp"))
        .id(egui::Id::unique("cc_plotstamp"))
        .open(&mut open)
        .resizable(false)
        .collapsible(false)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(center)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(crate::tl!("Plot stamp fields")).strong());
            egui::Grid::new("cc_plotstamp_fields").num_columns(2).spacing(egui::vec2(24.0, 6.0)).show(ui, |ui| {
                let rows: [[(&str, &str, bool); 2]; 4] = [
                    [("drawing", crate::tl!("Drawing name"), f.drawing), ("device", crate::tl!("Device name"), f.device)],
                    [("layout", crate::tl!("Layout name"), f.layout), ("paper", crate::tl!("Paper size"), f.paper)],
                    [("date", crate::tl!("Date and Time"), f.date), ("scale", crate::tl!("Plot scale"), f.scale)],
                    [("login", crate::tl!("Login name"), f.login), ("", "", false)],
                ];
                for row in rows {
                    for (key, label, on) in row {
                        if key.is_empty() {
                            ui.label("");
                            continue;
                        }
                        let mut v = on;
                        if ui.checkbox(&mut v, label).changed() {
                            changes.insert(key.into(), json!(v));
                        }
                    }
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new(crate::tl!("User defined fields")).strong());
            egui::Grid::new("cc_plotstamp_user").num_columns(2).spacing(egui::vec2(12.0, 6.0)).show(ui, |ui| {
                for (key, label, current) in [("user1", crate::tl!("Field 1"), &f.user1), ("user2", crate::tl!("Field 2"), &f.user2)] {
                    let caption = ui.label(label);
                    if let Some(text) = committed_text(ui, key, current, 300.0, caption.id) {
                        changes.insert(key.into(), json!(text));
                    }
                    ui.end_row();
                }
            });
            ui.add_space(4.0);
            let preview = stamp_preview(&f);
            ui.label(RichText::new(crate::tl!("Preview")).small().color(Tokens::get().text_dim));
            ui.label(RichText::new(if preview.is_empty() { crate::tl!("(nothing is printed)").to_string() } else { preview }).small().monospace());
            ui.label(
                RichText::new(crate::tl!("The stamp prints along the lower-left edge of the printable area when Plot stamp on is checked."))
                    .small()
                    .color(Tokens::get().text_faint),
            );
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("Defaults")).clicked() {
                    changes.insert("reset".into(), json!(true));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl!("OK")).clicked() {
                        close = true;
                    }
                });
            });
        });
    if !changes.is_empty() {
        // Errors (an over-long field) are echoed on the command line by `run`.
        let _ = app.run("plotstamp", Value::Object(changes));
    }
    if !open || close {
        app.ui.plot_stamp_open = false;
    }
}

/// What a stamp with `f`'s fields looks like (sample values).
fn stamp_preview(f: &cadcraft_engine::cmd::plotstamp::StampFields) -> String {
    let login = cadcraft_engine::cmd::plotstamp::login_name();
    let parts = [
        (f.drawing, "Drawing1.dwg"),
        (f.layout, "Layout1"),
        (f.date, "2026-12-04 15:30 UTC"),
        (f.login && !login.is_empty(), login.as_str()),
        (f.device, "Printer"),
        (f.paper, "Letter"),
        (f.scale, "Scale 1"),
        (!f.user1.is_empty(), f.user1.as_str()),
        (!f.user2.is_empty(), f.user2.as_str()),
    ];
    parts.iter().filter(|(on, _)| *on).map(|(_, t)| *t).collect::<Vec<_>>().join("  |  ")
}

/// A one-line text field applied when it loses focus: the new text, if it changed.
pub(crate) fn committed_text(ui: &mut egui::Ui, salt: &str, current: &str, width: f32, label: egui::Id) -> Option<String> {
    let id = egui::Id::unique(("cc_committed_text", salt));
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.to_string());
    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(width)).labelled_by(label);
    if r.changed() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if text.trim() != current {
            return Some(text.trim().to_string());
        }
    }
    None
}
