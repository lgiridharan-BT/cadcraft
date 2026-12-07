// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! The Object Grouping dialog (CLASSICGROUP, Tools ▸ Object Grouping...), like AutoCAD's: the
//! drawing's groups, and buttons to create a group from the selection, add or remove the selected
//! objects, rename, describe, explode, make selectable or not, highlight a group's objects and find
//! the groups of the selected object. It changes the drawing only through GROUP, -GROUP and
//! GROUPEDIT, so each change is one undo step and scripts can do the same.

use egui::{RichText, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The dialog's name in `app.ui.dialog`.
pub const DIALOG: &str = "classicgroup";

/// Open the dialog for a typed or menu CLASSICGROUP; `None` for another command or a JSON call.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != DIALOG || !params.is_null() {
        return None;
    }
    app.ui.dialog = Some(DIALOG.into());
    Some(Ok(Value::Null))
}

/// The dialog's own state between frames.
#[derive(Clone, Debug, Default)]
struct State {
    /// The group picked in the list.
    chosen: Option<String>,
    name: String,
    description: String,
    include_unnamed: bool,
    unnamed: bool,
    not_selectable: bool,
    message: Option<(String, bool)>,
}

fn state_id() -> egui::Id {
    egui::Id::unique("cc_object_grouping")
}

/// One group as listed.
struct Row {
    name: String,
    description: String,
    selectable: bool,
    members: Vec<cadcraft_doc::Handle>,
}

fn rows(app: &CadApp) -> Vec<Row> {
    let Ok(d) = app.session.doc() else { return Vec::new() };
    d.groups
        .iter()
        .map(|g| Row {
            name: g.name.clone(),
            description: g.description.clone(),
            selectable: g.selectable,
            members: g.members.iter().copied().filter(|h| d.entity(*h).is_some()).collect(),
        })
        .collect()
}

