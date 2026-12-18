// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! DesignCenter (ADCENTER): typed it opens; loading a drawing lists its content by category;
//! picking names and Add to Drawing copies them; Insert starts INSERT with a block. Its own test
//! binary: it installs the file readers.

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
fn designcenter_browses_and_adds_content() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
    let dir = std::env::temp_dir().join(format!("cadcraft-adcenter-ui-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut lib = Session::new();
    lib.execute("layer.new", &json!({ "name": "A-WALL", "color": 1 })).unwrap();
    lib.execute("layer.new", &json!({ "name": "A-GLAZ", "color": 5 })).unwrap();
    let door = lib.execute("line", &json!({ "points": [[0, 0], [3, 0]] })).unwrap()["handles"].clone();
    lib.execute("block", &json!({ "name": "DOOR", "base": [0, 0], "handles": door })).unwrap();
    let lib_path = dir.join("library.dxf");
    std::fs::write(&lib_path, cadcraft_io::write(lib.doc().unwrap(), &lib_path).unwrap()).unwrap();

    let app = CadApp::new(Session::new(), Services::default());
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
    h.state_mut().cmdline("adcenter");
    h.run_steps(3);
    assert!(h.state().designcenter_open);
    assert_eq!(h.state().ui.dialog, None, "a palette, not a dialog");
    h.get_by_label("Open a drawing to see its content.");
    let ctx = h.ctx.clone();
    cadcraft_ui_egui::designcenter::load(h.state_mut(), &ctx, &lib_path.to_string_lossy());
    h.run_steps(3);

    // Layers: pick two (the second with Shift) and add them.
    click(&mut h, "Layers  (4)");
    click(&mut h, "A-WALL");
    h.get_by_label("A-GLAZ").click_modifiers(egui::Modifiers::SHIFT);
    h.run_steps(3);
    click(&mut h, "Add to Drawing");
    let d = h.state().session.doc().unwrap();
    assert_eq!(d.layer("A-WALL").map(|l| l.color), Some(cadcraft_engine::doc::color::Color::Index(1)));
    assert!(d.layer("A-GLAZ").is_some());
    h.get(by().label_contains("Added: 2"));

    // Blocks: Insert copies DOOR in and starts INSERT waiting for the point.
    click(&mut h, "Blocks  (1)");
    click(&mut h, "DOOR");
    click(&mut h, "Insert");
    assert!(h.state().session.doc().unwrap().block("DOOR").is_some());
    assert!(h.state().session.current_prompt().is_some_and(|p| p.accept.point), "INSERT waits for the insertion point");
    h.state_mut().session.cancel();

    // Another dialog opens beside it; DesignCenter stays, with what it loaded.
    h.state_mut().cmdline("classicgroup");
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_deref(), Some("classicgroup"));
    assert!(h.state().designcenter_open);
    h.get_by_label("Object Grouping");
    h.get(by().label_contains("library.dxf"));
    // Typed again it stays open (it does not toggle shut).
    h.state_mut().cmdline("dc");
    h.run_steps(3);
    assert!(h.state().designcenter_open);
    let _ = std::fs::remove_dir_all(&dir);
}
