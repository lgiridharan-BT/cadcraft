// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Plot dialog starts on a device, as AutoCAD's does: the one the last plot used (else the
//! Windows default printer), not "None" (a PDF file, which asks where to save). Its own test
//! binary: the last device is kept for the session.

use cadcraft_engine::Session;
use cadcraft_ui_egui::{CadApp, Services};
use egui::{Shape, vec2};
use egui_kittest::Harness;
use serde_json::json;

/// The texts painted in the last frame.
fn painted(h: &Harness<'static, CadApp>) -> Vec<String> {
    fn walk(s: &Shape, out: &mut Vec<String>) {
        match s {
            Shape::Text(t) => out.push(t.galley.text().to_string()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in &h.output().shapes {
        walk(&c.shape, &mut out);
    }
    out
}

fn plot_dialog(app: CadApp) -> Harness<'static, CadApp> {
    let mut h = Harness::builder()
        .with_context_setup(cadcraft_ui_egui::framework::install_headless)
        .with_size(vec2(1600.0, 1000.0))
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, app: &mut CadApp| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            app,
        );
    h.run_steps(6);
    h
}

#[test]
fn the_plot_dialog_starts_on_the_last_device() {
    let mut s = Session::default();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    // No device used yet and no system printers here: "None", as before.
    let mut app = CadApp::new(s, Services::default());
    app.ui.dialog = Some("plot".into());
    let h = plot_dialog(app);
    assert!(!painted(&h).iter().any(|t| t == "CADCraft PNG"));
    drop(h);
    // After a plot to a device, the next Plot dialog starts on it.
    cadcraft_engine::cmd::plotters::remember_device("CADCraft PNG");
    let mut s = Session::default();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let mut app = CadApp::new(s, Services::default());
    app.ui.dialog = Some("plot".into());
    let h = plot_dialog(app);
    let texts = painted(&h);
    assert!(texts.iter().any(|t| t == "CADCraft PNG"), "the Printer/plotter row shows the last device: {texts:?}");
}
