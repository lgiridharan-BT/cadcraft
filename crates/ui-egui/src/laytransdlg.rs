// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Layer Translator dialog (LAYTRANS, Format ▸ Layer Tools ▸ Layer Translator...), like
//! AutoCAD's: the drawing's layers on the left, a standards drawing's layers (Load...) or a new
//! layer on the right; Map and Map Same build the mappings; Translate runs one LAYTRANS call (one
//! undo step) with the chosen settings.

use std::collections::BTreeSet;

use egui::RichText;
use serde_json::{Value, json};

use crate::theme::Tokens;
use crate::{CadApp, Pick};

/// The dialog's name in `app.ui.dialog`.
pub const DIALOG: &str = "laytrans";

/// Open the dialog for a typed or menu LAYTRANS; `None` for another command or a JSON call.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != DIALOG || !params.is_null() {
        return None;
    }
    app.ui.dialog = Some(DIALOG.into());
    Some(Ok(Value::Null))
}

#[derive(Clone, Debug)]
struct State {
    standard: String,
    standard_layers: Vec<String>,
    from: BTreeSet<String>,
    to: Option<String>,
    new_name: String,
    mappings: Vec<(String, String)>,
    picked_mapping: Option<usize>,
    force_color: bool,
    force_linetype: bool,
    blocks: bool,
    purge: bool,
    message: Option<(String, bool)>,
}

impl Default for State {
    fn default() -> Self {
        State {
            standard: String::new(),
            standard_layers: Vec::new(),
            from: BTreeSet::new(),
            to: None,
            new_name: String::new(),
            mappings: Vec::new(),
            picked_mapping: None,
            force_color: false,
            force_linetype: false,
            blocks: true,
            purge: true,
            message: None,
        }
    }
}

fn state_id() -> egui::Id {
    egui::Id::unique("cc_layer_translator")
}

/// Load the standards drawing at `path` into the dialog's state (Load... and scripts).
pub fn load_standard(app: &mut CadApp, ctx: &egui::Context, path: &str) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    match app.run("laytrans.layers", json!({ "standard": path })) {
        Ok(r) => {
            st.standard = path.to_string();
            st.standard_layers =
                r["layers"].as_array().map(|a| a.iter().filter_map(|l| l["name"].as_str().map(str::to_string)).collect()).unwrap_or_default();
            st.message = Some((format!("{} {}", st.standard_layers.len(), crate::tl!("layers loaded.")), false));
        }
        Err(e) => st.message = Some((e, true)),
    }
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
}

fn list(ui: &mut egui::Ui, id: &str, items: &[String], picked: &dyn Fn(&str) -> bool, mut on_click: impl FnMut(&str)) {
    egui::Frame::NONE.stroke(egui::Stroke::new(1.0, Tokens::get().border)).inner_margin(4.0).show(ui, |ui| {
        egui::ScrollArea::vertical().id_salt(id).max_height(200.0).min_scrolled_height(200.0).show(ui, |ui| {
            ui.set_width(230.0);
            ui.set_min_height(200.0);
            for n in items {
                if ui.selectable_label(picked(n), n).clicked() {
                    on_click(n);
                }
            }
        });
    });
}

