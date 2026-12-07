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
