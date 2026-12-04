// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! System printers (Windows printers and plotters) as Plot devices: listed after the built-in
//! devices, their driver papers in Page Setup, and PLOT sending the sheet to the printer with
//! copies instead of writing a file. Its own test binary: it installs a fake printer system.

use std::sync::Mutex;

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io};
use cadcraft_engine::cmd::plotters::{self, PrintJob, SystemPrinters};
use cadcraft_engine::doc::{DevicePaper, PlotterConfig};
use serde_json::{Value, json};

static JOBS: Mutex<Vec<Value>> = Mutex::new(Vec::new());

struct Fake;

impl SystemPrinters for Fake {
    fn printers(&self) -> Vec<PlotterConfig> {
        let paper = |n: &str, w: f64, h: f64| DevicePaper { name: n.into(), width: w, height: h, margins: [6.35; 4] };
        vec![
            PlotterConfig {
                name: "Office HP".into(),
                description: "Windows printer".into(),
                resolution: 600,
                default_paper: "Letter".into(),
                papers: vec![paper("Letter", 215.9, 279.4), paper("Tabloid", 279.4, 431.8)],
                ..Default::default()
            },
            PlotterConfig {
                name: "DesignJet T650".into(),
                papers: vec![paper("ARCH D (24 x 36 in)", 609.6, 914.4)],
                default_paper: "ARCH D (24 x 36 in)".into(),
                ..Default::default()
            },
            // A printer named like a built-in device is not listed twice.
            PlotterConfig { name: "CADCraft PDF".into(), ..Default::default() },
        ]
    }
    fn properties(&self, printer: &str) -> Result<bool, String> {
        Ok(printer == "Office HP")
    }
    fn default_printer(&self) -> Option<String> {
        Some("office hp".into())
    }
    fn print(&self, job: &PrintJob) -> Result<Value, String> {
        let j = json!({ "printer": job.printer, "space": job.space.tab_name(), "copies": job.copies, "title": job.title, "options": job.options });
        JOBS.lock().unwrap().push(j.clone());
        Ok(j)
    }
}

fn file_plot(_: &cadcraft_engine::doc::Drawing, _: &cadcraft_engine::doc::Space, opts: &Value) -> Result<Vec<u8>, String> {
    Ok(opts.to_string().into_bytes())
}

