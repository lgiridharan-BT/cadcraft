// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! DesignCenter (ADCENTER): another drawing's content is listed with what this drawing already
//! has marked; adding copies definitions with what they need (a layer's linetype, a dimension
//! style's text style and arrowhead block, a block's layers), skips names already here, takes one
//! undo, and a bad request changes nothing.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::doc::{DimStyle, MLineStyle, TextStyle};
use serde_json::{Value, json};

#[path = "support/temp_dir.rs"]
mod temp_dir;

fn hooks() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
}

/// The office library drawing: layer A-WALL (DASHED), text style ARCH, dimension style ARCH-DIM
/// (ARCH text, TICK arrows), multiline style WALL2 (HIDDEN), blocks DOOR (on A-DOOR) and TICK.
fn library(dir: &temp_dir::TempDir) -> String {
    let mut s = Session::new();
    s.execute("linetype", &json!({ "load": "DASHED" })).unwrap();
    s.execute("linetype", &json!({ "load": "HIDDEN" })).unwrap();
    s.execute("layer.new", &json!({ "name": "A-WALL", "color": 1 })).unwrap();
    s.execute("layer.set", &json!({ "name": "A-WALL", "linetype": "DASHED" })).unwrap();
    s.execute("layer.new", &json!({ "name": "A-DOOR", "color": 4, "current": true })).unwrap();
    let door = s.execute("line", &json!({ "points": [[0, 0], [3, 0]] })).unwrap()["handles"].clone();
    s.execute("block", &json!({ "name": "DOOR", "base": [0, 0], "handles": door })).unwrap();
    s.execute("layer.current", &json!({ "name": "0" })).unwrap();
    let tick = s.execute("line", &json!({ "points": [[-0.5, -0.5], [0.5, 0.5]] })).unwrap()["handles"].clone();
    s.execute("block", &json!({ "name": "TICK", "base": [0, 0], "handles": tick })).unwrap();
    let d = s.doc_mut().unwrap();
    d.text_styles.push(TextStyle { name: "ARCH".into(), font: "romans".into(), height: 0.125, ..Default::default() });
    d.dim_styles.push(DimStyle { name: "ARCH-DIM".into(), text_style: "ARCH".into(), arrow_block: "TICK".into(), ..Default::default() });
    let mut ml = MLineStyle { name: "WALL2".into(), ..Default::default() };
    for e in &mut ml.elements {
        e.linetype = "HIDDEN".into();
    }
    d.mline_styles.push(ml);
    let path = dir.path_str("office-library.dxf");
    std::fs::write(&path, cadcraft_io::write(s.doc().unwrap(), std::path::Path::new(&path)).unwrap()).unwrap();
    path
}

fn names(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap()).collect()
}

fn exists(v: &Value, name: &str) -> bool {
    v.as_array().unwrap().iter().find(|e| e["name"] == name).unwrap()["exists"].as_bool().unwrap()
}

#[test]
fn designcenter_lists_and_adds_content_with_what_it_needs() {
    hooks();
    let dir = temp_dir::TempDir::new("adcenter");
    let lib = library(&dir);
    let mut s = Session::new();

    let l = s.execute("adcenter", &json!({ "path": lib })).unwrap();
    assert!(names(&l["blocks"]).contains(&"DOOR") && names(&l["blocks"]).contains(&"TICK"), "{l}");
    assert!(names(&l["layers"]).contains(&"A-WALL"));
    assert!(names(&l["dimStyles"]).contains(&"ARCH-DIM"));
    assert!(names(&l["mlineStyles"]).contains(&"WALL2"));
    assert!(exists(&l["layers"], "0"), "this drawing has layer 0");
    assert!(!exists(&l["layers"], "A-WALL"));
    assert!(!exists(&l["blocks"], "DOOR"));

    // A layer brings its linetype.
    let r = s.execute("adcenter.add", &json!({ "path": lib, "kind": "layers", "names": ["a-wall", "0"] })).unwrap();
    assert_eq!(r, json!({ "added": ["A-WALL"], "skipped": ["0"] }));
    let d = s.doc().unwrap();
    assert_eq!(d.layer("A-WALL").unwrap().linetype, "DASHED");
    assert!(d.linetype("DASHED").is_some(), "the layer's linetype came along");

    // A dimension style brings its text style and arrowhead block.
    let r = s.execute("adcenter.add", &json!({ "path": lib, "kind": "dimStyles", "names": ["ARCH-DIM"] })).unwrap();
    assert_eq!(r["added"], json!(["ARCH-DIM"]));
    let d = s.doc().unwrap();
    assert!(d.text_styles.iter().any(|t| t.name == "ARCH"));
    assert!(d.block("TICK").is_some(), "the arrowhead block came along");

    // A multiline style brings its elements' linetypes.
    s.execute("adcenter.add", &json!({ "path": lib, "kind": "mlineStyles", "names": "WALL2" })).unwrap();
    assert!(s.doc().unwrap().linetype("HIDDEN").is_some());

    // A block brings its objects' layers; one already here is skipped.
    let r = s.execute("adcenter.add", &json!({ "path": lib, "kind": "blocks", "names": ["DOOR", "TICK"] })).unwrap();
    assert_eq!(r, json!({ "added": ["DOOR"], "skipped": ["TICK"] }));
    let d = s.doc().unwrap();
    assert_eq!(d.block("DOOR").unwrap().entities.len(), 1);
    assert!(d.layer("A-DOOR").is_some(), "the block's layer came along");

    // One undo takes back the last add.
    s.execute("u", &json!({})).unwrap();
    assert!(s.doc().unwrap().block("DOOR").is_none());
    assert!(s.doc().unwrap().layer("A-WALL").is_some(), "earlier adds stay");

    // The listing now marks what is here.
    let l = s.execute("adcenter", &json!({ "path": lib })).unwrap();
    assert!(exists(&l["layers"], "A-WALL") && exists(&l["dimStyles"], "ARCH-DIM") && !exists(&l["blocks"], "DOOR"));
}

#[test]
fn bad_designcenter_requests_change_nothing() {
    hooks();
    let dir = temp_dir::TempDir::new("adcenter-bad");
    let lib = library(&dir);
    let mut s = Session::new();
    let before = s.doc().unwrap().layers.len();
    for bad in [
        json!({ "path": lib, "kind": "layers", "names": ["A-WALL", "NOPE"] }),
        json!({ "path": lib, "kind": "widgets", "names": ["A-WALL"] }),
        json!({ "path": lib, "kind": "layers", "names": [] }),
        json!({ "path": lib, "kind": "layers" }),
        json!({ "kind": "layers", "names": ["A-WALL"] }),
        json!({ "path": dir.path_str("missing.dxf"), "kind": "layers", "names": ["A-WALL"] }),
    ] {
        assert!(s.execute("adcenter.add", &bad).is_err(), "{bad}");
    }
    assert_eq!(s.doc().unwrap().layers.len(), before);
    assert!(s.execute("adcenter", &json!({})).is_err());
}
