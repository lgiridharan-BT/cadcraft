// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Lasso selection (LASSOMODE): a press-drag from empty space that traces a shape selects with
//! the shape. Rightwards: objects wholly inside (window lasso); leftwards: objects inside or
//! touching (crossing lasso). LASSOMODE 0, or a drag that traces no shape, keeps the rectangle.

use cadcraft_engine::Session;
use cadcraft_engine::doc::Handle;
use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::{CadApp, Services};
use egui::{Event, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use serde_json::json;

/// L1 along the bottom inside the triangle, L2 inside the triangle's bounding box but outside the
/// triangle, L3 crossing the triangle's long side.
fn harness() -> (Harness<'static, CadApp>, [Handle; 3]) {
    let mut app = CadApp::new(Session::new(), Services::default());
    app.canvas.zoom_pending = false;
    let mut line = |a: [f64; 2], b: [f64; 2]| {
        let r = app.session.execute("line", &json!({ "points": [a, b] })).unwrap();
        Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap()
    };
    let hs = [line([0.0, 0.0], [10.0, 0.0]), line([8.0, 8.0], [9.0, 9.0]), line([4.0, 4.0], [7.0, 7.0])];
    app.session.execute("view.set", &json!({ "center": [6, 4], "height": 30 })).unwrap();
    let mut h = Harness::builder()
        .with_context_setup(cadcraft_ui_egui::framework::install_headless)
        .with_size(vec2(1600.0, 1000.0))
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, app: &mut CadApp| {
                app.logic(ui.ctx());
                app.ui(ui);
            },
            app,
        );
    h.run_steps(3);
    (h, hs)
}

fn button(h: &mut Harness<'_, CadApp>, p: Pos2, pressed: bool) {
    h.event(Event::PointerMoved(p));
    h.event(Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
    h.run_steps(1);
}

/// Press at the first world point, move through the others (in small steps), release at the last.
fn trace(h: &mut Harness<'_, CadApp>, pts: &[[f64; 2]]) {
    let xf = h.state().canvas.xf.unwrap();
    let s: Vec<Pos2> = pts.iter().map(|p| xf.to_screen(Vec2::new(p[0], p[1]))).collect();
    button(h, s[0], true);
    for w in s.windows(2) {
        for i in 1..=8 {
            h.event(Event::PointerMoved(w[0] + (w[1] - w[0]) * (i as f32 / 8.0)));
            h.run_steps(1);
        }
    }
    button(h, *s.last().unwrap(), false);
    h.run_steps(2);
}

/// The triangle (-2,-3), (14,-3), (-2,12): its long side runs from (14,-3) to (-2,12).
const RIGHTWARDS: [[f64; 2]; 4] = [[-2.0, -3.0], [14.0, -3.0], [-2.0, 12.0], [-2.0, -2.6]];
const LEFTWARDS: [[f64; 2]; 4] = [[14.0, -3.0], [-2.0, -3.0], [-2.0, 12.0], [13.6, -3.0]];

#[test]
fn a_rightwards_lasso_selects_what_is_inside_the_shape() {
    let (mut h, [l1, l2, l3]) = harness();
    trace(&mut h, &RIGHTWARDS);
    let sel = h.state().session.selection();
    assert!(sel.contains(&l1), "inside the triangle");
    assert!(!sel.contains(&l2), "in the triangle's box but outside the triangle: a rectangle would have taken it");
    assert!(!sel.contains(&l3), "crossing the edge: a window lasso leaves it");
    assert!(h.state().session.pending_window.is_none());
}

#[test]
fn a_leftwards_lasso_selects_what_it_touches() {
    let (mut h, [l1, l2, l3]) = harness();
    trace(&mut h, &LEFTWARDS);
    let sel = h.state().session.selection();
    assert!(sel.contains(&l1) && sel.contains(&l3), "inside and crossing: {sel:?}");
    assert!(!sel.contains(&l2));
}

#[test]
fn lassomode_0_keeps_the_rectangle() {
    let (mut h, _) = harness();
    h.state_mut().run("options", json!({ "LASSOMODE": 0 })).unwrap();
    assert_eq!(h.state().session.settings.lassomode, 0);
    trace(&mut h, &RIGHTWARDS);
    assert!(h.state().session.selection().is_empty(), "a tiny rectangle from the press to the release");
    // The Options checkbox shows the setting, and the profile keeps it.
    let saved = h.state().profile_json();
    let mut restored = CadApp::new(Session::new(), Services::default());
    restored.load_profile(&saved);
    assert_eq!(restored.session.settings.lassomode, 0);
}

#[test]
fn a_lasso_answers_select_objects() {
    let (mut h, [l1, l2, _]) = harness();
    h.state_mut().session.start("erase").unwrap();
    h.run_steps(2);
    trace(&mut h, &RIGHTWARDS);
    h.state_mut().session.input(cadcraft_engine::Input::Enter).unwrap();
    let d = h.state().session.doc().unwrap();
    assert!(d.entity(l1).is_none(), "the lasso picked it for ERASE");
    assert!(d.entity(l2).is_some());
}
