// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Options ▸ Files and Plot and Publish, the AutoSnap and AutoTrack settings of Options ▸
//! Drafting, and the Plot Stamp dialog: the OPTIONS JSON form, the profile kept across restarts,
//! the tabs as painted, and the AutoSnap marker, tooltip, magnet and aperture box on the canvas.
//! Its own test binary: the folders and plot settings are process-wide.

use cadcraft_engine::Session;
use cadcraft_engine::geom::Vec2;
use cadcraft_ui_egui::{CadApp, Services};
use egui::{Pos2, Rect, Shape, pos2, vec2};
use egui_kittest::Harness;
use serde_json::{Value, json};

fn texts_of(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    fn walk(s: &Shape, out: &mut Vec<String>) {
        match s {
            Shape::Text(t) => out.push(t.galley.text().to_string()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for c in shapes {
        walk(&c.shape, &mut out);
    }
    out
}

fn dialog(app: CadApp) -> Harness<'static, CadApp> {
    let mut h = Harness::builder()
        .with_context_setup(|ctx| {
            cadcraft_ui_egui::framework::install_headless(ctx);
            cadcraft_ui_egui::theme::install_fonts(ctx, "en");
        })
        .with_size(vec2(1600.0, 1100.0))
        .with_accessibility_check(false)
        .build_ui_state(
            |ui, app: &mut CadApp| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            app,
        );
    h.run_steps(6);
    h
}

fn painted(h: &Harness<'static, CadApp>) -> Vec<String> {
    texts_of(&h.output().shapes)
}

/// A full path in this OS's form.
fn abs(name: &str) -> String {
    std::env::temp_dir().join(name).to_string_lossy().to_string()
}

#[test]
#[expect(clippy::cognitive_complexity, reason = "one scenario: the settings are process-wide")]
fn files_and_plot_and_publish_settings() {
    let mut a = CadApp::new(Session::new(), Services::default());
    let (styles, plotters, plot_files, fonts) = (abs("bt-styles"), abs("bt-plotters"), abs("bt-plots"), abs("bt-fonts"));
    let r = a
        .run(
            "options",
            json!({
                "plotStylesFolder": styles, "plottersFolder": plotters, "plotToFileFolder": plot_files,
                "fontFolders": [fonts], "QNEWTEMPLATE": abs("office.dwt"), "FONTALT": "Arial",
                "defaultOutputDevice": "CADCraft PNG", "useLastPlotSettings": false,
            }),
        )
        .unwrap();
    assert_eq!(r["plotStylesFolder"], json!(styles));
    assert_eq!(r["plottersFolder"], json!(plotters));
    assert_eq!(r["plotToFileFolder"], json!(plot_files));
    assert_eq!(r["fontFolders"], json!([fonts]));
    assert_eq!(r["QNEWTEMPLATE"], json!(abs("office.dwt")));
    assert_eq!(r["FONTALT"], json!("Arial"));
    assert_eq!((r["defaultOutputDevice"].clone(), r["useLastPlotSettings"].clone()), (json!("CADCraft PNG"), json!(false)));
    assert_eq!(cadcraft_engine::cmd::plotters::preferred_device().as_deref(), Some("CADCraft PNG"));

    // All or nothing: one bad value and nothing changes.
    for bad in [
        json!({ "plotStylesFolder": "relative/folder", "FONTALT": "Courier" }),
        json!({ "fontFolders": "not a list", "FONTALT": "Courier" }),
        json!({ "useLastPlotSettings": "yes", "FONTALT": "Courier" }),
    ] {
        assert!(a.run("options", bad.clone()).is_err(), "{bad}");
        assert_eq!(cadcraft_engine::fonts::ttf::font_alt(), "Arial", "{bad} changed nothing");
    }

    // The profile keeps them, with the plot stamp fields and the last plot device.
    a.run("plotstamp", json!({ "login": true, "user2": "Phase 2" })).unwrap();
    cadcraft_engine::cmd::plotters::remember_device("CADCraft SVG");
    let profile = a.profile_json();
    a.run("options", json!({ "reset": true })).unwrap();
    let after_reset = a.run("options", json!({})).unwrap();
    for key in ["plotStylesFolder", "plottersFolder", "plotToFileFolder", "QNEWTEMPLATE", "defaultOutputDevice"] {
        assert_eq!(after_reset[key], json!(""), "reset clears {key}");
    }
    assert_eq!(after_reset["fontFolders"], json!([]));
    assert_eq!(after_reset["useLastPlotSettings"], json!(true));
    assert!(!cadcraft_engine::cmd::plotstamp::fields().login, "reset restores the stamp fields");
    cadcraft_engine::cmd::plotters::remember_device("None");
    let mut b = CadApp::new(Session::new(), Services::default());
    b.load_profile(&profile);
    let r = b.run("options", json!({})).unwrap();
    assert_eq!((r["plotStylesFolder"].clone(), r["plotToFileFolder"].clone()), (json!(styles), json!(plot_files)));
    assert_eq!((r["fontFolders"].clone(), r["QNEWTEMPLATE"].clone()), (json!([fonts]), json!(abs("office.dwt"))));
    assert_eq!((r["defaultOutputDevice"].clone(), r["useLastPlotSettings"].clone()), (json!("CADCraft PNG"), json!(false)));
    assert_eq!(r["FONTALT"], json!("Arial"), "FONTALT stays as the host set it (Arial is still set here)");
    assert_eq!(cadcraft_engine::cmd::plotters::last_device().as_deref(), Some("CADCraft SVG"));
    let f = cadcraft_engine::cmd::plotstamp::fields();
    assert!(f.login && f.user2 == "Phase 2");

    // The tabs as painted.
    b.ui.dialog = Some("options:paths".into());
    let h = dialog(b);
    let text = painted(&h);
    for label in [
        "Files",
        "Plot and Publish",
        "Plot Style Table Search Path",
        "Printer Configuration Search Path",
        "Font folders",
        "Default template for QNEW",
    ] {
        assert!(text.iter().any(|t| t == label), "Files tab shows {label}: {text:?}");
    }
    let mut b = h.into_state();
    b.ui.dialog = Some("options:plot".into());
    let h = dialog(b);
    let text = painted(&h);
    for label in [
        "Use as default output device",
        "Use last successful plot settings",
        "Default location for plot to file",
        "Plot Stamp Settings...",
        "CADCraft PNG",
    ] {
        assert!(text.iter().any(|t| t == label), "Plot and Publish shows {label}: {text:?}");
    }
    let mut b = h.into_state();
    b.ui.dialog = Some("options:drafting".into());
    let h = dialog(b);
    let text = painted(&h);
    for label in [
        "AutoSnap Settings",
        "Marker",
        "Magnet",
        "Display AutoSnap tooltip",
        "Display AutoSnap aperture box",
        "Display polar tracking vector",
        "Display full-screen tracking vector",
        "Display AutoTrack tooltip",
    ] {
        assert!(text.iter().any(|t| t == label), "Drafting shows {label}: {text:?}");
    }

    // Typed PLOTSTAMP opens the Plot Stamp dialog; with parameters it changes the fields.
    let mut b = h.into_state();
    b.ui.dialog = None;
    b.cmdline("plotstamp");
    assert!(b.ui.plot_stamp_open);
    let h = dialog(b);
    let text = painted(&h);
    for label in ["Plot Stamp", "Drawing name", "Login name", "User defined fields", "Phase 2"] {
        assert!(text.iter().any(|t| t.contains(label)), "Plot Stamp shows {label}: {text:?}");
    }
    let mut b = h.into_state();
    b.cmdline(r#"plotstamp {"reset": true}"#);
    assert_eq!(cadcraft_engine::cmd::plotstamp::fields(), cadcraft_engine::cmd::plotstamp::StampFields::DEFAULT);
    b.run("options", json!({ "reset": true })).unwrap();
    cadcraft_engine::fonts::ttf::set_font_alt("");
}

/// The canvas at a pointer position, as the snap tests elsewhere paint it.
struct Canvas {
    app: CadApp,
    ctx: egui::Context,
}

impl Canvas {
    fn new() -> Canvas {
        let mut session = Session::new();
        session.new_drawing(true);
        session.execute("view.set", &json!({"center": [100, 100], "height": 400})).unwrap();
        session.settings.gridmode = false;
        session.settings.dynmode = false;
        session.execute("ucsicon", &json!({"on": false})).unwrap();
        session.execute("line", &json!({ "points": [[0, 100], [200, 100]] })).unwrap();
        let mut app = CadApp::new(session, Services::default());
        app.canvas.zoom_pending = false;
        app.ui.show_command_line = false;
        app.ui.show_viewcube = false;
        let ctx = egui::Context::default();
        cadcraft_ui_egui::framework::install_headless(&ctx);
        let mut c = Canvas { app, ctx };
        c.paint(pos2(640.0, 400.0));
        c
    }

    fn screen(&self, p: Vec2) -> Pos2 {
        self.app.canvas.xf.unwrap().to_screen(p)
    }

    fn paint(&mut self, at: Pos2) -> Vec<egui::epaint::ClippedShape> {
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 800.0))),
                events: vec![egui::Event::PointerMoved(at)],
                ..Default::default()
            };
            let mut output = self.ctx.run_ui(input, |ui| {
                self.app.logic(ui.ctx());
                self.app.ui(ui);
            });
            shapes = std::mem::take(&mut output.shapes);
            output.textures_delta.clear();
        }
        shapes
    }
}

