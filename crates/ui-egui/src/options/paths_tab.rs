// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Options ▸ Files (search paths, fonts, the QNEW template), Options ▸ Plot and Publish (the
//! default output device, Plot to file's folder, plot stamp and plot style settings) and the
//! AutoSnap and AutoTrack settings of Options ▸ Drafting. Like the rest of the dialog they change
//! things only through the OPTIONS JSON form.

use egui::RichText;
use serde_json::{Map, Value, json};

use cadcraft_engine::cmd::plotters;
use cadcraft_engine::user_folders::{self, Folder};

use crate::theme::Tokens;
use crate::{CadApp, Pick};

/// The width of a path field.
const PATH_W: f32 = 200.0;

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).small().color(Tokens::get().text_dim));
}

fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).strong());
}

/// A one-line field applied when it loses focus, with `placeholder` shown while it is empty:
/// the new text, if it changed.
fn path_field(ui: &mut egui::Ui, salt: &str, current: &str, placeholder: &str, label: egui::Id) -> Option<String> {
    let id = egui::Id::unique(("cc_options_path", salt));
    let mut text = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_else(|| current.to_string());
    let r = ui.add(egui::TextEdit::singleline(&mut text).desired_width(PATH_W).hint_text(placeholder)).labelled_by(label);
    if r.changed() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if r.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if text.trim() != current {
            return Some(text.trim().to_string());
        }
    }
    None
}

