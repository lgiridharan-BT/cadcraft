//! The Plot Style Table Editor driven through the real UI (egui_kittest, by accessible labels),
//! the way a user does "leave green alone, print everything else black". With
//! `CRAFT_UI_SUITE_SHOTS=<dir>` it also saves screenshots (wgpu).

use cadcraft_engine::Session;
use egui::{Key, Modifiers, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::json;

use crate::{CadApp, Services};

fn harness(app: CadApp, shots: bool) -> Harness<'static, CadApp> {
    // The older Plot and Plot Style Manager dialogs have unnamed combo boxes; this test is about the editor.
    let mut b =
        Harness::builder().with_context_setup(crate::framework::install_headless).with_size(vec2(1600.0, 1000.0)).with_accessibility_check(false);
    if shots {
        b = b.wgpu();
    }
    b.build_ui_state(
        |ui, app: &mut CadApp| {
            app.logic(&ui.ctx().clone());
            app.ui(ui);
        },
        app,
    )
}

fn shot(h: &mut Harness<'static, CadApp>, name: &str) {
    if let Some(dir) = std::env::var_os("CRAFT_UI_SUITE_SHOTS").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        h.render().unwrap().save(dir.join(name)).unwrap();
    }
}

#[test]
fn green_alone_everything_else_black_through_the_editor() {
    let shots = std::env::var_os("CRAFT_UI_SUITE_SHOTS").is_some();
    let mut s = Session::default();
    s.execute("stylesmanager", &json!({ "action": "new", "name": "office.ctb" })).unwrap();
    let mut app = CadApp::new(s, Services::default());
    // Plot Style Manager ▸ Table Editor...
    app.ui.dialog = Some("stylesmanager".into());
    let mut h = harness(app, shots);
    h.run_steps(4);
    h.get_by_label("Table Editor...").click();
    h.run_steps(4);
    assert!(super::is_open(&h.ctx), "the editor opened");
    shot(&mut h, "pste-0-from-the-manager.png");
    // The editor floats on its own: close the manager so only the editor's rows are found.
    h.state_mut().ui.dialog = None;
    h.run_steps(3);
    assert!(super::is_open(&h.ctx), "still open");
    shot(&mut h, "pste-1-form-view.png");
    // Click Color_1, select every style (Ctrl+A), then Ctrl+click Color_3 (green) to leave it out.
    h.query_all_by_label("Color_1").last().unwrap().click();
    h.run_steps(2);
    assert_eq!(super::state(&h.ctx).unwrap().selected, vec![0]);
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.run_steps(2);
    // The window holds still (a growing window once moved the rows under the pointer).
    let at = h.query_all_by_label("Color_3").last().unwrap().rect();
    h.run_steps(5);
    assert_eq!(h.query_all_by_label("Color_3").last().unwrap().rect(), at);
    h.query_all_by_label("Color_3").last().unwrap().click_modifiers(Modifiers::COMMAND);
    h.run_steps(2);
    let e = super::state(&h.ctx).unwrap();
    assert_eq!(e.selected.len(), 254, "all but green");
    assert!(!e.selected.contains(&2), "missing: {:?}", (0..255).filter(|i| !e.selected.contains(i)).collect::<Vec<_>>());
    // Color ▸ Black for the selection.
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Color").click();
    h.run_steps(3);
    shot(&mut h, "pste-2-color-list.png");
    h.query_all_by_label("Black").last().unwrap().click();
    h.run_steps(3);
    shot(&mut h, "pste-3-black-except-green.png");
    // The other tabs draw.
    h.query_all_by_label("Table View").last().unwrap().click();
    h.run_steps(3);
    shot(&mut h, "pste-4-table-view.png");
    h.query_all_by_label("General").last().unwrap().click();
    h.run_steps(3);
    shot(&mut h, "pste-5-general.png");
    h.query_all_by_label("Save & Close").last().unwrap().click();
    h.run_steps(4);
    assert!(!super::is_open(&h.ctx), "closed");
    let app = h.state();
    let t = app.session.doc().unwrap().plot_style_tables.iter().find(|t| t.name == "office.ctb").unwrap().clone();
    assert_eq!(t.styles[2].color, None, "green keeps its colour");
    assert!(t.styles.iter().enumerate().all(|(i, st)| i == 2 || st.color.is_some_and(|c| c.hex() == "#000000")));
}

#[test]
fn edit_from_the_plot_dialog_through_the_manager_and_cancel() {
    let mut s = Session::default();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    s.execute("pagesetup", &json!({ "layout": "Layout1", "plotStyleTable": "monochrome.ctb" })).unwrap();
    s.execute("layout.set", &json!({ "name": "Layout1" })).unwrap();
    let mut app = CadApp::new(s, Services::default());
    app.ui.dialog = Some("plot".into());
    let mut h = harness(app, false);
    h.run_steps(4);
    // The Plot dialog's Edit... next to the plot style table opens the Plot Style Manager on it,
    // and its Table Editor... opens the editor.
    h.query_all_by_label("Edit...").last().unwrap().click();
    h.run_steps(4);
    h.get_by_label("Table Editor...").click();
    h.run_steps(4);
    let e = super::state(&h.ctx).expect("the editor opened");
    assert!(e.table.name.ends_with(".ctb"));
    h.query_all_by_label("Color_5").last().unwrap().click();
    h.run_steps(2);
    h.query_all_by_label("Cancel").last().unwrap().click();
    h.run_steps(3);
    assert!(!super::is_open(&h.ctx));
}

/// The Hatch dialog's Transparency row and the Plot dialog's Edit... button, drawn.
#[test]
fn hatch_and_plot_dialogs_show_the_new_rows() {
    let shots = std::env::var_os("CRAFT_UI_SUITE_SHOTS").is_some();
    let mut s = Session::default();
    s.execute("rectang", &json!({ "p1": [0, 0], "p2": [10, 10] })).unwrap();
    s.execute("setvar", &json!({ "name": "HPTRANSPARENCY", "value": 40 })).unwrap();
    let mut app = CadApp::new(s, Services::default());
    app.ui.dialog = Some("hatch".into());
    let mut h = harness(app, shots);
    h.run_steps(6);
    assert!(h.query_all_by_label("Transparency value").next().is_some() || h.query_all_by_label("Transparency").next().is_some());
    shot(&mut h, "hatch-transparency.png");
    h.state_mut().ui.dialog = Some("plot".into());
    h.run_steps(6);
    assert!(h.query_all_by_label("Edit...").next().is_some());
    shot(&mut h, "plot-dialog.png");
}