/// Short line segments with an end within half a pixel of `c` (crosshair arms start at its
/// centre; the drawing's own line is longer).
fn arms_at(shapes: &[egui::epaint::ClippedShape], c: Pos2) -> usize {
    fn walk(s: &Shape, c: Pos2, n: &mut usize) {
        match s {
            Shape::LineSegment { points: [a, b], stroke }
                if stroke.width == 1.0 && (a.distance(c) < 0.5 || b.distance(c) < 0.5) && (8.0..100.0).contains(&a.distance(*b)) =>
            {
                *n += 1
            }
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, c, n)),
            _ => {}
        }
    }
    let mut n = 0;
    shapes.iter().for_each(|s| walk(&s.shape, c, &mut n));
    n
}

/// Rectangles of side `side` centred on `c`.
fn boxes_at(shapes: &[egui::epaint::ClippedShape], c: Pos2, side: f32) -> usize {
    fn walk(s: &Shape, c: Pos2, side: f32, n: &mut usize) {
        match s {
            Shape::Rect(r) if r.rect.center().distance(c) < 0.5 && (r.rect.width() - side).abs() < 0.5 => *n += 1,
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, c, side, n)),
            _ => {}
        }
    }
    let mut n = 0;
    shapes.iter().for_each(|s| walk(&s.shape, c, side, &mut n));
    n
}