/// The folder `f` uses by default, for the field's placeholder.
fn default_place(f: Folder) -> String {
    user_folders::default_path(f).map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

/// A folder row: caption, path field, Browse... and Default.
fn folder_row(ui: &mut egui::Ui, f: Folder, caption: &str, changes: &mut Map<String, Value>, browse: &mut Option<(Pick, &'static str)>) {
    let label = ui.label(caption);
    let current = user_folders::get(f);
    ui.horizontal(|ui| {
        let placeholder = match f {
            Folder::PlotToFile => crate::tl!("(where the file dialog last was)").to_string(),
            _ => default_place(f),
        };
        if let Some(p) = path_field(ui, f.key(), &current, &placeholder, label.id) {
            changes.insert(f.key().into(), json!(p));
        }
        if ui.button(crate::tl!("Browse...")).clicked() {
            *browse = Some((Pick::Folder(current.clone()), f.key()));
        }
        if ui.add_enabled(!current.is_empty(), egui::Button::new(crate::tl!("Default"))).clicked() {
            changes.insert(f.key().into(), json!(""));
        }
    });
    ui.end_row();
}

/// Options ▸ Files.
pub(super) fn paths(_app: &CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>, browse: &mut Option<(Pick, &'static str)>) {
    section(ui, crate::tl!("Printer Support File Path"));
    egui::Grid::new("options_paths_printer").num_columns(2).spacing(egui::vec2(12.0, 6.0)).show(ui, |ui| {
        folder_row(ui, Folder::PlotStyles, crate::tl!("Plot Style Table Search Path"), changes, browse);
        folder_row(ui, Folder::Plotters, crate::tl!("Printer Configuration Search Path"), changes, browse);
    });
    hint(
        ui,
        crate::tl!("Plot style tables and plotter configurations are read from and saved to these folders. Empty: the CADCraft settings folder."),
    );
    ui.add_space(6.0);
    section(ui, crate::tl!("Fonts and Templates"));
    egui::Grid::new("options_paths_fonts").num_columns(2).spacing(egui::vec2(12.0, 6.0)).show(ui, |ui| {
        let label = ui.label(crate::tl!("Font folders"));
        let dirs = cadcraft_engine::fonts::ttf::font_dirs();
        let joined = dirs.join("; ");
        ui.horizontal(|ui| {
            if let Some(text) = path_field(ui, "fontFolders", &joined, crate::tl!("(system fonts only)"), label.id) {
                let list: Vec<&str> = text.split(';').map(str::trim).filter(|d| !d.is_empty()).collect();
                changes.insert("fontFolders".into(), json!(list));
            }
            if ui.button(crate::tl!("Add...")).clicked() {
                *browse = Some((Pick::Folder(dirs.last().cloned().unwrap_or_default()), "fontFolders"));
            }
        });
        ui.end_row();

        let label = ui.label(crate::tl!("Alternate font (FONTALT)"));
        let alt = cadcraft_engine::fonts::ttf::font_alt();
        if let Some(text) = path_field(ui, "FONTALT", &alt, crate::tl!("(the built-in stroke font)"), label.id) {
            changes.insert("FONTALT".into(), json!(text));
        }
        ui.end_row();

        let label = ui.label(crate::tl!("Default template for QNEW"));
        let template = cadcraft_engine::cmd::file::qnew_template();
        ui.horizontal(|ui| {
            if let Some(text) = path_field(ui, "QNEWTEMPLATE", &template, crate::tl!("(none)"), label.id) {
                changes.insert("QNEWTEMPLATE".into(), json!(text));
            }
            if ui.button(crate::tl!("Browse...")).clicked() {
                let dir = std::path::Path::new(&template).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
                *browse = Some((Pick::Template(dir), "QNEWTEMPLATE"));
            }
            if ui.add_enabled(!template.is_empty(), egui::Button::new(crate::tl!("None"))).clicked() {
                changes.insert("QNEWTEMPLATE".into(), json!(""));
            }
        });
        ui.end_row();
    });
    hint(ui, crate::tl!("Fonts in the font folders win over installed fonts with the same name. Separate folders with semicolons."));
    hint(ui, crate::tl!("The automatic save folder is on the Open and Save tab."));
}

/// Options ▸ Plot and Publish.
pub(super) fn plot_and_publish(
    _app: &CadApp,
    ui: &mut egui::Ui,
    changes: &mut Map<String, Value>,
    start: &mut Option<&'static str>,
    browse: &mut Option<(Pick, &'static str)>,
) {
    section(ui, crate::tl!("Default plot settings for new plots"));
    let use_last = plotters::use_last_plot_settings();
    let chosen = plotters::default_output_device();
    ui.horizontal(|ui| {
        if ui.radio(!use_last, crate::tl!("Use as default output device")).clicked() && use_last {
            changes.insert("useLastPlotSettings".into(), json!(false));
        }
        let system_default = crate::tl!("The Windows default printer");
        let shown = if chosen.is_empty() { system_default.to_string() } else { chosen.clone() };
        ui.add_enabled_ui(!use_last, |ui| {
            craft_ui::ComboBox::from_id_salt("options_default_device").selected_text(shown).width(260.0).show_ui(ui, |ui| {
                let mut entries = vec![(String::new(), system_default.to_string()), ("None".to_string(), "None".to_string())];
                entries.extend(plotters::device_names().into_iter().map(|n| (n.clone(), n)));
                for (value, label) in entries {
                    if ui.selectable_label(value.eq_ignore_ascii_case(&chosen), label).clicked() && !value.eq_ignore_ascii_case(&chosen) {
                        changes.insert("defaultOutputDevice".into(), json!(value));
                    }
                }
            });
        });
    });
    if ui.radio(use_last, crate::tl!("Use last successful plot settings")).clicked() && !use_last {
        changes.insert("useLastPlotSettings".into(), json!(true));
    }
    hint(ui, crate::tl!("With the first choice the Plot dialog starts on that device; one that is not installed now is skipped."));
    ui.add_space(6.0);
    section(ui, crate::tl!("Plot to file"));
    egui::Grid::new("options_plot_file").num_columns(2).spacing(egui::vec2(12.0, 6.0)).show(ui, |ui| {
        folder_row(ui, Folder::PlotToFile, crate::tl!("Default location for plot to file"), changes, browse);
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(crate::tl!("Plot Stamp Settings...")).clicked() {
            crate::plotstamp_dlg::request(ui.ctx());
        }
        if ui.button(crate::tl!("Plot Style Table Settings...")).clicked() {
            *start = Some("stylesmanager");
        }
    });
}

/// Options ▸ Drafting: AutoSnap (AUTOSNAP bits 1, 2, 4 and APBOX) and AutoTrack (TRACKPATH and
/// AUTOSNAP bit 32).
pub(super) fn autosnap(app: &CadApp, ui: &mut egui::Ui, changes: &mut Map<String, Value>) {
    let st = &app.session.settings;
    let bits = u32::from(st.autosnap_display) + 8 * u32::from(st.polarmode) + 16 * u32::from(st.otrack);
    let mut new_bits = bits;
    let mut apbox = st.apbox;
    let mut trackpath = st.trackpath;
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        section(ui, crate::tl!("AutoSnap Settings"));
        for (bit, label) in [(1, crate::tl!("Marker")), (4, crate::tl!("Magnet")), (2, crate::tl!("Display AutoSnap tooltip"))] {
            let mut on = new_bits & bit != 0;
            if ui.checkbox(&mut on, label).changed() {
                new_bits ^= bit;
            }
        }
        ui.checkbox(&mut apbox, crate::tl!("Display AutoSnap aperture box"));
        let ui = &mut cols[1];
        section(ui, crate::tl!("AutoTrack Settings"));
        let mut polar = trackpath & 2 == 0;
        if ui.checkbox(&mut polar, crate::tl!("Display polar tracking vector")).changed() {
            trackpath ^= 2;
        }
        let mut full = trackpath & 1 == 0;
        if ui.checkbox(&mut full, crate::tl!("Display full-screen tracking vector")).changed() {
            trackpath ^= 1;
        }
        let mut tip = new_bits & 32 != 0;
        if ui.checkbox(&mut tip, crate::tl!("Display AutoTrack tooltip")).changed() {
            new_bits ^= 32;
        }
    });
    if new_bits != bits {
        changes.insert("AUTOSNAP".into(), json!(new_bits));
    }
    if apbox != st.apbox {
        changes.insert("APBOX".into(), json!(i32::from(apbox)));
    }
    if trackpath != st.trackpath {
        changes.insert("TRACKPATH".into(), json!(trackpath));
    }
}

/// Show the folder or file dialog a Browse... button asked for, then set `key` to the answer.
pub(super) fn browse(app: &mut CadApp, pick: Pick, key: &'static str) {
    let shown = app.pick_then_open(pick, move |app, path| {
        let value = if key == "fontFolders" {
            let mut dirs = cadcraft_engine::fonts::ttf::font_dirs();
            dirs.push(path);
            json!(dirs)
        } else {
            json!(path)
        };
        app.run("options", json!({ key: value }))
    });
    if shown.is_none() {
        app.set_status(crate::tl!("There is no folder dialog here: type the path instead.").to_string());
    }
}
