// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Plot Styles folder (`<settings>/plotstyles`) as the Plot Style Table Editor uses it: Save &
//! Close (`put` with `folder: true`) writes the table there and into the drawing, other drawings
//! are offered it, a layout or plot that uses one copies it into the drawing, and a table file the
//! fork wrote before the folder came upstream (`x.ctb`) is still read and replaced by `x.ctb.json`
//! when saved. Its own test binary: it sets the settings folder.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::cmd::plotstyle_folder as folder;
use cadcraft_engine::doc::PlotStyleTable;
use cadcraft_engine::doc::{plot_style_folder_table, plot_style_table, plot_style_table_names};
use serde_json::{Value, json};

fn fake_plot(_: &cadcraft_engine::doc::Drawing, _: &cadcraft_engine::doc::Space, _: &Value) -> Result<Vec<u8>, String> {
    Ok(b"%PDF".to_vec())
}

#[test]
fn the_plot_styles_folder() {
    let dir = std::env::temp_dir().join(format!("cadcraft-plotstyles-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cadcraft_engine::settings_dir::set(Some(dir.clone()));
    set_io(IoHooks { read: |_, _| Err("no reader".into()), write: |_, _| Err("no writer".into()), plot: Some(fake_plot) });
    folder::reload();
    assert!(folder::location().is_some());
    assert!(folder::reload().is_empty(), "no folder yet: no tables");

    // Save & Close keeps the table in the drawing and in the folder.
    let mut s = Session::new();
    let mut t = PlotStyleTable::color_dependent("office.ctb", "Office", |_| None);
    t.styles[0].screening = 40;
    let r = s.execute("stylesmanager", &json!({ "action": "put", "table": t, "folder": true })).unwrap();
    assert_eq!((r["inDrawing"].clone(), r["inFolder"].clone()), (json!(true), json!(true)));
    let file = dir.join("plotstyles").join("office.ctb.json");
    assert!(file.is_file(), "{}", file.display());
    assert!(plot_style_folder_table("office.ctb").is_some());

    // Another drawing is offered it, after its own tables and before the built-in ones.
    let mut s2 = Session::new();
    let names = plot_style_table_names(s2.doc().unwrap());
    assert!(names.iter().any(|n| n == "office.ctb"), "{names:?}");
    assert!(names.iter().any(|n| n == "monochrome.ctb"));
    let list = s2.execute("stylesmanager", &json!({ "action": "list" })).unwrap();
    let office = list["tables"].as_array().unwrap().iter().find(|x| x["name"] == "office.ctb").unwrap().clone();
    assert_eq!((office["inFolder"].clone(), office["inDrawing"].clone()), (json!(true), json!(false)));
    assert_eq!(plot_style_table(s2.doc().unwrap(), "OFFICE.ctb").unwrap().styles[0].screening, 40);
    assert!(s2.doc().unwrap().plot_style_tables.is_empty());

    // Choosing it for a layout copies it into the drawing, so the drawing plots the same anywhere.
    s2.execute("pagesetup", &json!({ "layout": "Layout1", "plotStyleTable": "office.ctb" })).unwrap();
    assert!(s2.doc().unwrap().plot_style_tables.iter().any(|t| t.name == "office.ctb"));

    // A plot that names it does too.
    let mut s3 = Session::new();
    s3.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    s3.execute("plot", &json!({ "plotStyleTable": "office.ctb" })).unwrap();
    assert!(s3.doc().unwrap().plot_style_tables.iter().any(|t| t.name == "office.ctb"));

    // Editing a built-in table and saving it keeps an edited copy that shadows the built-in one.
    let mut mono = plot_style_table(s3.doc().unwrap(), "monochrome.ctb").unwrap();
    mono.styles[2].color = None;
    s3.execute("stylesmanager", &json!({ "action": "put", "table": mono, "folder": true })).unwrap();
    assert!(dir.join("plotstyles").join("monochrome.ctb.json").is_file());
    let s4 = Session::new();
    assert_eq!(plot_style_table(s4.doc().unwrap(), "monochrome.ctb").unwrap().styles[2].color, None, "the folder's copy");

    // Only plain table names reach the folder; unreadable files are skipped.
    for bad in ["../x.ctb", "a/b.ctb", "a\\b.ctb", ".ctb", " x.ctb", "c:x.ctb"] {
        assert!(!folder::valid_table_name(bad), "{bad}");
    }
    std::fs::write(dir.join("plotstyles").join("broken.ctb"), b"not a table").unwrap();
    std::fs::write(dir.join("plotstyles").join("notes.txt"), b"x").unwrap();
    folder::reload();
    assert!(plot_style_table(s4.doc().unwrap(), "broken.ctb").is_none());
    assert!(folder::warnings().iter().any(|w| w.starts_with("broken.ctb")), "{:?}", folder::warnings());
    assert!(!folder::warnings().iter().any(|w| w.contains("notes.txt")));
    std::fs::remove_file(dir.join("plotstyles").join("broken.ctb")).unwrap();

    // A table the fork saved before the folder came upstream, as `legacy.ctb`, is still offered,
    // and saving it again moves it to `legacy.ctb.json`.
    let old = PlotStyleTable::color_dependent("legacy.ctb", "Older file", |_| None);
    std::fs::write(dir.join("plotstyles").join("legacy.ctb"), old.to_file_text()).unwrap();
    folder::reload();
    let t = plot_style_folder_table("legacy.ctb").expect("the older file is read");
    assert_eq!(t.description, "Older file");
    let mut s5 = Session::new();
    s5.execute("stylesmanager", &json!({ "action": "put", "table": t, "folder": true })).unwrap();
    assert!(dir.join("plotstyles").join("legacy.ctb.json").is_file());
    assert!(!dir.join("plotstyles").join("legacy.ctb").exists(), "the older file is replaced");
    assert!(plot_style_folder_table("legacy.ctb").is_some());

    // `replace: false` (Save As) refuses a name in use.
    let e = s5.execute(
        "stylesmanager",
        &json!({ "action": "put", "table": PlotStyleTable::color_dependent("legacy.ctb", "", |_| None), "replace": false, "folder": true }),
    );
    assert!(e.unwrap_err().to_string().contains("already exists"));
    let _ = std::fs::remove_dir_all(&dir);
}
