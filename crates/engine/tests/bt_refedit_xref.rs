// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! REFEDIT of an external reference: REFCLOSE Save writes the edits back into the referenced
//! drawing (objects left alone keep their handles and exact numbers, edited ones keep their
//! handles, erased ones go, new ones are added; symbol names lose the `xref|` prefix and a host
//! layer comes along), keeps a backup, refuses when the file changed since it was loaded, and
//! writes nothing when nothing changed.

use std::path::Path;

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::doc::geom::Vec3;
use cadcraft_engine::doc::{Circle, Drawing, Entity, EntityKind, Handle, Layer, Line};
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

fn save(d: &Drawing, path: &Path) {
    std::fs::write(path, cadcraft_io::write(d, path).unwrap()).unwrap();
}

fn read(path: &Path) -> Drawing {
    cadcraft_io::read(&std::fs::read(path).unwrap(), path).unwrap()
}

fn push(d: &mut Drawing, layer: &str, kind: EntityKind) -> Handle {
    let h = d.new_handle();
    let mut e = Entity::new(h, kind);
    e.common.layer = layer.into();
    d.model.push(e);
    h
}

fn line(a: (f64, f64), b: (f64, f64)) -> EntityKind {
    EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(b.0, b.1, 0.0) })
}

/// The door drawing: two lines on A-DOOR and a circle; returns their handles.
fn door(path: &Path) -> [Handle; 3] {
    let mut d = Drawing::new_metric();
    d.layers.push(Layer { name: "A-DOOR".into(), ..Layer::default() });
    let a = push(&mut d, "A-DOOR", line((0.0, 0.0), (10.0, 0.0)));
    let b = push(&mut d, "A-DOOR", line((0.0, 3.0), (10.0, 3.0)));
    let c = push(&mut d, "A-DOOR", EntityKind::Circle(Circle { center: Vec3::new(5.0, 1.5, 0.0), radius: 1.0 }));
    save(&d, path);
    [a, b, c]
}

/// The working copy of the block object `src` (`refedit` returns the copies in block order).
fn copies(r: &Value) -> Vec<String> {
    r["working"].as_array().unwrap().iter().map(|h| h.as_str().unwrap().to_string()).collect()
}

fn host(dir: &temp_dir::TempDir, rotation: f64) -> Session {
    let host = dir.join("host.dxf");
    save(&Drawing::new_metric(), &host);
    let mut s = Session::new();
    s.execute("open", &json!({ "path": host.to_string_lossy() })).unwrap();
    let r = s.execute("xattach", &json!({ "path": "door.dxf", "at": [100, 50], "rotation": rotation })).unwrap();
    assert_eq!(r["name"], "door");
    s
}

fn insert_of(s: &Session) -> String {
    s.doc().unwrap().model.iter().find(|e| matches!(e.kind, EntityKind::Insert(_))).unwrap().handle.hex()
}

#[test]
fn refclose_writes_the_xref_back_to_its_drawing() {
    hooks();
    let dir = temp_dir::TempDir::new("refedit-xref");
    let file = dir.join("door.dxf");
    let [a, b, c] = door(&file);
    let before = read(&file);
    // Rotated: the copies go through the reference's transform and back.
    let mut s = host(&dir, 30.0);
    let r = s.execute("refedit", &json!({ "handle": insert_of(&s) })).unwrap();
    assert_eq!(r["block"], "door");
    let w = copies(&r);
    assert_eq!(w.len(), 3);
    // Move the second line 2 units along the door's own X (rotated 30° in the host), erase the
    // circle, and draw a new line on a host layer.
    let (dx, dy) = (2.0 * 30f64.to_radians().cos(), 2.0 * 30f64.to_radians().sin());
    s.execute("move", &json!({ "handles": [w[1]], "delta": [dx, dy] })).unwrap();
    s.execute("erase", &json!({ "handles": [w[2]] })).unwrap();
    s.execute("layer.new", &json!({ "name": "A-NEW", "color": 3, "current": true })).unwrap();
    s.execute("line", &json!({ "points": [[100, 50], [100, 60]] })).unwrap();
    let r = s.execute("refclose", &json!({})).unwrap();
    let x = &r["xref"];
    assert_eq!(
        (x["written"].clone(), x["kept"].clone(), x["changed"].clone(), x["erased"].clone(), x["added"].clone()),
        (json!(true), json!(1), json!(1), json!(1), json!(1)),
        "{r}"
    );

    let after = read(&file);
    assert_eq!(after.model.len(), 3);
    // Left alone: the very same object.
    assert_eq!(**after.entity(a).unwrap(), **before.entity(a).unwrap(), "untouched objects are kept exactly");
    // Edited: same handle, moved 2 along X in the door's coordinates, on its own layer name.
    let moved = after.entity(b).unwrap();
    assert_eq!(moved.common.layer, "A-DOOR");
    match &moved.kind {
        EntityKind::Line(l) => assert!((l.a.x - 2.0).abs() < 1e-9 && (l.a.y - 3.0).abs() < 1e-9, "{l:?}"),
        k => panic!("{k:?}"),
    }
    assert!(after.entity(c).is_none(), "the erased circle is gone");
    // Added: the new line, with the host layer copied in.
    let new = after.model.iter().find(|e| ![a, b, c].contains(&e.handle)).unwrap();
    assert_eq!(new.common.layer, "A-NEW");
    assert_eq!(after.layer("A-NEW").map(|l| l.color), Some(cadcraft_engine::doc::color::Color::Index(3)));
    assert!(after.layers.iter().all(|l| !l.name.contains('|')), "no prefixed names written");
    assert!(dir.join("door.dxf.bak").exists(), "the previous file is kept as a backup");
    // The host shows the edit through the xref, and nothing is being edited any more.
    assert!(s.doc().unwrap().refedit.is_none());
    assert_eq!(s.doc().unwrap().block("door").unwrap().entities.len(), 3);
}

#[test]
fn a_changed_file_is_not_overwritten_and_no_change_writes_nothing() {
    hooks();
    let dir = temp_dir::TempDir::new("refedit-xref-changed");
    let file = dir.join("door.dxf");
    door(&file);
    let mut s = host(&dir, 0.0);

    // Nothing edited: nothing written.
    s.execute("refedit", &json!({ "handle": insert_of(&s) })).unwrap();
    let r = s.execute("refclose", &json!({})).unwrap();
    assert_eq!(r["xref"]["written"], json!(false), "{r}");
    assert!(!dir.join("door.dxf.bak").exists());

    // The file changes behind the edit: REFCLOSE refuses and the edit stays open.
    let r = s.execute("refedit", &json!({ "handle": insert_of(&s) })).unwrap();
    s.execute("erase", &json!({ "handles": [copies(&r)[0]] })).unwrap();
    let mut other = read(&file);
    push(&mut other, "A-DOOR", line((50.0, 0.0), (60.0, 0.0)));
    save(&other, &file);
    let written = std::fs::read(&file).unwrap();
    let e = s.execute("refclose", &json!({})).unwrap_err().to_string();
    assert!(e.contains("changed since"), "{e}");
    assert_eq!(std::fs::read(&file).unwrap(), written, "the file is untouched");
    assert!(s.doc().unwrap().refedit.is_some(), "the edit stays open");
    s.execute("refclose", &json!({ "option": "discard" })).unwrap();
    assert!(s.doc().unwrap().refedit.is_none());
}
