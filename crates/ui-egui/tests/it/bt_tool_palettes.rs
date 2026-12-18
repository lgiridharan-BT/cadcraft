// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Tool Palettes (TOOLPALETTES): typed it shows the window with the ready-made palettes; a
//! command tool runs its command, a hatch tool starts HATCH with its pattern, a block tool starts
//! INSERT; tools and palettes are added and removed from the JSON form, and the palettes come
//! back from the preferences.

use cadcraft_engine::Session;
use cadcraft_ui_egui::toolpalettes::Tool;
use cadcraft_ui_egui::{CadApp, Services};
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{Queryable, by};
use serde_json::json;

fn harness() -> Harness<'static, CadApp> {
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
    h
}

fn click(h: &mut Harness<'static, CadApp>, label: &str) {
    h.get_all(by().label(label)).last().unwrap().click();
    h.run_steps(3);
}

#[test]
fn tool_palettes_run_their_tools() {
    let mut h = harness();
    h.state_mut().cmdline("toolpalettes");
    h.run_steps(3);
    assert!(h.state().tool_palettes.open);
    h.get_by_label("Tool Palettes");
    // A command tool on the Draw palette.
    click(&mut h, "▶  Circle");
    assert_eq!(h.state().session.running.as_ref().map(|r| r.id.as_str()), Some("circle"));
    h.state_mut().session.cancel();
    // A hatch tool sets HPNAME and asks for internal points.
    click(&mut h, "Hatches");
    click(&mut h, "▨  AR-SAND");
    assert_eq!(h.state().session.running.as_ref().map(|r| r.id.as_str()), Some("-hatch"));
    assert_eq!(h.state().session.doc().unwrap().header.str("HPNAME", ""), "AR-SAND");
    h.state_mut().session.cancel();

    // A block tool of this drawing starts INSERT with the block.
    let l = h.state_mut().session.execute("line", &json!({ "points": [[0, 0], [2, 0]] })).unwrap()["handles"].clone();
    h.state_mut().session.execute("block", &json!({ "name": "MARK", "base": [0, 0], "handles": l })).unwrap();
    let r = h.state_mut().run("toolpalettes", json!({ "op": "add", "palette": "Site", "tool": { "type": "block", "name": "MARK" } })).unwrap();
    assert_eq!(r["palettes"].as_array().unwrap().last().unwrap()["name"], "Site", "a missing palette is made");
    h.run_steps(3);
    click(&mut h, "▣  MARK");
    assert_eq!(h.state().session.running.as_ref().map(|r| r.id.as_str()), Some("insert"));
    assert!(h.state().session.current_prompt().is_some_and(|p| p.accept.point));
    h.state_mut().session.cancel();

    // The JSON form: use, remove, bad requests.
    h.state_mut().run("toolpalettes", json!({ "op": "use", "palette": "draw", "index": 0 })).unwrap();
    assert_eq!(h.state().session.running.as_ref().map(|r| r.id.as_str()), Some("line"));
    h.state_mut().session.cancel();
    h.state_mut().run("toolpalettes", json!({ "op": "remove", "palette": "Site", "index": 0 })).unwrap();
    assert!(h.state().tool_palettes.palettes.iter().find(|p| p.name == "Site").unwrap().tools.is_empty());
    for bad in [
        json!({ "op": "remove", "palette": "Site", "index": 0 }),
        json!({ "op": "add", "palette": "Site", "tool": { "type": "command", "label": "x", "command": "" } }),
        json!({ "op": "add", "palette": "Site", "tool": { "type": "laser" } }),
        json!({ "op": "newPalette", "palette": "draw" }),
        json!({ "op": "zap" }),
    ] {
        assert!(h.state_mut().run("toolpalettes", bad.clone()).is_err(), "{bad}");
    }

    // The palettes are kept with the preferences.
    h.state_mut().run("toolpalettes", json!({ "op": "add", "palette": "Site", "tool": { "type": "hatch", "pattern": "grass" } })).unwrap();
    let prefs = h.state().prefs_json();
    let mut other = CadApp::new(Session::new(), Services::default());
    other.load_prefs(&prefs);
    let site = other.tool_palettes.palettes.iter().find(|p| p.name == "Site").unwrap();
    assert_eq!(site.tools, vec![Tool::Hatch { pattern: "GRASS".into() }]);
    // Untouched palettes are not written.
    assert!(!CadApp::new(Session::new(), Services::default()).prefs_json().contains("toolPalettes"));

    // Typed again, the window hides.
    h.state_mut().cmdline("toolpalettes");
    h.run_steps(3);
    assert!(!h.state().tool_palettes.open);
}
