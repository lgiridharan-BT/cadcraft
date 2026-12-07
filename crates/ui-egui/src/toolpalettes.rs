// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Tool Palettes (TOOLPALETTES, Tools ▸ Tool Palettes, Ctrl+3 in AutoCAD): tabs of tools that
//! insert a block, start HATCH with a pattern, or run a command. The palettes are kept with the
//! preferences ([`CadApp::prefs_json`]); four come ready (Draw, Modify, Annotate, Hatches) until
//! the user changes them.
//!
//! Tools are added from the palette's own menu (a block of this drawing, a hatch pattern, a
//! command) and from DesignCenter (a block of the drawing it browses). Typed `TOOLPALETTES` shows
//! or hides the window; its JSON form manages the palettes for scripts:
//! `{op: "list"}`, `{op: "add", palette, tool}`, `{op: "remove", palette, index}`,
//! `{op: "newPalette", palette}`, `{op: "deletePalette", palette}`, `{op: "use", palette, index}`.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

/// The command that shows the window.
pub const COMMAND: &str = "toolpalettes";
/// Most palettes, tools per palette and characters per name kept (the preferences file is
/// read back on every start).
const MAX_PALETTES: usize = 32;
const MAX_TOOLS: usize = 200;
const MAX_TEXT: usize = 260;

/// One tool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Tool {
    /// Insert block `name`, taken from the drawing at `source` when this drawing lacks it
    /// (empty: this drawing's block).
    Block {
        name: String,
        #[serde(default)]
        source: String,
    },
    /// Start HATCH with `pattern` (HPNAME).
    Hatch { pattern: String },
    /// Run `command` as if typed, shown as `label`.
    Command { label: String, command: String },
}

impl Tool {
    pub fn label(&self) -> String {
        match self {
            Tool::Block { name, .. } => name.clone(),
            Tool::Hatch { pattern } => pattern.clone(),
            Tool::Command { label, command } => {
                if label.trim().is_empty() {
                    command.clone()
                } else {
                    label.clone()
                }
            }
        }
    }

    fn hint(&self) -> String {
        match self {
            Tool::Block { source, .. } if source.is_empty() => crate::tl!("Block tool: insert this drawing's block").to_string(),
            Tool::Block { source, .. } => format!("{} {source}", crate::tl!("Block tool from")),
            Tool::Hatch { .. } => crate::tl!("Hatch tool: start HATCH with this pattern").to_string(),
            Tool::Command { command, .. } => format!("{} {command}", crate::tl!("Command tool:")),
        }
    }

    /// The tool with its texts trimmed and capped; `None` when it names nothing.
    fn cleaned(self) -> Option<Tool> {
        let clean = |s: &str| s.trim().chars().take(MAX_TEXT).collect::<String>();
        let t = match self {
            Tool::Block { name, source } => Tool::Block { name: clean(&name), source: clean(&source) },
            Tool::Hatch { pattern } => Tool::Hatch { pattern: clean(&pattern).to_ascii_uppercase() },
            Tool::Command { label, command } => Tool::Command { label: clean(&label), command: clean(&command) },
        };
        let empty = match &t {
            Tool::Block { name, .. } => name.is_empty() || name.contains(['\n', '\r']),
            Tool::Hatch { pattern } => pattern.is_empty() || pattern.contains(char::is_whitespace),
            Tool::Command { command, .. } => command.is_empty() || command.contains(['\n', '\r']),
        };
        (!empty).then_some(t)
    }
}

/// One palette (a tab).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Palette {
    pub name: String,
    #[serde(default)]
    pub tools: Vec<Tool>,
}

/// The tool palettes and the window's state.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolPalettes {
    pub palettes: Vec<Palette>,
    pub open: bool,
    pub tab: usize,
    /// The palette menu's text fields.
    new_command: String,
    new_label: String,
    new_name: String,
}

fn cmd(label: &str, command: &str) -> Tool {
    Tool::Command { label: label.into(), command: command.into() }
}

