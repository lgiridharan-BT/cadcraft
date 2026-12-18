// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Layer Translator dialog (LAYTRANS): typed it opens; Load reads a standards drawing's
//! layers; picking layers on both sides and Map builds a mapping; Map Same maps layers whose
//! names match; Translate runs one LAYTRANS. Its own test binary: it installs the file readers.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_ui_egui::{CadApp, Services};
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use serde_json::json;

fn click(h: &mut Harness<'static, CadApp>, label: &str) {
    h.get_all(by().label(label)).last().unwrap().click();
    h.run_steps(3);
}

#[test]
fn the_layer_translator_maps_and_translates() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    let dir = std::env::temp_dir().join(format!("cadcraft-laytrans-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut std_s = Session::new();
    std_s.execute("layer.new", &json!({ "name": "A-WALL", "color": 1 })).unwrap();
    std_s.execute("layer.new", &json!({ "name": "NOTES", "color": 2 })).unwrap();
    let std_path = dir.join("standard.dxf");
    std::fs::write(&std_path, cadcraft_io::write(std_s.doc().unwrap(), &std_path).unwrap()).unwrap();

    let mut app = CadApp::new(Session::new(), Services::default());
    app.session.execute("layer.new", &json!({ "name": "WALLS" })).unwrap();
    app.session.execute("layer.new", &json!({ "name": "notes" })).unwrap();
    app.session.execute("line", &json!({ "points": [[0, 0], [5, 0]], "layer": "WALLS" })).ok();
    app.session.execute("change", &json!({ "handles": ["100"], "layer": "WALLS" })).ok();
    let mut h = Harness::builder()
        .with_context_setup(cadcraft_ui_egui::framework::install_headless)
        .with_size(vec2(1400.0, 1000.0))
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, app: &mut CadApp| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            app,
        );
    h.run_steps(3);
    h.state_mut().cmdline("laytrans");
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_deref(), Some("laytrans"));
    let ctx = h.ctx.clone();
    cadcraft_ui_egui::laytransdlg::load_standard(h.state_mut(), &ctx, &std_path.to_string_lossy());
    h.run_steps(3);
    h.get(by().label_contains("layers loaded."));

    // WALLS → A-WALL by Map; notes → NOTES by Map Same.
    click(&mut h, "WALLS");
    click(&mut h, "A-WALL");
    click(&mut h, "Map");
    click(&mut h, "Map Same");
    h.get_by_label("WALLS  →  A-WALL");
    h.get_by_label("notes  →  NOTES");
    click(&mut h, "Translate");
    let d = h.state().session.doc().unwrap();
    assert!(d.layer("WALLS").is_none() && d.layer("A-WALL").is_some(), "translated and purged");
    assert_eq!(d.layer("NOTES").map(|l| l.color), Some(cadcraft_engine::doc::color::Color::Index(2)), "notes took the standard's NOTES");
    h.get(by().label_contains("layer(s) purged."));
    let _ = std::fs::remove_dir_all(&dir);
}
