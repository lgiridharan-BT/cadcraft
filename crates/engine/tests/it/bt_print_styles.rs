// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Hatch transparency (HPTRANSPARENCY, CETRANSPARENCY, HATCH/-HATCH/HATCHEDIT `transparency`)
//! and the Plot Style Table Editor's STYLESMANAGER actions (bulk `set` over colours, `put`,
//! the AutoCAD Form View fields).

use cadcraft_engine::Session;
use cadcraft_engine::doc::{EntityKind, Handle, PlotStyleTable, Transparency};
use serde_json::{Value, json};

fn rect(s: &mut Session, a: [f64; 2], b: [f64; 2]) {
    s.execute("rectang", &json!({ "p1": a, "p2": b })).unwrap();
}

fn transparency(s: &Session, h: &str) -> Transparency {
    s.doc().unwrap().entity(Handle::parse_hex(h).unwrap()).unwrap().common.transparency
}

fn handle(v: &Value) -> String {
    v["handle"].as_str().or_else(|| v["handles"][0].as_str()).unwrap().to_string()
}

fn last_hatch(s: &Session) -> String {
    s.doc().unwrap().model.iter().filter(|e| matches!(e.kind, EntityKind::Hatch(_))).last().unwrap().handle.hex()
}

fn getvar(s: &mut Session, name: &str) -> Value {
    s.execute("getvar", &json!({ "name": name })).unwrap()["value"].clone()
}

#[test]
fn hptransparency_and_cetransparency() {
    let mut s = Session::new();
    assert_eq!(getvar(&mut s, "HPTRANSPARENCY"), "use current");
    assert_eq!(getvar(&mut s, "CETRANSPARENCY"), "ByLayer");
    // New objects take CETRANSPARENCY.
    s.execute("setvar", &json!({ "name": "CETRANSPARENCY", "value": 30 })).unwrap();
    let l = handle(&s.execute("line", &json!({ "points": [[0, 20], [10, 20]] })).unwrap());
    assert_eq!(transparency(&s, &l), Transparency::Percent(30));
    // A hatch with HPTRANSPARENCY "use current" takes the current transparency too.
    rect(&mut s, [0.0, 0.0], [10.0, 10.0]);
    let h = handle(&s.execute("hatch", &json!({ "points": [[5, 5]] })).unwrap());
    assert_eq!(transparency(&s, &h), Transparency::Percent(30));
    // HPTRANSPARENCY wins for hatches.
    s.execute("setvar", &json!({ "name": "HPTRANSPARENCY", "value": 50 })).unwrap();
    rect(&mut s, [20.0, 0.0], [30.0, 10.0]);
    let h = handle(&s.execute("hatch", &json!({ "points": [[25, 5]] })).unwrap());
    assert_eq!(transparency(&s, &h), Transparency::Percent(50));
    for (v, want) in [(json!("ByBlock"), "ByBlock"), (json!("bylayer"), "ByLayer"), (json!("Use Current"), "use current")] {
        s.execute("setvar", &json!({ "name": "HPTRANSPARENCY", "value": v })).unwrap();
        assert_eq!(getvar(&mut s, "HPTRANSPARENCY"), want);
    }
    // 0 to 90 only, like AutoCAD.
    for bad in [json!(91), json!(-1), json!("lots")] {
        assert!(s.execute("setvar", &json!({ "name": "HPTRANSPARENCY", "value": bad })).is_err(), "{bad}");
    }
    assert!(s.execute("setvar", &json!({ "name": "CETRANSPARENCY", "value": "use current" })).is_err(), "only hatches have 'use current'");
}