/// The palettes a new user starts with.
pub fn defaults() -> Vec<Palette> {
    vec![
        Palette {
            name: "Draw".into(),
            tools: vec![
                cmd("Line", "line"),
                cmd("Polyline", "pline"),
                cmd("Circle", "circle"),
                cmd("Arc", "arc"),
                cmd("Rectangle", "rectang"),
                cmd("Polygon", "polygon"),
                cmd("Ellipse", "ellipse"),
                cmd("Spline", "spline"),
                cmd("Revision Cloud", "revcloud"),
            ],
        },
        Palette {
            name: "Modify".into(),
            tools: vec![
                cmd("Move", "move"),
                cmd("Copy", "copy"),
                cmd("Rotate", "rotate"),
                cmd("Scale", "scale"),
                cmd("Mirror", "mirror"),
                cmd("Offset", "offset"),
                cmd("Trim", "trim"),
                cmd("Extend", "extend"),
                cmd("Fillet", "fillet"),
                cmd("Array", "array"),
            ],
        },
        Palette {
            name: "Annotate".into(),
            tools: vec![
                cmd("Text", "text"),
                cmd("Multiline Text", "mtext"),
                cmd("Linear Dimension", "dimlinear"),
                cmd("Aligned Dimension", "dimaligned"),
                cmd("Multileader", "mleader"),
                cmd("Table", "table"),
            ],
        },
        Palette {
            name: "Hatches".into(),
            tools: ["ANSI31", "ANSI37", "AR-CONC", "AR-SAND", "BRICK", "EARTH", "GRASS", "SOLID"]
                .into_iter()
                .map(|p| Tool::Hatch { pattern: p.into() })
                .collect(),
        },
    ]
}

impl Default for ToolPalettes {
    fn default() -> Self {
        ToolPalettes { palettes: defaults(), open: false, tab: 0, new_command: String::new(), new_label: String::new(), new_name: String::new() }
    }
}

impl ToolPalettes {
    /// The palettes for the preferences, or `None` while they are the ready-made ones.
    pub fn prefs(&self) -> Option<Value> {
        (self.palettes != defaults()).then(|| json!(self.palettes))
    }

    /// Restore saved palettes; malformed ones are ignored.
    pub fn load_prefs(&mut self, v: &Value) {
        let Ok(list) = serde_json::from_value::<Vec<Palette>>(v.clone()) else { return };
        self.palettes = list
            .into_iter()
            .take(MAX_PALETTES)
            .filter_map(|p| {
                let name = p.name.trim().chars().take(MAX_TEXT).collect::<String>();
                (!name.is_empty()).then(|| Palette { name, tools: p.tools.into_iter().filter_map(Tool::cleaned).take(MAX_TOOLS).collect() })
            })
            .collect();
        self.tab = 0;
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.palettes.iter().position(|p| p.name.eq_ignore_ascii_case(name.trim()))
    }

    /// Add `tool` to palette `palette` (made when missing).
    pub fn add(&mut self, palette: &str, tool: Tool) -> Result<usize, String> {
        let tool = tool.cleaned().ok_or("the tool names nothing")?;
        let i = match self.find(palette) {
            Some(i) => i,
            None => self.new_palette(palette)?,
        };
        let p = &mut self.palettes[i];
        if p.tools.len() >= MAX_TOOLS {
            return Err(format!("a palette holds at most {MAX_TOOLS} tools"));
        }
        p.tools.push(tool);
        Ok(i)
    }

    pub fn new_palette(&mut self, name: &str) -> Result<usize, String> {
        let name = name.trim().chars().take(MAX_TEXT).collect::<String>();
        if name.is_empty() {
            return Err("a palette needs a name".into());
        }
        if self.find(&name).is_some() {
            return Err(format!("there is already a palette \"{name}\""));
        }
        if self.palettes.len() >= MAX_PALETTES {
            return Err(format!("at most {MAX_PALETTES} palettes"));
        }
        self.palettes.push(Palette { name, tools: Vec::new() });
        Ok(self.palettes.len() - 1)
    }
}

