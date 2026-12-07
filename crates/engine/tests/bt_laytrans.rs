// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! LAYTRANS, the Layer Translator: objects move to the target layers (model, layouts and block
//! definitions), targets take the standards drawing's properties (and its linetype), empty source
//! layers are purged, and a bad mapping changes nothing.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::doc::color::Color;
use serde_json::json;

#[path = "support/temp_dir.rs"]
mod temp_dir;

fn hooks() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: None,
    });
}

#[test]
fn layers_translate_to_the_standards_layers() {
    hooks();
    let dir = temp_dir::TempDir::new("laytrans");
    // The office standard: A-WALL red, dashed, 0.50 mm, described.
    let mut std_session = Session::new();
    std_session.execute("linetype", &json!({ "load": "DASHED" })).unwrap();
    std_session.execute("layer.new", &json!({ "name": "A-WALL", "color": 1, "lineweight": 0.5 })).unwrap();
    std_session.execute("layer.set", &json!({ "name": "A-WALL", "description": "Walls", "linetype": "DASHED" })).unwrap();
    let std_path = std::path::PathBuf::from(dir.path_str("office-standard.dxf"));
    std::fs::write(&std_path, cadcraft_io::write(std_session.doc().unwrap(), &std_path).unwrap()).unwrap();
    let std_layer = std_session.doc().unwrap().layer("A-WALL").cloned().unwrap();

    // This drawing: walls on "WALLS" (model and a block), notes on "TXT".
    let mut s = Session::new();
    s.execute("layer.new", &json!({ "name": "WALLS", "color": 3, "current": true })).unwrap();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]], "color": 5 })).unwrap();
    let l2 = s.execute("line", &json!({ "points": [[0, 5], [10, 5]] })).unwrap()["handles"].clone();
    s.execute("block", &json!({ "name": "W", "base": [0, 0], "handles": l2 })).unwrap();
    s.execute("layer.new", &json!({ "name": "TXT" })).unwrap();

    let listed = s.execute("laytrans.layers", &json!({ "standard": std_path.to_string_lossy() })).unwrap();
    assert!(listed["layers"].as_array().unwrap().iter().any(|l| l["name"] == "A-WALL"));

    let r = s
        .execute("laytrans", &json!({ "map": { "walls": "A-WALL", "TXT": "A-NOTE" }, "standard": std_path.to_string_lossy(), "forceColor": true }))
        .unwrap();
    assert_eq!(r["created"], json!(["A-NOTE", "A-WALL"]), "{r}");
    assert_eq!(r["purged"], json!(["TXT", "WALLS"]));
    let d = s.doc().unwrap();
    let wall = d.layer("A-WALL").unwrap();
    assert_eq!(
        (wall.color, wall.lineweight, wall.description.as_str(), wall.linetype.as_str()),
        (std_layer.color, std_layer.lineweight, std_layer.description.as_str(), std_layer.linetype.as_str())
    );
    assert!(d.layer("WALLS").is_none() && d.layer("TXT").is_none());
    assert!(d.model.iter().all(|e| e.common.layer == "A-WALL" && e.common.color == Color::ByLayer), "moved, colour forced ByLayer");
    assert!(d.block("W").unwrap().entities.iter().all(|e| e.common.layer == "A-WALL"), "inside blocks too");
    assert_eq!(d.header.str("CLAYER", "0"), "A-WALL", "the current layer followed");
    assert_eq!(d.layer("A-NOTE").unwrap().color, Color::Index(7), "a target found nowhere gets default properties");

    // One undo puts it all back.
    s.execute("u", &json!({})).unwrap();
    assert!(s.doc().unwrap().layer("WALLS").is_some());

    // Bad mappings change nothing.
    for bad in [
        json!({ "map": { "NOPE": "X" } }),
        json!({ "map": { "WALLS": "a*b" } }),
        json!({ "map": {} }),
        json!({ "map": [{ "from": "WALLS", "to": "A" }, { "from": "walls", "to": "B" }] }),
    ] {
        assert!(s.execute("laytrans", &bad).is_err(), "{bad}");
    }
    assert!(s.doc().unwrap().layer("WALLS").is_some() && s.doc().unwrap().layer("A").is_none());

    // purge false keeps the emptied layer; blocks false leaves block contents (and so the layer).
    s.execute("laytrans", &json!({ "map": { "WALLS": "W2" }, "purge": false, "blocks": false })).unwrap();
    let d = s.doc().unwrap();
    assert!(d.layer("WALLS").is_some());
    assert!(d.block("W").unwrap().entities.iter().all(|e| e.common.layer == "WALLS"));
}