#[test]
fn hatch_and_hatchedit_transparency_parameter() {
    let mut s = Session::new();
    rect(&mut s, [0.0, 0.0], [10.0, 10.0]);
    s.execute("hatch", &json!({ "points": [[5, 5]], "transparency": 70 })).unwrap();
    let h = last_hatch(&s);
    assert_eq!(transparency(&s, &h), Transparency::Percent(70));
    assert!(s.execute("hatch", &json!({ "points": [[5, 5]], "transparency": 95 })).is_err());
    s.execute("hatchedit", &json!({ "handles": [h], "transparency": 25 })).unwrap();
    assert_eq!(transparency(&s, &h), Transparency::Percent(25));
    s.execute("hatchedit", &json!({ "handles": [h], "transparency": "ByLayer" })).unwrap();
    assert_eq!(transparency(&s, &h), Transparency::ByLayer);
    // Undo brings the edit back.
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(transparency(&s, &h), Transparency::Percent(25));
}

#[test]
fn dash_hatch_transparency_keyword() {
    let mut s = Session::new();
    rect(&mut s, [0.0, 0.0], [10.0, 10.0]);
    s.script("-HATCH\nR\n40\n5,5\n\n").unwrap();
    assert!(s.running.is_none(), "{}", s.prompt_text());
    assert_eq!(transparency(&s, &last_hatch(&s)), Transparency::Percent(40));
    // The answer is remembered in HPTRANSPARENCY, as AutoCAD does.
    assert_eq!(getvar(&mut s, "HPTRANSPARENCY"), "40");
}

/// AutoCAD's Form View: select every colour, take green out, Color = Black. Green keeps the
/// object's colour; everything else prints black.
#[test]
fn everything_black_except_green() {
    let mut s = Session::new();
    let r = s.execute("stylesmanager", &json!({ "action": "new", "name": "office.ctb", "from": "default.ctb" })).unwrap();
    assert_eq!(r["inDrawing"], true, "the reply says where the new table is");
    let colors: Vec<u64> = (1..=255).filter(|c| *c != 3).collect();
    let r = s.execute("stylesmanager", &json!({ "action": "set", "name": "office.ctb", "colors": colors, "style": { "color": "#000000" } })).unwrap();
    assert_eq!(r["changed"], 254);
    let t = s.doc().unwrap().plot_style_tables.iter().find(|t| t.name == "office.ctb").unwrap().clone();
    assert_eq!(t.styles[2].color, None, "Color_3 (green)");
    assert!(t.styles.iter().enumerate().all(|(i, st)| i == 2 || st.color == Some(cadcraft_engine::doc::color::Rgb(0, 0, 0))));
    // One undo takes the whole bulk edit back.
    s.execute("undo", &json!({})).unwrap();
    let t = s.doc().unwrap().plot_style_tables.iter().find(|t| t.name == "office.ctb").unwrap().clone();
    assert!(t.styles.iter().all(|st| st.color.is_none()));
    // `colors` is for colour-dependent tables; `styles` names named-table styles.
    assert!(s.execute("stylesmanager", &json!({ "action": "set", "name": "office.ctb", "colors": [0], "style": { "color": null } })).is_err());
    assert!(s.execute("stylesmanager", &json!({ "action": "set", "name": "default.stb", "colors": [1], "style": { "screening": 50 } })).is_err());
    let r = s
        .execute("stylesmanager", &json!({ "action": "set", "name": "default.stb", "styles": ["Black", "Thick"], "style": { "screening": 50 } }))
        .unwrap();
    assert_eq!(r["changed"], 2);
}