/// TOOLPALETTES typed or from the menu shows or hides the window; with parameters it runs the
/// JSON form. `None` for other commands.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if id != "ui.toolpalettes" && cadcraft_engine::cmd::resolve_alias(id) != COMMAND {
        return None;
    }
    if params.is_null() || params.as_object().is_some_and(|o| o.is_empty()) {
        app.tool_palettes.open = !app.tool_palettes.open;
        return Some(Ok(json!({ "open": app.tool_palettes.open })));
    }
    Some(json_form(app, params))
}

fn text<'a>(p: &'a Value, k: &str) -> Result<&'a str, String> {
    p.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty()).ok_or_else(|| format!("`{k}` is required"))
}

fn json_form(app: &mut CadApp, p: &Value) -> Result<Value, String> {
    let tp = &mut app.tool_palettes;
    let op = p.get("op").and_then(Value::as_str).unwrap_or("list");
    let palette_index = |tp: &ToolPalettes| -> Result<usize, String> {
        let name = text(p, "palette")?;
        tp.find(name).ok_or_else(|| format!("no palette \"{}\"", name.trim()))
    };
    let tool_index = |tp: &ToolPalettes, pi: usize| -> Result<usize, String> {
        let i = p.get("index").and_then(Value::as_u64).ok_or("`index` is required")? as usize;
        (i < tp.palettes[pi].tools.len()).then_some(i).ok_or_else(|| format!("no tool {i}"))
    };
    match op {
        "list" => {}
        "add" => {
            let tool: Tool = serde_json::from_value(p.get("tool").cloned().unwrap_or_default()).map_err(|e| format!("`tool`: {e}"))?;
            let i = tp.add(text(p, "palette")?, tool)?;
            tp.tab = i;
        }
        "remove" => {
            let pi = palette_index(tp)?;
            let i = tool_index(tp, pi)?;
            tp.palettes[pi].tools.remove(i);
        }
        "newPalette" => {
            let i = tp.new_palette(text(p, "palette")?)?;
            tp.tab = i;
        }
        "deletePalette" => {
            let pi = palette_index(tp)?;
            tp.palettes.remove(pi);
            tp.tab = tp.tab.min(tp.palettes.len().saturating_sub(1));
        }
        "use" => {
            let pi = palette_index(tp)?;
            let i = tool_index(tp, pi)?;
            let tool = tp.palettes[pi].tools[i].clone();
            use_tool(app, &tool)?;
            return Ok(json!({ "used": tool.label() }));
        }
        other => return Err(format!("unknown op \"{other}\" (list, add, remove, newPalette, deletePalette, use)")),
    }
    let tp = &app.tool_palettes;
    Ok(json!({ "palettes": tp.palettes, "open": tp.open }))
}

/// Use a tool: insert its block, start HATCH with its pattern, or run its command.
pub fn use_tool(app: &mut CadApp, tool: &Tool) -> Result<(), String> {
    match tool {
        Tool::Command { command, .. } => {
            if app.session.current_prompt().is_some() {
                app.session.cancel();
            }
            match app.cmdline(command) {
                Some(e) => Err(e),
                None => Ok(()),
            }
        }
        Tool::Hatch { pattern } => {
            if app.session.current_prompt().is_some() {
                app.session.cancel();
            }
            app.run("setvar", json!({ "name": "HPNAME", "value": pattern }))?;
            // The command-line HATCH: it asks for internal points at once, with HPNAME.
            match app.cmdline("-hatch") {
                Some(e) => Err(e),
                None => Ok(()),
            }
        }
        Tool::Block { name, source } => {
            let here = app.session.doc().ok().is_some_and(|d| d.block(name).is_some());
            if !here {
                if source.is_empty() {
                    return Err(format!("this drawing has no block \"{name}\""));
                }
                if app.session.current_prompt().is_some() {
                    app.session.cancel();
                }
                app.run("blocklibimport", json!({ "path": source, "block": name }))?;
            }
            if crate::designcenter::start_insert(app, name) { Ok(()) } else { Err(format!("INSERT could not start with \"{name}\"")) }
        }
    }
}