/// What a button asked for, done after the window is drawn.
enum Act {
    Run(&'static str, Value, String),
    Highlight(Vec<cadcraft_doc::Handle>),
    Find,
}

/// Show the Object Grouping dialog.
pub fn dialog(app: &mut CadApp, ctx: &egui::Context, open: &mut bool) {
    let mut st: State = ctx.data(|d| d.get_temp(state_id())).unwrap_or_default();
    let list = rows(app);
    let selection = app.session.selection();
    let mut act = None;
    let mut close = false;
    egui::Window::new(crate::tl!("Object Grouping"))
        .id(egui::Id::unique("cc_object_grouping_window"))
        .open(open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_width(560.0);
            let t = Tokens::get();
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::tl!("Group Name")).strong());
                ui.add_space(150.0);
                ui.label(RichText::new(crate::tl!("Selectable")).strong());
                ui.add_space(20.0);
                ui.label(RichText::new(crate::tl!("Objects")).strong());
            });
            egui::ScrollArea::vertical().id_salt("cc_group_rows").max_height(180.0).show(ui, |ui| {
                let shown: Vec<&Row> = list.iter().filter(|r| st.include_unnamed || !r.name.starts_with('*')).collect();
                if shown.is_empty() {
                    ui.label(RichText::new(crate::tl!("This drawing has no groups.")).color(t.text_dim));
                }
                for r in shown {
                    let picked = st.chosen.as_deref() == Some(r.name.as_str());
                    let label = format!("{:<28} {:<10} {}", r.name, if r.selectable { "Yes" } else { "No" }, r.members.len());
                    if ui.selectable_label(picked, RichText::new(label).monospace()).clicked() {
                        st.chosen = Some(r.name.clone());
                        st.name = r.name.clone();
                        st.description = r.description.clone();
                        st.message = None;
                    }
                }
            });
            ui.checkbox(&mut st.include_unnamed, crate::tl!("Include Unnamed"));
            ui.separator();
            ui.label(RichText::new(crate::tl!("Group Identification")).strong());
            egui::Grid::new("cc_group_ident").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                let l = ui.label(crate::tl!("Group Name:"));
                ui.add(egui::TextEdit::singleline(&mut st.name).desired_width(300.0)).labelled_by(l.id);
                ui.end_row();
                let l = ui.label(crate::tl!("Description:"));
                ui.add(egui::TextEdit::singleline(&mut st.description).desired_width(300.0)).labelled_by(l.id);
                ui.end_row();
            });
            let chosen = st.chosen.clone().and_then(|n| list.iter().find(|r| r.name == n).map(|r| (n, r.members.clone())));
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(!selection.is_empty(), egui::Button::new(crate::tl!("Find Name")))
                    .on_hover_text(crate::tl!("The groups of the selected object"))
                    .clicked()
                {
                    act = Some(Act::Find);
                }
                if ui
                    .add_enabled(chosen.is_some(), egui::Button::new(crate::tl!("Highlight")))
                    .on_hover_text(crate::tl!("Select the group's objects"))
                    .clicked()
                    && let Some((_, m)) = &chosen
                {
                    act = Some(Act::Highlight(m.clone()));
                }
            });
            ui.separator();
            ui.label(RichText::new(crate::tl!("Create Group")).strong());
            ui.horizontal(|ui| {
                let can = !selection.is_empty() && (st.unnamed || !st.name.trim().is_empty());
                if ui
                    .add_enabled(can, egui::Button::new(crate::tl!("New from Selection")))
                    .on_hover_text(crate::tl!("Group the selected objects under the name above"))
                    .clicked()
                {
                    let mut p = json!({ "description": st.description.trim(), "selectable": !st.not_selectable });
                    if !st.unnamed {
                        p["name"] = json!(st.name.trim());
                    }
                    act = Some(Act::Run("group", p, crate::tl!("Group created.").into()));
                }
                let mut selectable = !st.not_selectable;
                if ui.checkbox(&mut selectable, crate::tl!("Selectable")).changed() {
                    st.not_selectable = !selectable;
                }
                ui.checkbox(&mut st.unnamed, crate::tl!("Unnamed"));
            });
            ui.separator();
            ui.label(RichText::new(crate::tl!("Change Group")).strong());
            ui.add_enabled_ui(chosen.is_some(), |ui| {
                let name = chosen.as_ref().map(|(n, _)| n.clone()).unwrap_or_default();
                ui.horizontal_wrapped(|ui| {
                    if ui.add_enabled(!selection.is_empty(), egui::Button::new(crate::tl!("Remove Selected"))).clicked() {
                        act = Some(Act::Run("-group", json!({ "option": "remove", "name": name }), crate::tl!("Objects removed.").into()));
                    }
                    if ui.add_enabled(!selection.is_empty(), egui::Button::new(crate::tl!("Add Selected"))).clicked() {
                        act = Some(Act::Run("-group", json!({ "option": "add", "name": name }), crate::tl!("Objects added.").into()));
                    }
                    if ui.button(crate::tl!("Rename")).on_hover_text(crate::tl!("Rename to the Group Name above")).clicked() {
                        act = Some(Act::Run(
                            "-group",
                            json!({ "option": "rename", "name": name, "newName": st.name.trim() }),
                            crate::tl!("Group renamed.").into(),
                        ));
                    }
                    if ui.button(crate::tl!("Description")).on_hover_text(crate::tl!("Set the description above")).clicked() {
                        act = Some(Act::Run(
                            "groupedit",
                            json!({ "name": name, "description": st.description.trim() }),
                            crate::tl!("Description changed.").into(),
                        ));
                    }
                    if ui.button(crate::tl!("Explode")).on_hover_text(crate::tl!("Delete the group; its objects stay")).clicked() {
                        act = Some(Act::Run("-group", json!({ "option": "explode", "name": name }), crate::tl!("Group exploded.").into()));
                    }
                    if ui
                        .button(crate::tl!("Selectable"))
                        .on_hover_text(crate::tl!("Switch whether picking one object selects the whole group"))
                        .clicked()
                    {
                        act = Some(Act::Run("-group", json!({ "option": "selectable", "name": name }), crate::tl!("Selectable switched.").into()));
                    }
                });
            });
            if let Some((m, error)) = &st.message {
                ui.colored_label(if *error { t.warn } else { t.text_dim }, m);
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(crate::tl!("Select objects in the drawing first for New, Add, Remove and Find Name.")).small().color(t.text_faint),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl!("Close")).clicked() {
                        close = true;
                    }
                });
            });
        });
    match act {
        Some(Act::Run(cmd, p, done)) => {
            let renamed = (cmd == "-group" && p["option"] == "rename").then(|| st.name.trim().to_string());
            let exploded = cmd == "-group" && p["option"] == "explode";
            let created = cmd == "group";
            match app.run(cmd, p) {
                Ok(r) => {
                    st.message = Some((done, false));
                    if let Some(n) = renamed {
                        st.chosen = Some(n);
                    }
                    if created {
                        st.chosen = r.get("name").and_then(Value::as_str).map(str::to_string);
                        if let Some(n) = &st.chosen {
                            st.name = n.clone();
                        }
                    }
                    if exploded {
                        st.chosen = None;
                    }
                }
                Err(e) => st.message = Some((e, true)),
            }
        }
        Some(Act::Highlight(m)) => app.session.set_selection(m),
        Some(Act::Find) => {
            let first = selection.first().copied();
            let names: Vec<String> = list.iter().filter(|r| first.is_some_and(|h| r.members.contains(&h))).map(|r| r.name.clone()).collect();
            st.message = Some((
                if names.is_empty() {
                    crate::tl!("The selected object is in no group.").to_string()
                } else {
                    format!("{} {}", crate::tl!("Groups:"), names.join(", "))
                },
                false,
            ));
        }
        None => {}
    }
    if close {
        *open = false;
    }
    if *open {
        ctx.data_mut(|d| d.insert_temp(state_id(), st));
    } else {
        ctx.data_mut(|d| d.remove::<State>(state_id()));
    }
}
