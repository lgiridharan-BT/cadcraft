// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! DesignCenter (ADCENTER, Tools ▸ DesignCenter, Ctrl+2 in AutoCAD): browse another drawing's
//! blocks, layers, linetypes and styles and copy them into this drawing. Open... (or a typed
//! path and Load) reads the drawing; the categories on the left list its content, with the names
//! this drawing already has dimmed; Add to Drawing copies the picked names (one undo step), and
//! Insert copies a block when needed and starts INSERT with it.

use std::collections::BTreeSet;

use cadcraft_engine::Input;
use egui::RichText;
use serde_json::{Value, json};

use crate::theme::Tokens;
use crate::{CadApp, Pick};

/// The command that opens the window.
pub const COMMAND: &str = "adcenter";

/// Open the window for a typed or menu ADCENTER; `None` for another command or a JSON call.
/// DesignCenter is a palette, as in AutoCAD: it stays open beside the dialogs.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if cadcraft_engine::cmd::resolve_alias(id) != COMMAND || !params.is_null() {
        return None;
    }
    app.designcenter_open = true;
    Some(Ok(Value::Null))
}

/// Show DesignCenter while it is open.
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    if !app.designcenter_open {
        return;
    }
    let mut open = true;
    dialog(app, ctx, &mut open);
    if !open {
        app.designcenter_open = false;
    }
}

/// One listed name: (name, already in this drawing, description).
type Entry = (String, bool, String);

#[derive(Clone, Debug, Default)]
struct State {
    path: String,
    loaded: String,
    /// The listing per kind, in [`KINDS`] order.
    content: Vec<(String, Vec<Entry>)>,
    kind: usize,
    picked: BTreeSet<String>,
    message: Option<(String, bool)>,
}

fn state_id() -> egui::Id {
    egui::Id::unique("cc_designcenter")
}

/// The kinds ADCENTER lists (its JSON keys), in DesignCenter's order, with their labels.
const KINDS: [(&str, &str); 8] = [
    ("blocks", "Blocks"),
    ("dimStyles", "Dimstyles"),
    ("layers", "Layers"),
    ("linetypes", "Linetypes"),
    ("mleaderStyles", "Multileaderstyles"),
    ("mlineStyles", "Multilinestyles"),
    ("tableStyles", "Tablestyles"),
    ("textStyles", "Textstyles"),
];

fn kinds() -> &'static [(&'static str, &'static str)] {
    &KINDS
}

fn reload(app: &mut CadApp, st: &mut State, path: &str) {
    match app.run("adcenter", json!({ "path": path })) {
        Ok(r) => {
            st.loaded = path.to_string();
            st.path = path.to_string();
            st.content = kinds()
                .iter()
                .map(|(k, _)| {
                    let list = r[*k]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|e| {
                                    let n = e["name"].as_str()?;
                                    Some((
                                        n.to_string(),
                                        e["exists"].as_bool().unwrap_or(false),
                                        e["description"].as_str().unwrap_or_default().to_string(),
                                    ))
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    (k.to_string(), list)
                })
                .collect();
            st.picked.retain(|n| st.content.get(st.kind).is_some_and(|(_, l)| l.iter().any(|(m, ..)| m == n)));
            st.message = None;
        }
        Err(e) => st.message = Some((e, true)),
    }
}

/// Read the drawing at `path` into the window (Open... and scripts).
pub fn load(app: &mut CadApp, ctx: &egui::Context, path: &str) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    st.picked.clear();
    reload(app, &mut st, path);
    ctx.data_mut(|d| d.insert_temp(state_id(), st));
}

