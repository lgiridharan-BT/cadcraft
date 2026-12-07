// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! System variables the BridgeTower fork added with their behaviour: PEDITACCEPT, COPYMODE (and
//! COPY's mOde option), PLINEWID, ZOOMWHEEL, DELOBJ and LASSOMODE; the user settings among them
//! are kept in the profile.

use cadcraft_engine::doc::EntityKind;
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::{Input, Session};
use serde_json::json;

fn setvar(s: &mut Session, n: &str, v: serde_json::Value) {
    s.execute("setvar", &json!({ "name": n, "value": v })).unwrap();
}

#[test]
fn peditaccept_turns_a_line_into_a_polyline_without_asking() {
    for accept in [false, true] {
        let mut s = Session::new();
        s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
        setvar(&mut s, "PEDITACCEPT", json!(i32::from(accept)));
        s.start("pedit").unwrap();
        s.input(Input::Point(Vec2::new(5.0, 0.0))).unwrap();
        let msg = s.current_prompt().map(|p| p.message).unwrap_or_default();
        if accept {
            assert!(msg.starts_with("Enter an option"), "{msg}");
            assert!(s.doc().unwrap().model.iter().all(|e| matches!(e.kind, EntityKind::LwPolyline(_))));
        } else {
            assert!(msg.contains("turn it into one"), "{msg}");
        }
        s.cancel();
    }
}

#[test]
fn copymode_single_ends_after_one_copy_and_mode_switches_it() {
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    assert_eq!(cadcraft_engine::sysvars::get(&s, "COPYMODE"), Some(json!(0)));
    let all: Vec<_> = s.doc().unwrap().model.iter().map(|e| e.handle).collect();
    s.set_selection(all);
    s.start("copy").unwrap();
    // mOde → Single at the base point prompt.
    s.input(Input::Keyword("mOde".into())).unwrap();
    s.input(Input::Keyword("Single".into())).unwrap();
    assert_eq!(cadcraft_engine::sysvars::get(&s, "COPYMODE"), Some(json!(1)));
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    s.input(Input::Point(Vec2::new(0.0, 5.0))).unwrap();
    assert!(s.running.is_none(), "one copy, then the command ended");
    assert_eq!(s.doc().unwrap().model.len(), 2);
    // Multiple (the default) keeps asking.
    setvar(&mut s, "COPYMODE", json!(0));
    let first = s.doc().unwrap().model.iter().next().unwrap().handle;
    s.set_selection(vec![first]);
    s.start("copy").unwrap();
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    s.input(Input::Point(Vec2::new(0.0, 10.0))).unwrap();
    assert!(s.running.is_some());
    s.input(Input::Enter).unwrap();
    // The profile keeps the user settings.
    setvar(&mut s, "COPYMODE", json!(1));
    setvar(&mut s, "PEDITACCEPT", json!(1));
    setvar(&mut s, "ZOOMWHEEL", json!(1));
    let p = cadcraft_engine::cmd::options::profile(&s);
    assert_eq!((p["COPYMODE"].clone(), p["PEDITACCEPT"].clone(), p["ZOOMWHEEL"].clone()), (json!(1), json!(1), json!(1)));
}

#[test]
fn plinewid_starts_new_polylines_and_width_answers_set_it() {
    let mut s = Session::new();
    setvar(&mut s, "PLINEWID", json!(0.5));
    s.start("pline").unwrap();
    s.input(Input::Point(Vec2::new(0.0, 0.0))).unwrap();
    s.input(Input::Point(Vec2::new(10.0, 0.0))).unwrap();
    s.input(Input::Enter).unwrap();
    let w = |s: &Session| match &s.doc().unwrap().model.iter().last().unwrap().kind {
        EntityKind::LwPolyline(p) => p.const_width,
        _ => f64::NAN,
    };
    assert!((w(&s) - 0.5).abs() < 1e-9);
    s.start("pline").unwrap();
    s.input(Input::Point(Vec2::new(0.0, 5.0))).unwrap();
    s.input(Input::Keyword("Width".into())).unwrap();
    s.input(Input::Text("0.25".into())).unwrap();
    s.input(Input::Enter).unwrap();
    s.input(Input::Point(Vec2::new(10.0, 5.0))).unwrap();
    s.input(Input::Enter).unwrap();
    assert_eq!(cadcraft_engine::sysvars::get(&s, "PLINEWID"), Some(json!(0.25)));
    assert!(s.execute("setvar", &json!({ "name": "PLINEWID", "value": -1 })).is_err());
}

#[test]
fn zoomwheel_reverses_the_wheel_and_delobj_0_keeps_region_sources() {
    let mut s = Session::new();
    let forward = s.wheel_zoom_factor(120.0);
    setvar(&mut s, "ZOOMWHEEL", json!(1));
    let reversed = s.wheel_zoom_factor(120.0);
    assert!((forward - 1.0) * (reversed - 1.0) < 0.0, "{forward} vs {reversed}");

    s.execute("circle", &json!({ "center": [0, 0], "radius": 5 })).unwrap();
    setvar(&mut s, "DELOBJ", json!(0));
    s.execute("region", &json!({ "handles": ["100"] })).unwrap();
    let kinds: Vec<bool> = s.doc().unwrap().model.iter().map(|e| matches!(e.kind, EntityKind::Region(_))).collect();
    assert_eq!(kinds.len(), 2, "the circle stays beside its region");
    assert!(kinds.contains(&true) && kinds.contains(&false));
    s.execute("circle", &json!({ "center": [20, 0], "radius": 5 })).unwrap();
    setvar(&mut s, "DELOBJ", json!(3));
    let h = s.doc().unwrap().model.iter().last().unwrap().handle;
    s.execute("region", &json!({ "handles": [h.hex()] })).unwrap();
    assert_eq!(s.doc().unwrap().model.len(), 3, "the circle became the region");
    assert!(s.execute("setvar", &json!({ "name": "DELOBJ", "value": 4 })).is_err());
    assert!(s.execute("setvar", &json!({ "name": "LASSOMODE", "value": 2 })).is_err());
}
