// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The hatch patterns added in the BridgeTower fork (material, block and brick, roofing,
//! flooring and ISO line patterns): HATCH makes each one and HATCH's pattern list offers it.

use cadcraft_engine::Session;
use serde_json::json;

const ADDED: [&str; 39] = [
    "ANGLE",
    "BOX",
    "BRASS",
    "CLAY",
    "CORK",
    "DOLMIT",
    "FLEX",
    "GRATE",
    "INSUL",
    "MUDST",
    "PLAST",
    "PLASTI",
    "SACNCR",
    "STEEL",
    "SWAMP",
    "TRANS",
    "TRIANG",
    "AR-B816",
    "AR-B816C",
    "AR-B88",
    "AR-BRELM",
    "AR-BRSTD",
    "AR-HBONE",
    "AR-PARQ1",
    "AR-RROOF",
    "ACAD_ISO02W100",
    "ACAD_ISO03W100",
    "ACAD_ISO04W100",
    "ACAD_ISO05W100",
    "ACAD_ISO06W100",
    "ACAD_ISO07W100",
    "ACAD_ISO08W100",
    "ACAD_ISO09W100",
    "ACAD_ISO10W100",
    "ACAD_ISO11W100",
    "ACAD_ISO12W100",
    "ACAD_ISO13W100",
    "ACAD_ISO14W100",
    "ACAD_ISO15W100",
];

#[test]
fn every_added_pattern_hatches_and_is_listed() {
    let mut s = Session::new();
    for (i, name) in ADDED.iter().enumerate() {
        let x = 200.0 * i as f64;
        s.execute("rectang", &json!({ "p1": [x, 0], "p2": [x + 100.0, 100] })).unwrap();
        // Architectural patterns are full size: scale 1 on a 100-unit square is a few courses.
        let r = s.execute("hatch", &json!({ "points": [[x + 50.0, 50]], "pattern": name.to_ascii_lowercase() })).unwrap();
        assert!(r["handle"].is_string(), "{name}: {r}");
    }
    let d = s.doc().unwrap();
    let made: Vec<String> = d
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            cadcraft_engine::doc::EntityKind::Hatch(h) => Some(h.pattern.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(made.len(), ADDED.len());
    // Hatches go behind their boundaries, so compare as sets.
    for name in ADDED {
        assert!(made.iter().any(|m| m.eq_ignore_ascii_case(name)), "{name}: {made:?}");
    }
    let listed = s.execute("hatch.patterns", &json!({})).unwrap().to_string();
    for name in ADDED {
        assert!(listed.contains(&format!("\"{name}\"")), "{name} is listed");
    }
}