/// The Form View's other fields and the General tab.
#[test]
fn form_view_fields_and_general_tab() {
    let mut s = Session::new();
    s.execute("stylesmanager", &json!({ "action": "new", "name": "pens.ctb" })).unwrap();
    s.execute(
        "stylesmanager",
        &json!({ "action": "set", "name": "pens.ctb", "colors": [1, 2], "style": { "dither": false, "adaptive": false, "pen": 7, "virtualPen": 12, "grayscale": true, "screening": 60, "end": "round", "join": "bevel", "fill": "checkerboard", "lineweight": 0.35 } }),
    )
    .unwrap();
    s.execute(
        "stylesmanager",
        &json!({ "action": "set", "name": "pens.ctb", "applyGlobalScale": true, "globalScale": 2.5, "lineweights": [0.0, 0.1, 0.35, 0.7] }),
    )
    .unwrap();
    let t = s.execute("stylesmanager", &json!({ "action": "get", "name": "pens.ctb" })).unwrap();
    let st = &t["styles"][0];
    assert_eq!(
        (st["dither"].clone(), st["adaptive"].clone(), st["pen"].clone(), st["virtualPen"].clone()),
        (json!(false), json!(false), json!(7), json!(12))
    );
    assert_eq!(st["lineweight"], 35);
    assert_eq!(t["styles"][2].get("pen"), None, "Color_3 untouched");
    assert_eq!((t["applyGlobalScale"].clone(), t["globalScale"].clone()), (json!(true), json!(2.5)));
    assert_eq!(t["lineweightsMm"], json!([0.0, 0.1, 0.35, 0.7]));
    for bad in [json!({ "pen": 33 }), json!({ "virtualPen": 256 }), json!({ "dither": "yes" })] {
        assert!(s.execute("stylesmanager", &json!({ "action": "set", "name": "pens.ctb", "colors": [1], "style": bad })).is_err(), "{bad}");
    }
    assert!(s.execute("stylesmanager", &json!({ "action": "set", "name": "pens.ctb", "globalScale": 0 })).is_err());
    // "Automatic" pens.
    s.execute("stylesmanager", &json!({ "action": "set", "name": "pens.ctb", "colors": [1], "style": { "pen": "automatic", "virtualPen": 0 } }))
        .unwrap();
    let t = s.execute("stylesmanager", &json!({ "action": "get", "name": "pens.ctb" })).unwrap();
    assert_eq!((t["styles"][0].get("pen"), t["styles"][0].get("virtualPen")), (None, None));
}

/// Save & Close: the editor's whole table in one undoable `put`.
#[test]
fn put_stores_the_whole_table() {
    let mut s = Session::new();
    let mut t = PlotStyleTable::color_dependent("site", "Site plans", |_| None);
    t.styles[0].color = Some(cadcraft_engine::doc::color::Rgb(0, 0, 0));
    let r = s.execute("stylesmanager", &json!({ "action": "put", "table": t })).unwrap();
    assert_eq!(r["name"], "site.ctb", "the extension follows the kind");
    assert_eq!(r["inDrawing"], true);
    let stored = s.doc().unwrap().plot_style_tables.iter().find(|x| x.name == "site.ctb").unwrap().clone();
    assert_eq!(stored.styles[0].color, Some(cadcraft_engine::doc::color::Rgb(0, 0, 0)));
    // Save As to a name in use asks first (`replace: false`), then replaces.
    let e = s.execute("stylesmanager", &json!({ "action": "put", "name": "site.ctb", "table": t, "replace": false })).unwrap_err();
    assert!(e.to_string().contains("already"), "{e}");
    assert!(
        s.execute("stylesmanager", &json!({ "action": "put", "name": "monochrome.ctb", "table": t, "replace": false })).is_err(),
        "built-in names too"
    );
    s.execute("stylesmanager", &json!({ "action": "put", "name": "site.ctb", "table": t, "replace": true })).unwrap();
    // A colour-dependent table can't be saved as .stb, nor hostile values kept.
    assert!(s.execute("stylesmanager", &json!({ "action": "put", "name": "x.stb", "table": t })).is_err());
    let mut wild = t.clone();
    wild.styles[0].pen = 900;
    wild.global_scale = f64::NAN;
    let mut v = serde_json::to_value(&wild).unwrap();
    v["globalScale"] = json!(-5);
    s.execute("stylesmanager", &json!({ "action": "put", "name": "wild.ctb", "table": v })).unwrap();
    let w = s.doc().unwrap().plot_style_tables.iter().find(|x| x.name == "wild.ctb").unwrap().clone();
    assert!(w.styles[0].pen <= 32 && w.global_scale > 0.0, "{} {}", w.styles[0].pen, w.global_scale);
    assert!(s.execute("stylesmanager", &json!({ "action": "put" })).is_err());
    // Undo removes the put.
    let n = s.doc().unwrap().plot_style_tables.len();
    s.execute("undo", &json!({})).unwrap();
    assert_eq!(s.doc().unwrap().plot_style_tables.len(), n - 1);
}
