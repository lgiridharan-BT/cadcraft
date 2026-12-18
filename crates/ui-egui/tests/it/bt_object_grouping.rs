// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Object Grouping dialog (CLASSICGROUP): typed it opens; New from Selection groups the
//! selected objects under the typed name; picking a group fills its name and description;
//! Highlight selects its objects; Description, Rename, Selectable, Add, Remove and Explode change
//! it through GROUP, -GROUP and GROUPEDIT.

use cadcraft_engine::Session;
use cadcraft_engine::doc::Handle;
use cadcraft_ui_egui::{CadApp, Services};
use egui::{Key, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use serde_json::json;

fn harness() -> (Harness<'static, CadApp>, Vec<Handle>) {
    let mut app = CadApp::new(Session::new(), Services::default());
    let mut hs = Vec::new();
    for y in 0..3 {
        let r = app.session.execute("line", &json!({ "points": [[0, y * 5], [10, y * 5]] })).unwrap();
        hs.push(Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap());
    }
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
    (h, hs)
}

/// Click the dialog's button `label` (the toolbar may have one of the same name, drawn first).
fn click(h: &mut Harness<'static, CadApp>, label: &str) {
    h.get_all(by().label(label).role(egui::accesskit::Role::Button)).last().unwrap().click();
    h.run_steps(3);
}

fn type_into(h: &mut Harness<'static, CadApp>, label: &str, text: &str) {
    h.get(by().role(egui::accesskit::Role::TextInput).label(label)).focus();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::A);
    h.run_steps(1);
    h.get(by().role(egui::accesskit::Role::TextInput).label(label)).type_text(text);
    h.run_steps(2);
}

fn group(h: &Harness<'static, CadApp>, name: &str) -> Option<cadcraft_doc::Group> {
    h.state().session.doc().unwrap().groups.iter().find(|g| g.name.eq_ignore_ascii_case(name)).cloned()
}

#[test]
fn object_grouping_creates_and_changes_groups() {
    let (mut h, hs) = harness();
    h.state_mut().cmdline("classicgroup");
    h.run_steps(3);
    assert_eq!(h.state().ui.dialog.as_deref(), Some("classicgroup"));
    h.get_by_label("This drawing has no groups.");

    // New from Selection: the first two lines as "Doors".
    h.state_mut().session.set_selection(hs[..2].to_vec());
    h.run_steps(2);
    type_into(&mut h, "Group Name:", "Doors");
    type_into(&mut h, "Description:", "Front doors");
    click(&mut h, "New from Selection");
    let g = group(&h, "Doors").expect("created");
    assert_eq!((g.members.clone(), g.description.as_str(), g.selectable), (hs[..2].to_vec(), "Front doors", true));

    // Add the third line, then remove the first.
    h.state_mut().session.set_selection(vec![hs[2]]);
    h.run_steps(2);
    click(&mut h, "Add Selected");
    assert_eq!(group(&h, "Doors").unwrap().members.len(), 3);
    h.state_mut().session.set_selection(vec![hs[0]]);
    h.run_steps(2);
    click(&mut h, "Remove Selected");
    assert_eq!(group(&h, "Doors").unwrap().members, hs[1..].to_vec());

    // Find Name: the groups of the selected object.
    h.state_mut().session.set_selection(vec![hs[1]]);
    h.run_steps(2);
    click(&mut h, "Find Name");
    h.get_by_label("Groups: Doors");

    // Description, Selectable, Rename.
    type_into(&mut h, "Description:", "Back doors");
    click(&mut h, "Description");
    assert_eq!(group(&h, "Doors").unwrap().description, "Back doors");
    click(&mut h, "Selectable");
    assert!(!group(&h, "Doors").unwrap().selectable);
    type_into(&mut h, "Group Name:", "Exits");
    click(&mut h, "Rename");
    assert!(group(&h, "Doors").is_none() && group(&h, "Exits").is_some());

    // Highlight selects the group's objects; Explode deletes the group, its objects stay.
    h.state_mut().session.set_selection(Vec::new());
    click(&mut h, "Highlight");
    assert_eq!(h.state().session.selection(), hs[1..].to_vec());
    click(&mut h, "Explode");
    assert!(h.state().session.doc().unwrap().groups.is_empty());
    assert_eq!(h.state().session.doc().unwrap().model.len(), 3);

    // A bad name is reported in the dialog, and nothing changes.
    h.state_mut().session.set_selection(vec![hs[0]]);
    type_into(&mut h, "Group Name:", "bad*name");
    click(&mut h, "New from Selection");
    assert!(h.state().session.doc().unwrap().groups.is_empty());
    h.get(by().label_contains("not a valid group name"));
}