/// Copy the picked names; `true` when nothing failed.
fn add(app: &mut CadApp, st: &mut State, names: Vec<String>) -> bool {
    let Some((kind, _)) = st.content.get(st.kind).cloned() else { return false };
    // A running command ends first: it would take the copy into its own undo step.
    if app.session.current_prompt().is_some() {
        app.session.cancel();
    }
    let ok = match app.run("adcenter.add", json!({ "path": st.loaded, "kind": kind, "names": names })) {
        Ok(r) => {
            let added = r["added"].as_array().map_or(0, Vec::len);
            let skipped = r["skipped"].as_array().map_or(0, Vec::len);
            let mut m = format!("{} {added}", crate::tl!("Added:"));
            if skipped > 0 {
                m.push_str(&format!("  ·  {} {skipped}", crate::tl!("already in the drawing:")));
            }
            st.message = Some((m, false));
            true
        }
        Err(e) => {
            st.message = Some((e, true));
            false
        }
    };
    let path = st.loaded.clone();
    let msg = st.message.clone();
    reload(app, st, &path);
    st.message = msg;
    ok
}

/// Draw the DesignCenter window; `open` turns false when it is closed.
fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    let mut browse = false;
    let mut load_typed = false;
    let mut add_now = false;
    let mut insert_now = None;
    let mut close = false;
    let mut to_palette = false;
    egui::Window::new(crate::tl!("DesignCenter")).id(egui::Id::unique("cc_designcenter_window")).open(open).collapsible(true).resizable(false).show(
        ctx,
        |ui| {
            let t = Tokens::get();
            ui.horizontal(|ui| {
                let l = ui.label(crate::tl!("Drawing:"));
                let r = ui
                    .add(egui::TextEdit::singleline(&mut st.path).desired_width(360.0).hint_text(crate::tl!("path to a DWG or DXF file")))
                    .labelled_by(l.id);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    load_typed = true;
                }
                if ui.add_enabled(!st.path.trim().is_empty(), egui::Button::new(crate::tl!("Load"))).clicked() {
                    load_typed = true;
                }
                if ui.button(crate::tl!("Open...")).on_hover_text(crate::tl!("Browse for a drawing (DWG, DWT, DWS or DXF)")).clicked() {
                    browse = true;
                }
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                // The categories.
                egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.border)).inner_margin(4.0).show(ui, |ui| {
                    ui.set_width(170.0);
                    ui.set_min_height(260.0);
                    ui.vertical(|ui| {
                        for (i, (_, label)) in kinds().iter().enumerate() {
                            let n = st.content.get(i).map_or(0, |(_, l)| l.len());
                            let text =
                                if st.loaded.is_empty() { crate::i18n::t(label).to_string() } else { format!("{}  ({n})", crate::i18n::t(label)) };
                            if ui.selectable_label(st.kind == i, text).clicked() && st.kind != i {
                                st.kind = i;
                                st.picked.clear();
                            }
                        }
                    });
                });
                // The names.
                egui::Frame::NONE.stroke(egui::Stroke::new(1.0, t.border)).inner_margin(4.0).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("cc_designcenter_names").max_height(260.0).min_scrolled_height(260.0).show(ui, |ui| {
                        ui.set_width(300.0);
                        ui.set_min_height(260.0);
                        let list = st.content.get(st.kind).map(|(_, l)| l.clone()).unwrap_or_default();
                        if st.loaded.is_empty() {
                            ui.label(RichText::new(crate::tl!("Open a drawing to see its content.")).color(t.text_dim));
                        } else if list.is_empty() {
                            ui.label(RichText::new(crate::tl!("None")).color(t.text_dim));
                        }
                        for (n, here, desc) in &list {
                            let mut text = RichText::new(n.as_str());
                            if *here {
                                text = text.color(t.text_dim);
                            }
                            let mut r = ui.selectable_label(st.picked.contains(n), text);
                            if *here {
                                r = r.on_hover_text(crate::tl!("Already in this drawing"));
                            } else if !desc.is_empty() {
                                r = r.on_hover_text(desc.as_str());
                            }
                            if r.clicked() {
                                let multi = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                                if !multi {
                                    let only = st.picked.len() == 1 && st.picked.contains(n);
                                    st.picked.clear();
                                    if !only {
                                        st.picked.insert(n.clone());
                                    }
                                } else if !st.picked.remove(n) {
                                    st.picked.insert(n.clone());
                                }
                            }
                            if r.double_clicked() && kinds().get(st.kind).is_some_and(|(k, _)| *k == "blocks") {
                                insert_now = Some(n.clone());
                            }
                        }
                    });
                });
            });
            if !st.loaded.is_empty() {
                ui.label(RichText::new(format!("{} {}", crate::tl!("Source:"), st.loaded)).small().color(t.text_dim));
            }
            if let Some((m, error)) = &st.message {
                ui.colored_label(if *error { t.warn } else { t.text_dim }, m);
            }
            ui.separator();
            ui.horizontal(|ui| {
                let can = !st.picked.is_empty() && app.session.doc().is_ok();
                if ui
                    .add_enabled(can, egui::Button::new(crate::tl!("Add to Drawing")))
                    .on_hover_text(crate::tl!("Copy the picked definitions into this drawing (names it has keep its own)"))
                    .clicked()
                {
                    add_now = true;
                }
                let blocks = kinds().get(st.kind).is_some_and(|(k, _)| *k == "blocks");
                if blocks
                    && ui
                        .add_enabled(can && st.picked.len() == 1, egui::Button::new(crate::tl!("Insert")))
                        .on_hover_text(crate::tl!("Insert the picked block, copying it in first if needed"))
                        .clicked()
                {
                    insert_now = st.picked.iter().next().cloned();
                }
                if blocks
                    && ui
                        .add_enabled(!st.picked.is_empty(), egui::Button::new(crate::tl!("Add to Tool Palette")))
                        .on_hover_text(crate::tl!("Add the picked blocks as tools on the current tool palette"))
                        .clicked()
                {
                    to_palette = true;
                }
                if ui.add_enabled(!st.loaded.is_empty(), egui::Button::new(crate::tl!("Select All"))).clicked()
                    && let Some((_, l)) = st.content.get(st.kind)
                {
                    st.picked = l.iter().map(|(n, ..)| n.clone()).collect();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl!("Close")).clicked() {
                        close = true;
                    }
                });
            });
        },
    );
    if load_typed {
        let p = st.path.trim().to_string();
        st.picked.clear();
        reload(app, &mut st, &p);
    }
    if add_now {
        let names: Vec<String> = st.picked.iter().cloned().collect();
        if add(app, &mut st, names) {
            st.picked.clear();
        }
    }
    if let Some(name) = insert_now {
        let here = app.session.doc().ok().is_some_and(|d| d.block(&name).is_some());
        if (here || add(app, &mut st, vec![name.clone()])) && start_insert(app, &name) {
            st.message = Some((crate::tl!("Pick the insertion point in the drawing.").to_string(), false));
        }
    }
    if to_palette {
        let tp = &mut app.tool_palettes;
        let palette = tp.palettes.get(tp.tab).map(|p| p.name.clone()).unwrap_or_else(|| "Blocks".into());
        let mut n = 0;
        for name in &st.picked {
            match tp.add(&palette, crate::toolpalettes::Tool::Block { name: name.clone(), source: st.loaded.clone() }) {
                Ok(_) => n += 1,
                Err(e) => st.message = Some((e, true)),
            }
        }
        tp.open = true;
        if n > 0 {
            st.message = Some((format!("{} {n}  →  {palette}", crate::tl!("Tools added:")), false));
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
        let dir = std::path::Path::new(&st.loaded).parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        let ctx = ctx.clone();
        let shown = app.pick_then_open(Pick::Template(dir), move |app, path| {
            load(app, &ctx, &path);
            Ok(Value::Null)
        });
        if shown.is_none() {
            app.set_status(crate::tl!("There is no file dialog here: type the drawing's path and click Load.").to_string());
        }
    }
}

/// Start INSERT with block `name`, leaving the insertion point to the drawing.
pub(crate) fn start_insert(app: &mut CadApp, name: &str) -> bool {
    if app.session.current_prompt().is_some() {
        app.session.cancel();
    }
    if let Err(e) = app.session.start("insert") {
        app.set_status(e.to_string());
        return false;
    }
    if let Err(e) = app.session.input(Input::Text(name.to_string())) {
        app.set_status(e.to_string());
        return false;
    }
    if !app.session.current_prompt().is_some_and(|p| p.accept.point) {
        let _ = app.session.input(Input::Cancel);
        return false;
    }
    true
}