#[test]
#[expect(clippy::cognitive_complexity, reason = "one scenario: the fake printer system is installed once per binary")]
fn printers_are_devices_and_plot_prints() {
    set_io(IoHooks { read: |_, _| Err("no reader".into()), write: |_, _| Err("no writer".into()), plot: Some(file_plot) });
    plotters::set_system_printers(Box::new(Fake));
    let names = plotters::device_names();
    let pos = |n: &str| names.iter().position(|x| x == n);
    assert!(pos("CADCraft PDF") < pos("DesignJet T650") && pos("DesignJet T650") < pos("Office HP"), "{names:?}");
    assert_eq!(names.iter().filter(|n| n.as_str() == "CADCraft PDF").count(), 1);
    assert!(plotters::is_system_printer("office hp"));
    assert!(!plotters::is_system_printer("CADCraft PDF"));
    let dev = plotters::find_device("Office HP").unwrap();
    assert!(dev.system && dev.papers.len() == 2);

    let mut s = Session::new();
    s.execute("line", &json!({ "points": [[0, 0], [100, 50]] })).unwrap();
    // Page Setup takes the printer's paper.
    let r = s.execute("pagesetup", &json!({ "layout": "Layout1", "device": "Office HP", "paper": "Tabloid" })).unwrap();
    assert_eq!(r["page"]["paper"], "Tabloid");

    // PLOT to the printer: no file, two copies on the chosen paper.
    let r = s.execute("plot", &json!({ "layout": "Model", "device": "Office HP", "paper": "Letter", "copies": 2 })).unwrap();
    assert_eq!((r["printed"].clone(), r["printer"].clone(), r["copies"].clone()), (json!(true), json!("Office HP"), json!(2)));
    assert!(r.get("data").is_none() && r.get("path").is_none());
    let job = JOBS.lock().unwrap().last().unwrap().clone();
    assert_eq!(job["options"]["printerPaper"], "Letter");
    assert_eq!(job["options"]["output"], "png");
    assert_eq!(job["options"]["width"], 215.9);
    assert_eq!(job["copies"], 2);
    assert!(job["title"].as_str().unwrap().ends_with("- Model"), "{job}");

    // A layout prints on its page setup's paper; several layouts are one job each.
    s.execute("layout", &json!({ "action": "new", "name": "Sheet2" })).ok();
    let before = JOBS.lock().unwrap().len();
    let r = s.execute("plot", &json!({ "layouts": ["Layout1"], "device": "Office HP" })).unwrap();
    assert_eq!(r["pages"], 1);
    let job = JOBS.lock().unwrap().last().unwrap().clone();
    assert_eq!(job["options"]["printerPaper"], "Tabloid", "{job}");
    assert_eq!(JOBS.lock().unwrap().len(), before + 1);

    // Plot to file with a printer writes the image instead.
    let before = JOBS.lock().unwrap().len();
    let path = std::env::temp_dir().join(format!("cadcraft-print-{}.png", std::process::id()));
    let r = s.execute("plot", &json!({ "layout": "Model", "device": "Office HP", "path": path.to_string_lossy() })).unwrap();
    assert_eq!(r["format"], "png");
    assert_eq!(JOBS.lock().unwrap().len(), before, "nothing printed");
    let _ = std::fs::remove_file(&path);
    // EXPORTPDF never prints.
    let r = s.execute("exportpdf", &json!({ "layout": "Model", "device": "Office HP" })).unwrap();
    assert!(r.get("printed").is_none());

    for bad in [json!(0), json!(1000), json!("two")] {
        assert!(s.execute("plot", &json!({ "layout": "Model", "device": "Office HP", "copies": bad })).is_err(), "{bad}");
    }
    assert!(s.execute("plot", &json!({ "layout": "Model", "device": "Office HP", "paper": "A0" })).is_err(), "not a paper of that printer");
    assert_eq!(plotters::system_printers().unwrap().properties("Office HP"), Ok(true));

    // Like AutoCAD, a new plot starts on the Windows default printer, then on the last device used.
    assert_eq!(plotters::preferred_device().as_deref(), Some("Office HP"));
    plotters::remember_device("DesignJet T650");
    assert_eq!(plotters::preferred_device().as_deref(), Some("DesignJet T650"));
    plotters::remember_device("Gone Printer");
    assert_eq!(plotters::preferred_device().as_deref(), Some("Office HP"), "a device that's gone falls back to the default");
    plotters::remember_device("None");
    assert_eq!(plotters::preferred_device().as_deref(), Some("Office HP"));

    // Options ▸ Plot and Publish: "Use as default output device" instead of the last device.
    plotters::remember_device("DesignJet T650");
    plotters::set_use_last_plot_settings(false);
    assert_eq!(plotters::preferred_device().as_deref(), Some("Office HP"), "no default device chosen: the Windows default");
    plotters::set_default_output_device("cadcraft png");
    assert_eq!(plotters::preferred_device().as_deref(), Some("CADCraft PNG"));
    plotters::set_default_output_device("Not Installed");
    assert_eq!(plotters::preferred_device().as_deref(), Some("Office HP"), "a device that is not installed is skipped");
    plotters::set_default_output_device("None");
    assert_eq!(plotters::preferred_device(), None, "None: the dialog stays on None");
    plotters::set_use_last_plot_settings(true);
    assert_eq!(plotters::preferred_device().as_deref(), Some("DesignJet T650"), "the last device again");
    plotters::set_default_output_device("");

    // Windows printers are changed and removed in Windows, not with PLOTTERMANAGER.
    let r = s.execute("plottermanager", &json!({ "action": "get", "name": "Office HP" })).unwrap();
    assert_eq!(r["name"], "Office HP");
    let list = s.execute("plottermanager", &json!({ "action": "list" })).unwrap();
    let office = list["devices"].as_array().unwrap().iter().find(|d| d["name"] == "Office HP").unwrap().clone();
    assert_eq!((office["system"].clone(), office["builtin"].clone()), (json!(true), json!(false)));
    for action in ["set", "delete"] {
        let e = s.execute("plottermanager", &json!({ "action": action, "name": "Office HP", "resolution": 300 })).unwrap_err();
        assert!(e.to_string().contains("Windows printer"), "{action}: {e}");
    }
}