/// What the palette menu asked for.
enum Act {
    Use(Tool),
    Remove(usize),
    Up(usize),
    AddBlock(String),
    AddHatch(String),
    AddCommand,
    NewPalette,
    RenamePalette,
    DeletePalette,
    Reset,
}

/// Show the Tool Palettes window when it is open.
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    if !app.tool_palettes.open {
        return;
    }
    let mut open = true;
    let mut act: Option<Act> = None;
    let blocks: Vec<String> = app
        .session
        .doc()
        .map(|d| {
            d.blocks
                .values()
                .filter(|b| !b.anonymous && b.xref_path.is_none() && !b.name.starts_with('*') && !b.name.contains('|'))
                .map(|b| b.name.clone())
                .collect()
        })
        .unwrap_or_default();
    let tp = &mut app.tool_palettes;
    if tp.palettes.is_empty() {
        tp.palettes = defaults();
    }
    tp.tab = tp.tab.min(tp.palettes.len() - 1);
    egui::Window::new(crate::tl!("Tool Palettes"))
        .id(egui::Id::unique("cc_tool_palettes_window"))
        .open(&mut open)
        .default_width(260.0)
        .resizable(true)
        .show(ctx, |ui| {
            let t = Tokens::get();
            ui.horizontal_wrapped(|ui| {
                for (i, p) in tp.palettes.iter().enumerate() {
                    if ui.selectable_label(tp.tab == i, crate::i18n::t(&p.name)).clicked() {
                        tp.tab = i;
                    }
                }
            });
            ui.separator();
            let tab = tp.tab;
            egui::ScrollArea::vertical().id_salt("cc_tool_palettes_tools").max_height(420.0).show(ui, |ui| {
                let tools = &tp.palettes[tab].tools;
                if tools.is_empty() {
                    ui.label(egui::RichText::new(crate::tl!("No tools yet: add some from the menu below or from DesignCenter.")).color(t.text_dim));
                }
                for (i, tool) in tools.iter().enumerate() {
                    let tag = match tool {
                        Tool::Block { .. } => "▣",
                        Tool::Hatch { .. } => "▨",
                        Tool::Command { .. } => "▶",
                    };
                    let label = match tool {
                        Tool::Command { .. } => crate::i18n::t(&tool.label()).to_string(),
                        _ => tool.label(),
                    };
                    let r = ui.add_sized([ui.available_width(), 22.0], egui::Button::new(format!("{tag}  {label}"))).on_hover_text(tool.hint());
                    if r.clicked() {
                        act = Some(Act::Use(tool.clone()));
                    }
                    r.context_menu(|ui| {
                        if ui.button(crate::tl!("Move Up")).clicked() {
                            act = Some(Act::Up(i));
                            ui.close();
                        }
                        if ui.button(crate::tl!("Delete Tool")).clicked() {
                            act = Some(Act::Remove(i));
                            ui.close();
                        }
                    });
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.menu_button(crate::tl!("Add Tool"), |ui| {
                    ui.menu_button(crate::tl!("Block of This Drawing"), |ui| {
                        if blocks.is_empty() {
                            ui.label(crate::tl!("None"));
                        }
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            for b in &blocks {
                                if ui.button(b).clicked() {
                                    act = Some(Act::AddBlock(b.clone()));
                                    ui.close();
                                }
                            }
                        });
                    });
                    ui.menu_button(crate::tl!("Hatch Pattern"), |ui| {
                        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                            for p in cadcraft_engine::pattern_choices() {
                                if ui.button(&p.name).on_hover_text(&p.description).clicked() {
                                    act = Some(Act::AddHatch(p.name.clone()));
                                    ui.close();
                                }
                            }
                        });
                    });
                    ui.menu_button(crate::tl!("Command..."), |ui| {
                        egui::Grid::new("cc_tool_palettes_cmd").num_columns(2).show(ui, |ui| {
                            let l = ui.label(crate::tl!("Command:"));
                            ui.add(egui::TextEdit::singleline(&mut tp.new_command).desired_width(140.0)).labelled_by(l.id);
                            ui.end_row();
                            let l = ui.label(crate::tl!("Label:"));
                            ui.add(egui::TextEdit::singleline(&mut tp.new_label).desired_width(140.0)).labelled_by(l.id);
                            ui.end_row();
                        });
                        if ui.add_enabled(!tp.new_command.trim().is_empty(), egui::Button::new(crate::tl!("Add"))).clicked() {
                            act = Some(Act::AddCommand);
                            ui.close();
                        }
                    });
                });
                ui.menu_button(crate::tl!("Palettes"), |ui| {
                    let l = ui.label(crate::tl!("Name:"));
                    ui.add(egui::TextEdit::singleline(&mut tp.new_name).desired_width(160.0)).labelled_by(l.id);
                    let named = !tp.new_name.trim().is_empty();
                    if ui.add_enabled(named, egui::Button::new(crate::tl!("New Palette"))).clicked() {
                        act = Some(Act::NewPalette);
                        ui.close();
                    }
                    if ui.add_enabled(named, egui::Button::new(crate::tl!("Rename Palette"))).clicked() {
                        act = Some(Act::RenamePalette);
                        ui.close();
                    }
                    ui.separator();
                    if ui.button(crate::tl!("Delete Palette")).clicked() {
                        act = Some(Act::DeletePalette);
                        ui.close();
                    }
                    if ui.button(crate::tl!("Reset to Defaults")).clicked() {
                        act = Some(Act::Reset);
                        ui.close();
                    }
                });
            });
        });
    if !open {
        app.tool_palettes.open = false;
    }
    let Some(act) = act else { return };
    if let Act::Use(tool) = &act {
        if let Err(e) = use_tool(app, tool) {
            app.set_status(e);
        }
        return;
    }
    let source = app.session.state().ok().and_then(|s| s.path.clone()).unwrap_or_default();
    let tp = &mut app.tool_palettes;
    let tab = tp.tab;
    let palette = tp.palettes[tab].name.clone();
    let r: Result<(), String> = match act {
        Act::Use(_) => Ok(()),
        Act::Remove(i) => {
            tp.palettes[tab].tools.remove(i);
            Ok(())
        }
        Act::Up(i) => {
            if i > 0 {
                tp.palettes[tab].tools.swap(i, i - 1);
            }
            Ok(())
        }
        Act::AddBlock(name) => tp.add(&palette, Tool::Block { name, source }).map(|_| ()),
        Act::AddHatch(pattern) => tp.add(&palette, Tool::Hatch { pattern }).map(|_| ()),
        Act::AddCommand => {
            let tool = Tool::Command { label: std::mem::take(&mut tp.new_label), command: std::mem::take(&mut tp.new_command) };
            tp.add(&palette, tool).map(|_| ())
        }
        Act::NewPalette => {
            let name = std::mem::take(&mut tp.new_name);
            tp.new_palette(&name).map(|i| tp.tab = i)
        }
        Act::RenamePalette => {
            let name = std::mem::take(&mut tp.new_name).trim().chars().take(MAX_TEXT).collect::<String>();
            if tp.find(&name).is_some_and(|i| i != tab) {
                Err(format!("there is already a palette \"{name}\""))
            } else {
                tp.palettes[tab].name = name;
                Ok(())
            }
        }
        Act::DeletePalette => {
            tp.palettes.remove(tab);
            if tp.palettes.is_empty() {
                tp.palettes = defaults();
            }
            tp.tab = tp.tab.min(tp.palettes.len() - 1);
            Ok(())
        }
        Act::Reset => {
            tp.palettes = defaults();
            tp.tab = 0;
            Ok(())
        }
    };
    if let Err(e) = r {
        app.set_status(e);
    }
}
