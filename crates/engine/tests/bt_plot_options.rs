// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! AutoCAD's Plot options (plot stamp, plot with plot styles, paperspace last, hide paperspace
//! objects, upside-down) through PAGESETUP and PLOT. Its own test binary: it installs a plotter
//! that echoes what it is told.

use cadcraft_engine::Session;
use serde_json::{Value, json};

/// AutoCAD's Plot options in PAGESETUP and PLOT: the plotter is told the plot stamp's text and
/// the options; bad values are refused.
#[test]
fn plot_options_in_pagesetup_and_plot() {
    use cadcraft_engine::cmd::file::{IoHooks, base64_decode, set_io};
    fn echo(_: &cadcraft_engine::doc::Drawing, _: &cadcraft_engine::doc::Space, o: &Value) -> Result<Vec<u8>, String> {
        Ok(o.to_string().into_bytes())
    }
    set_io(IoHooks { read: |_, _| Err("no reader".into()), write: |_, _| Err("no writer".into()), plot: Some(echo) });
    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [10, 0]] })).unwrap();
    let r = s
        .execute(
            "pagesetup",
            &json!({ "layout": "Layout1", "plotWithPlotStyles": false, "plotPaperspaceLast": false, "hidePaperspaceObjects": true, "upsideDown": true, "plotStamp": true }),
        )
        .unwrap();
    let pg = &r["page"];
    assert_eq!(
        (
            pg["plotWithPlotStyles"].clone(),
            pg["plotPaperspaceLast"].clone(),
            pg["hidePaperspaceObjects"].clone(),
            pg["upsideDown"].clone(),
            pg["plotStamp"].clone()
        ),
        (json!(false), json!(false), json!(true), json!(true), json!(true))
    );
    assert!(s.execute("pagesetup", &json!({ "layout": "Layout1", "upsideDown": "yes" })).is_err());
    // The layout's plot stamp is on: the plotter gets its text.
    let told = |s: &mut Session, p: Value| -> Value {
        let r = s.execute("plot", &p).unwrap();
        serde_json::from_slice(&base64_decode(r["data"].as_str().unwrap()).unwrap()).unwrap()
    };
    let o = told(&mut s, json!({ "layout": "Layout1" }));
    let text = o["plotStampText"].as_str().unwrap();
    assert!(text.contains("Layout1") && text.contains("UTC") && text.contains("Scale"), "{text}");
    // A model plot stamps only when asked.
    assert!(told(&mut s, json!({ "layout": "Model" })).get("plotStampText").is_none());
    let o = told(&mut s, json!({ "layout": "Model", "plotStamp": true, "upsideDown": true }));
    assert!(o["plotStampText"].as_str().unwrap().contains("Model"));
    assert_eq!(o["upsideDown"], true);
    // A device and paper given to the plot are named in the stamp (found on the laptop test).
    let o = told(&mut s, json!({ "layout": "Model", "device": "CADCraft PNG", "paper": "Letter", "plotStamp": true }));
    let text = o["plotStampText"].as_str().unwrap();
    assert!(text.contains("CADCraft PNG") && text.contains("ANSI A"), "{text}");
    assert!(s.execute("plot", &json!({ "layout": "Model", "plotStamp": 1 })).is_err());
}
