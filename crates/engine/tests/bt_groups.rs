// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Groups in the BridgeTower fork: GROUPEDIT's description and selectable (the Object Grouping
//! dialog), CLASSICGROUP's JSON form, and copies of whole groups becoming unnamed groups.

use cadcraft_engine::Session;
use serde_json::json;

/// GROUPEDIT's description and selectable (used by the Object Grouping dialog), checked before
/// anything changes; CLASSICGROUP's JSON form lists the groups.
#[test]
fn groupedit_description_and_selectable() {
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [1, 0]] })).unwrap();
    s.execute("group", &json!({ "name": "G1", "handles": ["100"] })).unwrap();
    s.execute("groupedit", &json!({ "name": "g1", "description": " Walls ", "selectable": false })).unwrap();
    let g = s.doc().unwrap().groups[0].clone();
    assert_eq!((g.description.as_str(), g.selectable), ("Walls", false));
    for bad in [json!({ "name": "G1", "description": "a\nb", "rename": "G2" }), json!({ "name": "G1", "selectable": "no", "rename": "G2" })] {
        assert!(s.execute("groupedit", &bad).is_err(), "{bad}");
        assert_eq!(s.doc().unwrap().groups[0].name, "G1", "nothing changed");
    }
    let listed = s.execute("classicgroup", &json!({})).unwrap();
    assert_eq!(listed["groups"][0]["description"], json!("Walls"));
}

/// A copy of a whole group is a new unnamed group of the copies; a copy of part of one isn't.
#[test]
fn copying_a_group_makes_an_unnamed_group() {
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [1, 0]] })).unwrap();
    s.execute("line", &json!({ "points": [[0, 1], [1, 1]] })).unwrap();
    s.execute("group", &json!({ "name": "Door", "handles": ["100", "101"], "description": "Hinged" })).unwrap();
    let r = s.execute("copy", &json!({ "handles": ["100", "101"], "delta": [5, 0] })).unwrap();
    let d = s.doc().unwrap();
    assert_eq!(d.groups.len(), 2);
    let copy = &d.groups[1];
    assert!(copy.name.starts_with("*A"));
    assert_eq!(copy.description, "Hinged");
    let new: Vec<String> = r["handles"].as_array().unwrap().iter().map(|h| h.as_str().unwrap().to_string()).collect();
    assert_eq!(copy.members.iter().map(|h| h.hex()).collect::<Vec<_>>(), new);
    s.execute("copy", &json!({ "handles": ["100"], "delta": [0, 5] })).unwrap();
    assert_eq!(s.doc().unwrap().groups.len(), 2, "part of a group: no new group");
}

/// GROUPDISPLAYMODE: a selectable group whose members are all selected shows as one, with its
/// box; dragging its single grip moves the group only (one undo step); mode 0, a partial
/// selection or an unselectable group shows nothing.
#[test]
fn a_selected_group_shows_one_grip_that_moves_it() {
    use cadcraft_engine::Input;
    use cadcraft_engine::doc::Handle;
    use cadcraft_engine::geom::Vec2;
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [4, 0]] })).unwrap();
    s.execute("line", &json!({ "points": [[0, 2], [4, 2]] })).unwrap();
    s.execute("line", &json!({ "points": [[10, 10], [11, 10]] })).unwrap();
    s.execute("group", &json!({ "name": "Door", "handles": ["100", "101"] })).unwrap();
    let h = |x: &str| Handle(u64::from_str_radix(x, 16).unwrap());
    s.set_selection(vec![h("100")]);
    assert!(s.groups_shown().is_empty(), "part of the group selected");
    s.set_selection(vec![h("100"), h("101"), h("102")]);
    let shown = s.groups_shown();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "Door");
    assert_eq!(shown[0].members, vec![h("100"), h("101")]);
    assert_eq!(shown[0].grip(), Vec2::new(2.0, 1.0), "the centre of the group's box");

    // Its grip moves the group, not the other selected line.
    s.start_group_grip_edit(&shown[0].members, shown[0].grip()).unwrap();
    s.input(Input::Point(Vec2::new(7.0, 1.0))).unwrap();
    assert!(s.current_prompt().is_none(), "the edit ended");
    let d = s.doc().unwrap();
    let ends = |x: &str| d.entity(h(x)).unwrap().kind.grips();
    assert_eq!(ends("100")[0], Vec2::new(5.0, 0.0));
    assert_eq!(ends("101")[0], Vec2::new(5.0, 2.0));
    assert_eq!(ends("102")[0], Vec2::new(10.0, 10.0), "not a member: stays");
    s.execute("u", &json!({})).unwrap();
    assert_eq!(s.doc().unwrap().entity(h("100")).unwrap().kind.grips()[0], Vec2::new(0.0, 0.0), "one undo");

    s.execute("setvar", &json!({ "name": "GROUPDISPLAYMODE", "value": 0 })).unwrap();
    s.set_selection(vec![h("100"), h("101")]);
    assert!(s.groups_shown().is_empty(), "mode 0: every member's grips");
    assert!(s.execute("setvar", &json!({ "name": "GROUPDISPLAYMODE", "value": 3 })).is_err());
    s.execute("setvar", &json!({ "name": "GROUPDISPLAYMODE", "value": 1 })).unwrap();
    assert_eq!(s.groups_shown().len(), 1);
    s.execute("groupedit", &json!({ "name": "Door", "selectable": false })).unwrap();
    s.set_selection(vec![h("100"), h("101")]);
    assert!(s.groups_shown().is_empty(), "an unselectable group shows its members' grips");
}
