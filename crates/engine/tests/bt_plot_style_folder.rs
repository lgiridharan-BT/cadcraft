// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Plot Styles folder (`<settings>/plotstyles`): tables kept there are offered to every
//! drawing, Save & Close (`put` with `folder: true`) writes them, and a layout or plot that
//! uses one copies it into the drawing. Its own test binary: it sets the settings folder.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::cmd::plot_styles::{self, folder};
use cadcraft_engine::doc::PlotStyleTable;
use serde_json::{Value, json};

fn fake_plot(d: &cadcraft_engine::doc::Drawing, _: &cadcraft_engine::doc::Space, _: &Value) -> Result<Vec<u8>, String> {
    // The plotter sees the drawing's tables.
    Ok(d.plot_style_tables.iter().map(|t| t.name.clone()).collect::<Vec<_>>().join(",").into_bytes())
}

#[test]
fn the_plot_styles_folder() {
    let dir = std::env::temp_dir().join(format!("cadcraft-plotstyles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cadcraft_engine::settings_dir::set(Some(dir.clone()));
    set_io(IoHooks { read: |_, _| Err("no reader".into()), write: |_, _| Err("no writer".into()), plot: Some(fake_plot) });
    assert!(folder::available());
    assert!(folder::names().is_empty(), "no folder yet: no tables");

    // Save & Close keeps the table in the drawing and in the folder.
    let mut s = Session::new();
    let mut t = PlotStyleTable::color_dependent("office.ctb", "Office", |_| None);
    t.styles[0].screening = 40;
    let r = s.execute("stylesmanager", &json!({ "action": "put", "table": t, "folder": true })).unwrap();
    assert_eq!((r["inDrawing"].clone(), r["inFolder"].clone()), (json!(true), json!(true)));
    let file = dir.join("plotstyles").join("office.ctb");
    assert!(file.is_file(), "{}", file.display());
    assert_eq!(folder::names(), vec!["office.ctb".to_string()]);

    // Another drawing is offered it, after its own tables and before the built-in ones.
    let mut s2 = Session::new();
    let names = plot_styles::table_names(s2.doc().unwrap());
    assert_eq!(names.first().map(String::as_str), Some("office.ctb"), "{names:?}");
    assert!(names.iter().any(|n| n == "monochrome.ctb"));
    let list = s2.execute("stylesmanager", &json!({ "action": "list" })).unwrap();
    let office = list["tables"].as_array().unwrap().iter().find(|x| x["name"] == "office.ctb").unwrap().clone();
    assert_eq!((office["inFolder"].clone(), office["inDrawing"].clone()), (json!(true), json!(false)));
    assert_eq!(plot_styles::find(s2.doc().unwrap(), "OFFICE.ctb").unwrap().styles[0].screening, 40);
    assert!(s2.doc().unwrap().plot_style_tables.is_empty());

    // Choosing it for a layout copies it into the drawing, so the drawing plots the same anywhere.
    s2.execute("pagesetup", &json!({ "layout": "Layout1", "plotStyleTable": "office.ctb" })).unwrap();
    assert!(s2.doc().unwrap().plot_style_tables.iter().any(|t| t.name == "office.ctb"));

    // A plot that names it does too.
    let mut s3 = Session::new();
    s3.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let r = s3.execute("plot", &json!({ "plotStyleTable": "office.ctb" })).unwrap();
    let seen = String::from_utf8(cadcraft_engine::cmd::file::base64_decode(r["data"].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(seen, "office.ctb");

    // Editing a built-in table and saving it keeps an edited copy that shadows the built-in one.
    let mut mono = plot_styles::find(s3.doc().unwrap(), "monochrome.ctb").unwrap();
    mono.styles[2].color = None;
    s3.execute("stylesmanager", &json!({ "action": "put", "table": mono, "folder": true })).unwrap();
    assert!(dir.join("plotstyles").join("monochrome.ctb").is_file());
    let s4 = Session::new();
    assert_eq!(plot_styles::find(s4.doc().unwrap(), "monochrome.ctb").unwrap().styles[2].color, None, "the folder's copy");

    // Only plain table file names reach the folder; junk files are skipped.
    for bad in ["../x.ctb", "a/b.ctb", "a\\b.ctb", "x.txt", ".ctb", " x.ctb", "c:x.ctb"] {
        assert!(!folder::valid_name(bad), "{bad}");
    }
    std::fs::write(dir.join("plotstyles").join("broken.ctb"), b"not a table").unwrap();
    std::fs::write(dir.join("plotstyles").join("notes.txt"), b"x").unwrap();
    assert!(plot_styles::find(s4.doc().unwrap(), "broken.ctb").is_none());
    assert!(!folder::names().iter().any(|n| n == "notes.txt"));
    let _ = std::fs::remove_dir_all(&dir);
}