#[test]
fn autosnap_marker_tooltip_magnet_and_aperture_box() {
    let mut c = Canvas::new();
    c.app.cmdline("line");
    let end = c.screen(Vec2::new(200.0, 100.0));
    let near = end + vec2(4.0, -3.0);
    // AutoCAD's defaults: marker, tooltip and magnet. The crosshair jumps to the endpoint.
    let shapes = c.paint(near);
    assert!(c.app.canvas.snap.is_some(), "the endpoint snaps");
    assert!(texts_of(&shapes).iter().any(|t| t == "Endpoint"), "the AutoSnap tooltip");
    assert_eq!(arms_at(&shapes, end), 4, "the magnet puts the crosshair on the snap point");
    // No tooltip (bit 2) and no magnet (bit 4): the crosshair stays at the pointer.
    c.app.run("setvar", json!({ "name": "AUTOSNAP", "value": 63 - 2 - 4 })).unwrap();
    let shapes = c.paint(near);
    assert!(!texts_of(&shapes).iter().any(|t| t == "Endpoint"), "no tooltip");
    assert_eq!(arms_at(&shapes, near), 4, "no magnet: the crosshair is at the pointer");
    assert_eq!(arms_at(&shapes, end), 0);
    // APBOX: the aperture box (APERTURE 10 px each way) around the crosshair.
    assert_eq!(boxes_at(&shapes, near, 20.0), 0);
    c.app.run("options", json!({ "APBOX": 1 })).unwrap();
    let shapes = c.paint(near);
    assert_eq!(boxes_at(&shapes, near, 20.0), 1, "the aperture box");
    c.app.run("options", json!({ "APBOX": 0, "AUTOSNAP": 63 })).unwrap();
    let _: Value = c.app.run("options", json!({})).unwrap();
}

/// A profile saved before AUTOSNAP's display bits could be chosen (version 1, AUTOSNAP 61, found
/// on the laptop after upgrading) keeps its tracking bits and gets AutoCAD's display defaults;
/// a version 2 profile keeps the user's choice.
#[test]
fn old_profiles_get_autosnap_tooltips_back() {
    let mut a = CadApp::new(Session::new(), Services::default());
    a.load_profile(r#"{"version": 1, "sysvars": {"AUTOSNAP": 45}}"#);
    let st = &a.session.settings;
    assert_eq!((st.autosnap_display, st.polarmode, st.otrack), (cadcraft_engine::AUTOSNAP_DISPLAY, true, false));
    let mut b = CadApp::new(Session::new(), Services::default());
    b.load_profile(r#"{"version": 2, "sysvars": {"AUTOSNAP": 25}}"#);
    let st = &b.session.settings;
    assert_eq!((st.autosnap_display, st.polarmode, st.otrack), (1, true, true));
    assert!(b.profile_json().contains(r#""version":2"#));
}
