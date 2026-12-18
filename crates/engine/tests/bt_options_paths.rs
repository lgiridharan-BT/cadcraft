// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Options ▸ Files and Plot and Publish in the engine: the Printer Configuration and Plot Style
//! Table search paths, the plot stamp fields (PLOTSTAMP), and the AutoSnap and AutoTrack system
//! variables (AUTOSNAP, APBOX, TRACKPATH). Its own test binary: it sets the settings folder and
//! process-wide user folders.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, base64_decode, set_io};
use cadcraft_engine::user_folders::{self, Folder};
use serde_json::{Value, json};

fn echo(_: &cadcraft_engine::doc::Drawing, _: &cadcraft_engine::doc::Space, o: &Value) -> Result<Vec<u8>, String> {
    Ok(o.to_string().into_bytes())
}

/// What the plotter was told for `p`.
fn told(s: &mut Session, p: Value) -> Value {
    let r = s.execute("plot", &p).unwrap();
    serde_json::from_slice(&base64_decode(r["data"].as_str().unwrap()).unwrap()).unwrap()
}

#[test]
fn search_paths_plot_stamp_and_autosnap() {
    set_io(IoHooks { read: |_, _| Err("no reader".into()), write: |_, _| Err("no writer".into()), plot: Some(echo) });
    let root = std::env::temp_dir().join(format!("cadcraft-bt-paths-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    cadcraft_engine::settings_dir::set(Some(root.join("settings")));
    let mut s = Session::new();

    // The Printer Configuration Search Path: plotter configurations go to the chosen folder.
    assert!(user_folders::set(Folder::Plotters, "relative").is_err(), "a folder must be a full path");
    let plotters_dir = root.join("Shared Plotters");
    user_folders::set(Folder::Plotters, &plotters_dir.to_string_lossy()).unwrap();
    s.execute("plottermanager", &json!({ "action": "new", "name": "Office Plotter", "output": "pdf" })).unwrap();
    assert!(plotters_dir.join("Office Plotter.plotter.json").is_file(), "saved in the chosen folder");
    assert!(!root.join("settings").join("plotters").exists(), "not in the settings folder");
    // Back to the default: the chosen folder's plotter is no longer listed.
    user_folders::set(Folder::Plotters, "").unwrap();
    let names = cadcraft_engine::cmd::plotters::device_names();
    assert!(!names.iter().any(|n| n == "Office Plotter"), "{names:?}");
    user_folders::set(Folder::Plotters, &plotters_dir.to_string_lossy()).unwrap();
    assert!(cadcraft_engine::cmd::plotters::device_names().iter().any(|n| n == "Office Plotter"));

    // The Plot Style Table Search Path: Save & Close writes the table there.
    let styles_dir = root.join("Styles");
    user_folders::set(Folder::PlotStyles, &styles_dir.to_string_lossy()).unwrap();
    let t = cadcraft_engine::doc::PlotStyleTable::color_dependent("shared.ctb", "Shared", |_| None);
    s.execute("stylesmanager", &json!({ "action": "put", "table": t, "folder": true })).unwrap();
    assert!(styles_dir.join("shared.ctb.json").is_file());
    assert!(cadcraft_engine::doc::plot_style_folder_table("shared.ctb").is_some());
    assert_eq!(cadcraft_engine::cmd::plotstyle_folder::location(), Some(styles_dir.display().to_string()));

    // PLOTSTAMP: the fields the stamp prints.
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let r = s.execute("plotstamp", &json!({})).unwrap();
    assert_eq!((r["drawing"].clone(), r["login"].clone()), (json!(true), json!(false)), "AutoCAD's fields, login name off");
    s.execute("plotstamp", &json!({ "drawing": false, "date": false, "scale": false, "user1": "Job 2041" })).unwrap();
    let text = told(&mut s, json!({ "layout": "Model", "plotStamp": true }))["plotStampText"].as_str().unwrap().to_string();
    assert!(text.contains("Model") && text.contains("Job 2041"), "{text}");
    assert!(!text.contains("UTC") && !text.contains("Scale"), "the fields turned off are left out: {text}");
    s.execute("plotstamp", &json!({ "drawing": false, "layout": false, "device": false, "paper": false, "user1": "" })).unwrap();
    assert!(told(&mut s, json!({ "layout": "Model", "plotStamp": true })).get("plotStampText").is_none(), "nothing to print: no stamp");
    for bad in [json!({ "login": "yes" }), json!({ "colour": true }), json!({ "user2": "two\nlines" })] {
        assert!(s.execute("plotstamp", &bad).is_err(), "{bad}");
    }
    let saved = cadcraft_engine::cmd::plotstamp::profile();
    s.execute("plotstamp", &json!({ "reset": true })).unwrap();
    assert_eq!(cadcraft_engine::cmd::plotstamp::fields(), cadcraft_engine::cmd::plotstamp::StampFields::DEFAULT);
    cadcraft_engine::cmd::plotstamp::restore(&saved);
    assert!(!cadcraft_engine::cmd::plotstamp::fields().layout, "the profile restores them");
    cadcraft_engine::cmd::plotstamp::restore(&json!({ "reset": true }));

    // AUTOSNAP's display bits, APBOX and TRACKPATH: system variables kept in the profile.
    let get = |s: &Session, n: &str| cadcraft_engine::sysvars::get(s, n).unwrap();
    assert_eq!((get(&s, "AUTOSNAP"), get(&s, "APBOX"), get(&s, "TRACKPATH")), (json!(63), json!(0), json!(0)));
    s.execute("setvar", &json!({ "name": "AUTOSNAP", "value": 24 + 1 })).unwrap();
    assert_eq!(s.settings.autosnap_display, 1, "marker only: no tooltip, magnet or tracking tooltip");
    assert!(s.settings.polarmode && s.settings.otrack);
    s.execute("options", &json!({ "APBOX": 1, "TRACKPATH": 3 })).unwrap();
    assert!(s.settings.apbox);
    assert_eq!(s.settings.trackpath, 3);
    let profile = cadcraft_engine::cmd::options::profile(&s);
    assert_eq!((profile["AUTOSNAP"].clone(), profile["APBOX"].clone(), profile["TRACKPATH"].clone()), (json!(25), json!(1), json!(3)));
    let mut fresh = Session::new();
    cadcraft_engine::cmd::options::restore(&mut fresh, &profile);
    assert_eq!((fresh.settings.autosnap_display, fresh.settings.apbox, fresh.settings.trackpath), (1, true, 3));
    for (n, bad) in [("APBOX", json!(2)), ("TRACKPATH", json!(4)), ("TRACKPATH", json!(-1)), ("AUTOSNAP", json!(64))] {
        assert!(s.execute("setvar", &json!({ "name": n, "value": bad })).is_err(), "{n} = {bad}");
    }

    for f in Folder::ALL {
        user_folders::set(f, "").unwrap();
    }
    let _ = std::fs::remove_dir_all(&root);
}