/// Show the Layer Translator.
pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    let mapped: BTreeSet<String> = st.mappings.iter().map(|(f, _)| f.to_ascii_lowercase()).collect();
    let drawing_layers: Vec<String> = app
        .session
        .doc()
        .map(|d| d.layers.iter().map(|l| l.name.clone()).filter(|n| !n.contains('|') && !mapped.contains(&n.to_ascii_lowercase())).collect())
        .unwrap_or_default();
    let mut browse = false;
    let mut translate = false;
    let mut close = false;
    egui::Window::new(crate::tl!("Layer Translator"))
        .id(egui::Id::unique("cc_layer_translator_window"))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            let t = Tokens::get();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(crate::tl!("Translate From")).strong());
                    let from = st.from.clone();
                    list(ui, "cc_laytrans_from", &drawing_layers, &|n| from.contains(n), |n| {
                        if !st.from.remove(n) {
                            st.from.insert(n.to_string());
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button(crate::tl!("Select All")).clicked() {
                            st.from = drawing_layers.iter().cloned().collect();
                        }
                        if ui.button(crate::tl!("Clear")).clicked() {
                            st.from.clear();
                        }
                    });
                });
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.add_space(90.0);
                    let can_map = !st.from.is_empty() && (st.to.is_some() || !st.new_name.trim().is_empty());
                    if ui
                        .add_enabled(can_map, egui::Button::new(crate::tl!("Map")))
                        .on_hover_text(crate::tl!("Map the layers picked on the left to the layer picked on the right"))
                        .clicked()
                    {
                        let to = st.to.clone().unwrap_or_else(|| st.new_name.trim().to_string());
                        for f in std::mem::take(&mut st.from) {
                            st.mappings.push((f, to.clone()));
                        }
                        st.message = None;
                    }
                    let same: Vec<String> =
                        drawing_layers.iter().filter(|n| st.standard_layers.iter().any(|s| s.eq_ignore_ascii_case(n))).cloned().collect();
                    if ui
                        .add_enabled(!same.is_empty(), egui::Button::new(crate::tl!("Map Same")))
                        .on_hover_text(crate::tl!("Map every layer to the standard's layer of the same name"))
                        .clicked()
                    {
                        for n in same {
                            let to = st.standard_layers.iter().find(|s| s.eq_ignore_ascii_case(&n)).cloned().unwrap_or_else(|| n.clone());
                            st.from.remove(&n);
                            st.mappings.push((n, to));
                        }
                    }
                });
                ui.add_space(8.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(crate::tl!("Translate To")).strong());
                    let to = st.to.clone();
                    let layers = st.standard_layers.clone();
                    list(ui, "cc_laytrans_to", &layers, &|n| to.as_deref() == Some(n), |n| {
                        st.to = if st.to.as_deref() == Some(n) { None } else { Some(n.to_string()) };
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .button(crate::tl!("Load..."))
                            .on_hover_text(crate::tl!("Load the layers of a standards drawing (DWG, DWT, DWS or DXF)"))
                            .clicked()
                        {
                            browse = true;
                        }
                        let l = ui.label(crate::tl!("New:"));
                        if ui
                            .add(egui::TextEdit::singleline(&mut st.new_name).desired_width(120.0).hint_text(crate::tl!("layer name")))
                            .labelled_by(l.id)
                            .changed()
                        {
                            st.to = None;
                        }
                    });
                });
            });
            if !st.standard.is_empty() {
                ui.label(RichText::new(format!("{} {}", crate::tl!("Standard:"), st.standard)).small().color(t.text_dim));
            }
            ui.separator();
            ui.label(RichText::new(crate::tl!("Layer Translation Mappings")).strong());
            egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.border)).inner_margin(4.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("cc_laytrans_maps").max_height(120.0).min_scrolled_height(120.0).show(ui, |ui| {
                    ui.set_width(560.0);
                    if st.mappings.is_empty() {
                        ui.label(RichText::new(crate::tl!("No mappings yet: pick layers on both sides and click Map.")).color(t.text_dim));
                    }
                    for (i, (f, to)) in st.mappings.clone().iter().enumerate() {
                        if ui.selectable_label(st.picked_mapping == Some(i), format!("{f}  →  {to}")).clicked() {
                            st.picked_mapping = Some(i);
                        }
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(st.picked_mapping.is_some(), egui::Button::new(crate::tl!("Remove"))).clicked()
                    && let Some(i) = st.picked_mapping.take()
                    && i < st.mappings.len()
                {
                    st.mappings.remove(i);
                }
            });
            ui.separator();
            ui.label(RichText::new(crate::tl!("Settings")).strong());
            egui::Grid::new("cc_laytrans_settings").num_columns(2).show(ui, |ui| {
                ui.checkbox(&mut st.force_color, crate::tl!("Force object color to BYLAYER"));
                ui.checkbox(&mut st.blocks, crate::tl!("Translate objects in blocks"));
                ui.end_row();
                ui.checkbox(&mut st.force_linetype, crate::tl!("Force object linetype to BYLAYER"));
                ui.checkbox(&mut st.purge, crate::tl!("Purge layers after translation"));
                ui.end_row();
            });
            if let Some((m, error)) = &st.message {
                ui.colored_label(if *error { t.warn } else { t.text_dim }, m);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.add_enabled(!st.mappings.is_empty(), egui::Button::new(crate::tl!("Translate"))).clicked() {
                    translate = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl!("Close")).clicked() {
                        close = true;
                    }
                });
            });
        });
    if translate {
        let map: Vec<Value> = st.mappings.iter().map(|(f, t)| json!({ "from": f, "to": t })).collect();
        let mut p = json!({ "map": map, "purge": st.purge, "forceColor": st.force_color, "forceLinetype": st.force_linetype, "blocks": st.blocks });
        if !st.standard.is_empty() {
            p["standard"] = json!(st.standard);
        }
        match app.run("laytrans", p) {
            Ok(r) => {
                st.message = Some((r["message"].as_str().unwrap_or_default().to_string(), false));
                st.mappings.clear();
                st.picked_mapping = None;
            }
            Err(e) => st.message = Some((e, true)),
        }
    }
    if close {
        *open = false;
    }
    if *open {
        ctx.data_mut(|d| d.insert_temp(state_id(), st.clone()));
    } else {
        ctx.data_mut(|d| d.remove::<State>(state_id()));
    }
    if browse {
        let dir = std::path::Path::new(&st.standard).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let ctx = ctx.clone();
        let shown = app.pick_then_open(Pick::Template(dir), move |app, path| {
            load_standard(app, &ctx, &path);
            Ok(Value::Null)
        });
        if shown.is_none() {
            app.set_status(crate::tl!("There is no file dialog here: use the LAYTRANS JSON form with `standard`.").to_string());
        }
    }
}
