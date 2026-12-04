// Added by BridgeTower GP, December 2026: Plot Style Table Editor. See BRIDGETOWER-CHANGES.md.
//! Plot Style Table Editor, laid out like AutoCAD's: a General tab (description, file
//! information, global linetype scale), a Table View (every style as a column) and a Form View
//! (a list of styles on the left, where several can be selected with Ctrl, Shift or Ctrl+A, and
//! their properties on the right). Edits change a working copy; Save & Close stores the table in
//! the drawing and in the Plot Styles folder with one undoable STYLESMANAGER `put`, Cancel drops
//! them. So "leave green alone, print the rest black" is: Form View, select every colour, Ctrl+click
//! Green to take it out, Color = Black, Save & Close.
//!
//! The editor floats above whatever opened it (Plot, Page Setup, the Plot Style Manager), as
//! AutoCAD's does, so its state lives in egui's memory rather than in the one dialog slot.

use cadcraft_color::Rgb;
use cadcraft_doc::{EndStyle, FillStyle, JoinStyle, PlotStyle, PlotStyleKind, PlotStyleTable};
use egui::{Color32, RichText, Sense, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::theme::Tokens;

const STATE: &str = "plotstyle_editor";
const REQUEST: &str = "plotstyle_editor_request";

/// Width of one style column in the Table View.
const COL_W: f32 = 150.0;
/// Width of the row labels in the Table View.
const LABEL_W: f32 = 130.0;
/// Height of the tabs' area.
const BODY_H: f32 = 470.0;
/// Height of a Table View row.
const ROW_H: f32 = 24.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    General,
    Table,
    Form,
}

/// The editor's working state.
#[derive(Clone, Debug)]
pub struct Editor {
    /// The name the table was opened under (what Save & Close replaces).
    pub opened: String,
    /// Where the table came from, for the General tab.
    pub source: String,
    /// The working copy.
    pub table: PlotStyleTable,
    pub tab: Tab,
    /// Selected styles (indices into `table.styles`), Form View.
    pub selected: Vec<usize>,
    /// The style a Shift+click range starts from.
    pub anchor: Option<usize>,
    pub dirty: bool,
    /// Save As: the name being typed, and whether replacing an existing table was confirmed.
    pub save_as: Option<(String, bool)>,
    /// Edit Lineweights: the working list (mm), whether it shows inches, the row being edited.
    pub lineweights: Option<(Vec<f64>, bool, Option<usize>)>,
    /// Select Color: the colour being picked for the selection (index tab when `Some(aci)`).
    pub pick_color: Option<(Rgb, Option<u8>)>,
    /// Name typed for Add Style (named tables).
    pub new_style: String,
    pub message: Option<String>,
}

impl Default for Editor {
    fn default() -> Self {
        Editor::new(PlotStyleTable::default(), String::new())
    }
}

impl Editor {
    /// An editor for `table`, opened from `source` ("In this drawing", the folder path, "Built-in").
    pub fn new(table: PlotStyleTable, source: String) -> Editor {
        let first = if table.styles.is_empty() { vec![] } else { vec![0] };
        Editor {
            opened: table.name.clone(),
            source,
            table,
            tab: Tab::Form,
            selected: first,
            anchor: Some(0),
            dirty: false,
            save_as: None,
            lineweights: None,
            pick_color: None,
            new_style: String::new(),
            message: None,
        }
    }
}

/// Ask for the editor on table `name` (opened on the next frame, from any dialog).
pub fn request(ctx: &egui::Context, name: &str) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(REQUEST), name.to_string()));
}

/// Ask for the editor on a new table that is not saved yet.
pub fn request_new(ctx: &egui::Context, kind: PlotStyleKind) {
    let name = if kind == PlotStyleKind::Named { "new.stb" } else { "new.ctb" };
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(REQUEST), format!("\u{0}new:{name}")));
}

/// Whether the editor should have the keys (Ctrl+A selects its styles, not the drawing's
/// objects): it is open and the pointer is over it.
pub fn wants_keys(ctx: &egui::Context) -> bool {
    is_open(ctx) && pointer_over(ctx)
}

/// Whether the pointer was last over the editor window.
fn pointer_over(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::unique("plotstyle_editor_rect")))
        .is_some_and(|r| ctx.pointer_latest_pos().is_some_and(|p| r.contains(p)))
}

/// Whether the editor is open.
pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Editor>(egui::Id::unique(STATE)).is_some())
}

fn take_request(ctx: &egui::Context) -> Option<String> {
    ctx.data_mut(|d| d.remove_temp::<String>(egui::Id::unique(REQUEST)))
}

fn state(ctx: &egui::Context) -> Option<Editor> {
    ctx.data(|d| d.get_temp::<Editor>(egui::Id::unique(STATE)))
}

fn set_state(ctx: &egui::Context, e: Option<Editor>) {
    ctx.data_mut(|d| match e {
        Some(e) => {
            d.insert_temp(egui::Id::unique(STATE), e);
        }
        None => {
            d.remove_temp::<Editor>(egui::Id::unique(STATE));
        }
    });
}

/// Where table `name` comes from, for the General tab.
fn source_of(d: &cadcraft_doc::Drawing, name: &str) -> String {
    if d.plot_style_tables.iter().any(|t| t.name.eq_ignore_ascii_case(name)) {
        crate::tl!("Stored in this drawing").to_string()
    } else if cadcraft_engine::cmd::plot_styles::folder::names().iter().any(|n| n.eq_ignore_ascii_case(name)) {
        crate::tl!("Plot Styles folder").to_string()
    } else {
        crate::tl!("Built-in (saving keeps an edited copy)").to_string()
    }
}

/// Draw the editor if it is open (called every frame, after the dialogs).
pub fn show(app: &mut CadApp, ctx: &egui::Context) {
    if let Some(req) = take_request(ctx)
        && let Ok(d) = app.session.doc()
    {
        let e = if let Some(name) = req.strip_prefix("\u{0}new:") {
            let t = if name.ends_with(".stb") {
                PlotStyleTable::named(name, "", Vec::new())
            } else {
                PlotStyleTable::color_dependent(name, "", |_| None)
            };
            let mut e = Editor::new(t, crate::tl!("New table (not saved yet)").to_string());
            e.tab = Tab::General;
            e.dirty = true;
            Some(e)
        } else {
            cadcraft_engine::cmd::plot_styles::find(d, &req).map(|t| Editor::new(t, source_of(d, &req)))
        };
        set_state(ctx, e);
    }
    let Some(mut e) = state(ctx) else { return };
    let linetypes: Vec<String> = app
        .session
        .doc()
        .map(|d| {
            d.linetypes.iter().map(|l| l.name.clone()).filter(|n| !n.eq_ignore_ascii_case("ByLayer") && !n.eq_ignore_ascii_case("ByBlock")).collect()
        })
        .unwrap_or_default();
    let mut open = true;
    let outcome = window(ctx, &mut e, &linetypes, &mut open);
    let mut close = !open;
    match outcome {
        Outcome::None => {}
        Outcome::Cancel => close = true,
        Outcome::Save { name, close: and_close } => {
            let mut table = e.table.clone();
            table.name = name.clone();
            let folder = cadcraft_engine::cmd::plot_styles::folder::available();
            let replace = name.eq_ignore_ascii_case(&e.opened) || e.save_as.as_ref().is_some_and(|s| s.1);
            match app.run("stylesmanager", json!({ "action": "put", "name": name, "table": table, "replace": replace, "folder": folder })) {
                Ok(_) => {
                    e.opened = name;
                    e.table.name = e.opened.clone();
                    e.dirty = false;
                    e.save_as = None;
                    e.source = if folder { crate::tl!("Plot Styles folder").to_string() } else { crate::tl!("Stored in this drawing").to_string() };
                    e.message = Some(crate::tl!("Saved.").to_string());
                    close |= and_close;
                }
                Err(err) => {
                    // An existing name asks once before replacing.
                    if err.contains("already") {
                        e.save_as = Some((name, false));
                        e.message = Some(crate::tl!("A table with that name exists: Replace it?").to_string());
                    } else {
                        e.message = Some(err);
                    }
                }
            }
        }
    }
    set_state(ctx, if close { None } else { Some(e) });
}

enum Outcome {
    None,
    Cancel,
    Save { name: String, close: bool },
}

fn window(ctx: &egui::Context, e: &mut Editor, linetypes: &[String], open: &mut bool) -> Outcome {
    let t = Tokens::get();
    let mut out = Outcome::None;
    let title = crate::tf!("Plot Style Table Editor - {name}", name = e.table.name);
    let shown = egui::Window::new(title)
        .id(egui::Id::unique("Plot Style Table Editor"))
        .open(open)
        .default_width(800.0)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .resizable(false)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                for (tab, label) in
                    [(Tab::General, crate::tl!("General")), (Tab::Table, crate::tl!("Table View")), (Tab::Form, crate::tl!("Form View"))]
                {
                    ui.selectable_value(&mut e.tab, tab, label);
                }
            });
            ui.separator();
            // A fixed body, like AutoCAD's dialog: a height taken from the window would grow it
            // every frame.
            let body_h = BODY_H;
            egui::Frame::NONE.show(ui, |ui| {
                ui.set_width(780.0);
                ui.set_min_height(body_h);
                ui.set_max_height(body_h);
                match e.tab {
                    Tab::General => general(ui, e),
                    Tab::Table => table_view(ui, e, linetypes),
                    Tab::Form => form_view(ui, e, linetypes),
                }
            });
            ui.separator();
            if let Some(m) = &e.message {
                ui.label(RichText::new(m).color(t.text_dim));
            }
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("Save As...")).clicked() {
                    e.save_as = Some((e.table.name.clone(), false));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(crate::tl!("Cancel")).clicked() {
                        out = Outcome::Cancel;
                    }
                    if ui.button(RichText::new(crate::tl!("Save & Close")).strong()).clicked() {
                        out = Outcome::Save { name: e.opened.clone(), close: true };
                    }
                    if e.dirty {
                        ui.label(RichText::new(crate::tl!("Unsaved changes")).color(t.text_faint));
                    }
                });
            });
        });
    if let Some(r) = shown.map(|r| r.response.rect) {
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("plotstyle_editor_rect"), r));
    }
    if let Some(o) = save_as_window(ctx, e) {
        out = o;
    }
    lineweights_window(ctx, e);
    color_window(ctx, e);
    out
}

/// General tab.
fn general(ui: &mut egui::Ui, e: &mut Editor) {
    let t = Tokens::get();
    ui.label(RichText::new(crate::tl!("Plot style table file name")).strong());
    ui.label(&e.table.name);
    ui.add_space(6.0);
    ui.label(crate::tl!("Description"));
    if ui.add(egui::TextEdit::multiline(&mut e.table.description).desired_rows(4).desired_width(f32::INFINITY)).changed() {
        e.table.description = e.table.description.chars().take(1000).collect();
        e.dirty = true;
    }
    ui.add_space(6.0);
    ui.label(RichText::new(crate::tl!("File Information")).strong());
    egui::Grid::new("pste_info").num_columns(2).spacing(vec2(16.0, 4.0)).show(ui, |ui| {
        ui.label(crate::tl!("Number of styles:"));
        ui.label(e.table.styles.len().to_string());
        ui.end_row();
        ui.label(crate::tl!("Type:"));
        ui.label(if e.table.is_color_dependent() { crate::tl!("Color-dependent (.ctb)") } else { crate::tl!("Named (.stb)") });
        ui.end_row();
        ui.label(crate::tl!("Location:"));
        ui.label(RichText::new(&e.source).color(t.text_dim));
        ui.end_row();
        ui.label(crate::tl!("Version:"));
        ui.label("1.0");
        ui.end_row();
    });
    ui.add_space(6.0);
    if ui.checkbox(&mut e.table.apply_global_scale, crate::tl!("Apply global scale factor to non-ISO linetypes")).changed() {
        e.dirty = true;
    }
    ui.add_enabled_ui(e.table.apply_global_scale, |ui| {
        ui.horizontal(|ui| {
            let l = ui.label(crate::tl!("Scale factor"));
            if ui.add(egui::DragValue::new(&mut e.table.global_scale).speed(0.01).range(0.0001..=10000.0)).labelled_by(l.id).changed() {
                e.dirty = true;
            }
        });
    });
}

/// A property row of the Table View and the Form View.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Prop {
    Name,
    Description,
    Color,
    Dither,
    Grayscale,
    Pen,
    VirtualPen,
    Screening,
    Linetype,
    Adaptive,
    Lineweight,
    End,
    Join,
    Fill,
}

const PROPS: [Prop; 14] = [
    Prop::Name,
    Prop::Description,
    Prop::Color,
    Prop::Dither,
    Prop::Grayscale,
    Prop::Pen,
    Prop::VirtualPen,
    Prop::Screening,
    Prop::Linetype,
    Prop::Adaptive,
    Prop::Lineweight,
    Prop::End,
    Prop::Join,
    Prop::Fill,
];

fn prop_label(p: Prop) -> &'static str {
    match p {
        Prop::Name => crate::tl!("Name"),
        Prop::Description => crate::tl!("Description"),
        Prop::Color => crate::tl!("Color"),
        Prop::Dither => crate::tl!("Dither"),
        Prop::Grayscale => crate::tl!("Grayscale"),
        Prop::Pen => crate::tl!("Pen #"),
        Prop::VirtualPen => crate::tl!("Virtual pen #"),
        Prop::Screening => crate::tl!("Screening"),
        Prop::Linetype => crate::tl!("Linetype"),
        Prop::Adaptive => crate::tl!("Adaptive"),
        Prop::Lineweight => crate::tl!("Lineweight"),
        Prop::End => crate::tl!("Line end style"),
        Prop::Join => crate::tl!("Line join style"),
        Prop::Fill => crate::tl!("Fill style"),
    }
}

/// The value every style in `idx` shares, or `None` when they differ.
fn common<T: PartialEq>(t: &PlotStyleTable, idx: &[usize], f: impl Fn(&PlotStyle) -> T) -> Option<T> {
    let mut it = idx.iter().filter_map(|&i| t.styles.get(i)).map(f);
    let first = it.next()?;
    it.all(|v| v == first).then_some(first)
}

/// Apply `f` to every style in `idx`.
fn apply(t: &mut PlotStyleTable, idx: &[usize], f: impl Fn(&mut PlotStyle)) {
    for &i in idx {
        if let Some(s) = t.styles.get_mut(i) {
            f(s);
        }
    }
}

/// The colours AutoCAD's Color list names, then Select Color.
const NAMED_COLORS: [(&str, Rgb); 7] = [
    ("Red", Rgb(255, 0, 0)),
    ("Yellow", Rgb(255, 255, 0)),
    ("Green", Rgb(0, 255, 0)),
    ("Cyan", Rgb(0, 255, 255)),
    ("Blue", Rgb(0, 0, 255)),
    ("Magenta", Rgb(255, 0, 255)),
    ("Black", Rgb(0, 0, 0)),
];

fn color_text(c: Option<Rgb>) -> String {
    match c {
        None => crate::tl!("Use object color").to_string(),
        Some(c) => NAMED_COLORS
            .iter()
            .find(|(_, rgb)| *rgb == c)
            .map(|(n, _)| crate::i18n::t(n).to_string())
            .unwrap_or_else(|| format!("{},{},{}", c.0, c.1, c.2)),
    }
}

fn c32(c: Rgb) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}

fn swatch(ui: &mut egui::Ui, c: Option<Rgb>, size: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    let t = Tokens::get();
    match c {
        Some(c) => {
            ui.painter().rect_filled(r, 2.0, c32(c));
        }
        None => {
            ui.painter().rect_stroke(r, 2.0, egui::Stroke::new(1.0, t.text_faint), egui::StrokeKind::Inside);
        }
    }
}

fn on_off(v: bool) -> &'static str {
    if v { crate::tl!("On") } else { crate::tl!("Off") }
}

fn end_name(v: EndStyle) -> &'static str {
    match v {
        EndStyle::Object => crate::tl!("Use object end style"),
        EndStyle::Butt => crate::tl!("Butt"),
        EndStyle::Square => crate::tl!("Square"),
        EndStyle::Round => crate::tl!("Round"),
        EndStyle::Diamond => crate::tl!("Diamond"),
    }
}

fn join_name(v: JoinStyle) -> &'static str {
    match v {
        JoinStyle::Object => crate::tl!("Use object join style"),
        JoinStyle::Miter => crate::tl!("Miter"),
        JoinStyle::Bevel => crate::tl!("Bevel"),
        JoinStyle::Round => crate::tl!("Round"),
        JoinStyle::Diamond => crate::tl!("Diamond"),
    }
}

fn fill_name(v: FillStyle) -> &'static str {
    match v {
        FillStyle::Object => crate::tl!("Use object fill style"),
        FillStyle::Solid => crate::tl!("Solid"),
        FillStyle::Checkerboard => crate::tl!("Checkerboard"),
        FillStyle::Crosshatch => crate::tl!("Crosshatch"),
        FillStyle::Diamonds => crate::tl!("Diamonds"),
        FillStyle::HorizontalBars => crate::tl!("Horizontal Bars"),
        FillStyle::SlantLeft => crate::tl!("Slant Left"),
        FillStyle::SlantRight => crate::tl!("Slant Right"),
        FillStyle::SquareDots => crate::tl!("Square Dots"),
        FillStyle::VerticalBars => crate::tl!("Vertical Bars"),
    }
}

const ENDS: [EndStyle; 5] = [EndStyle::Object, EndStyle::Butt, EndStyle::Square, EndStyle::Round, EndStyle::Diamond];
const JOINS: [JoinStyle; 5] = [JoinStyle::Object, JoinStyle::Miter, JoinStyle::Bevel, JoinStyle::Round, JoinStyle::Diamond];
const FILLS: [FillStyle; 10] = [
    FillStyle::Object,
    FillStyle::Solid,
    FillStyle::Checkerboard,
    FillStyle::Crosshatch,
    FillStyle::Diamonds,
    FillStyle::HorizontalBars,
    FillStyle::SlantLeft,
    FillStyle::SlantRight,
    FillStyle::SquareDots,
    FillStyle::VerticalBars,
];

/// A choice list: `current` is `None` when the selection differs (shown blank).
fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    salt: egui::Id,
    label: Option<egui::Id>,
    width: f32,
    current: Option<T>,
    all: &[T],
    name: impl Fn(T) -> String,
) -> Option<T> {
    let mut picked = None;
    let text = current.map(&name).unwrap_or_default();
    let r = craft_ui::ComboBox::from_id_salt(salt).selected_text(text).truncate().width(width).show_ui(ui, |ui| {
        for &v in all {
            if ui.selectable_label(current == Some(v), name(v)).clicked() && current != Some(v) {
                picked = Some(v);
            }
        }
    });
    with_label(r.response, label);
    picked
}

/// Give a field the accessible name of its row label (screen readers, UI tests).
fn with_label(r: egui::Response, label: Option<egui::Id>) -> egui::Response {
    match label {
        Some(id) => r.labelled_by(id),
        None => r,
    }
}

/// The editing widget for property `p` of the styles `idx`. Returns true when it changed them.
/// Where a property field is drawn: its width, id salt and row label (for its accessible name).
#[derive(Clone, Copy)]
struct Field {
    width: f32,
    salt: egui::Id,
    label: Option<egui::Id>,
}

fn prop_ui(ui: &mut egui::Ui, e: &mut Editor, p: Prop, idx: &[usize], linetypes: &[String], f: Field) -> bool {
    let Field { width, salt, label } = f;
    let named = e.table.kind == PlotStyleKind::Named;
    let t = &mut e.table;
    let salt = salt.with(p as u8);
    match p {
        Prop::Name => {
            // Colour-dependent style names are fixed (Color_N), as in AutoCAD; Normal too.
            let one = idx.len() == 1;
            let fixed = !named
                || !one
                || idx.first().is_some_and(|&i| t.styles.get(i).is_some_and(|s| s.name.eq_ignore_ascii_case(cadcraft_doc::NORMAL_STYLE)));
            match (one, idx.first().and_then(|&i| t.styles.get_mut(i))) {
                (true, Some(s)) if !fixed => {
                    let mut n = s.name.clone();
                    let r = ui.add(egui::TextEdit::singleline(&mut n).desired_width(width));
                    if r.changed() && !n.trim().is_empty() {
                        s.name = n.chars().take(255).collect();
                        return true;
                    }
                }
                (true, Some(s)) => {
                    ui.label(&s.name);
                }
                _ => {
                    ui.label(RichText::new(crate::tf!("{n} styles selected", n = idx.len())).italics());
                }
            }
            false
        }
        Prop::Description => {
            let mut d = common(t, idx, |s| s.description.clone()).unwrap_or_default();
            if with_label(ui.add(egui::TextEdit::singleline(&mut d).desired_width(width)), label).changed() {
                let d: String = d.chars().take(255).collect();
                apply(t, idx, |s| s.description = d.clone());
                return true;
            }
            false
        }
        Prop::Color => {
            let cur = common(t, idx, |s| s.color);
            let mut changed = false;
            ui.horizontal(|ui| {
                swatch(ui, cur.flatten(), 14.0);
                let text = cur.map(color_text).unwrap_or_default();
                let r = craft_ui::ComboBox::from_id_salt(salt).selected_text(text).truncate().width(width - 22.0).show_ui(ui, |ui| {
                    if ui.selectable_label(cur == Some(None), crate::tl!("Use object color")).clicked() {
                        apply(t, idx, |s| s.color = None);
                        changed = true;
                    }
                    for (n, rgb) in NAMED_COLORS {
                        ui.horizontal(|ui| {
                            swatch(ui, Some(rgb), 12.0);
                            if ui.selectable_label(cur == Some(Some(rgb)), crate::i18n::t(n)).clicked() {
                                apply(t, idx, |s| s.color = Some(rgb));
                                changed = true;
                            }
                        });
                    }
                    if ui.selectable_label(false, crate::tl!("Select Color...")).clicked() {
                        let start = cur.flatten().unwrap_or(Rgb(0, 0, 0));
                        e.pick_color = Some((start, None));
                        // Select Color works on the selection: in the Table View that is the column.
                        e.selected = idx.to_vec();
                    }
                });
                with_label(r.response, label);
            });
            changed
        }
        Prop::Dither | Prop::Grayscale | Prop::Adaptive => {
            let get = |s: &PlotStyle| match p {
                Prop::Dither => s.dither,
                Prop::Grayscale => s.grayscale,
                _ => s.adaptive,
            };
            if let Some(v) = choice(ui, salt, label, width, common(t, idx, get), &[true, false], |v| on_off(v).to_string()) {
                apply(t, idx, |s| match p {
                    Prop::Dither => s.dither = v,
                    Prop::Grayscale => s.grayscale = v,
                    _ => s.adaptive = v,
                });
                return true;
            }
            false
        }
        Prop::Pen | Prop::VirtualPen => {
            let max: u16 = if p == Prop::Pen { 32 } else { 255 };
            let get = |s: &PlotStyle| if p == Prop::Pen { s.pen } else { s.virtual_pen };
            let cur = common(t, idx, get);
            let mut changed = false;
            ui.horizontal(|ui| {
                let mut auto = cur == Some(0);
                if ui.checkbox(&mut auto, crate::tl!("Automatic")).changed() {
                    let v = if auto { 0 } else { 1 };
                    apply(t, idx, |s| if p == Prop::Pen { s.pen = v } else { s.virtual_pen = v });
                    changed = true;
                }
                if !auto {
                    let mut v = cur.unwrap_or(1).max(1);
                    if ui.add(egui::DragValue::new(&mut v).range(1..=max)).changed() {
                        apply(t, idx, |s| if p == Prop::Pen { s.pen = v } else { s.virtual_pen = v });
                        changed = true;
                    }
                }
            });
            changed
        }
        Prop::Screening => {
            let cur = common(t, idx, |s| s.screening.min(100));
            let mut v = cur.unwrap_or(100);
            let r = with_label(ui.add_sized(vec2(width.min(90.0), 20.0), egui::DragValue::new(&mut v).range(0..=100).suffix(" %")), label);
            if r.changed() {
                apply(t, idx, |s| s.screening = v);
                return true;
            }
            false
        }
        Prop::Linetype => {
            let cur = common(t, idx, |s| s.linetype.clone());
            let text = match &cur {
                None => String::new(),
                Some(None) => crate::tl!("Use object linetype").to_string(),
                Some(Some(n)) => n.clone(),
            };
            let mut changed = false;
            let r = craft_ui::ComboBox::from_id_salt(salt).selected_text(text).truncate().width(width).show_ui(ui, |ui| {
                if ui.selectable_label(cur == Some(None), crate::tl!("Use object linetype")).clicked() {
                    apply(t, idx, |s| s.linetype = None);
                    changed = true;
                }
                for n in linetypes {
                    let on = matches!(&cur, Some(Some(x)) if x.eq_ignore_ascii_case(n));
                    if ui.selectable_label(on, n).clicked() {
                        apply(t, idx, |s| s.linetype = Some(n.clone()));
                        changed = true;
                    }
                }
            });
            with_label(r.response, label);
            changed
        }
        Prop::Lineweight => {
            let cur = common(t, idx, |s| s.lineweight);
            let text = match cur {
                None => String::new(),
                Some(None) => crate::tl!("Use object lineweight").to_string(),
                Some(Some(w)) => format!("{:.4} mm", f64::from(w) / 100.0),
            };
            let weights = t.lineweights();
            let mut changed = false;
            let r = craft_ui::ComboBox::from_id_salt(salt).selected_text(text).truncate().width(width).show_ui(ui, |ui| {
                if ui.selectable_label(cur == Some(None), crate::tl!("Use object lineweight")).clicked() {
                    apply(t, idx, |s| s.lineweight = None);
                    changed = true;
                }
                for mm in weights {
                    let h = (mm * 100.0).round() as u16;
                    if ui.selectable_label(cur == Some(Some(h)), format!("{mm:.4} mm")).clicked() {
                        apply(t, idx, |s| s.lineweight = Some(h));
                        changed = true;
                    }
                }
            });
            with_label(r.response, label);
            changed
        }
        Prop::End => match choice(ui, salt, label, width, common(t, idx, |s| s.end), &ENDS, |v| end_name(v).to_string()) {
            Some(v) => {
                apply(t, idx, |s| s.end = v);
                true
            }
            None => false,
        },
        Prop::Join => match choice(ui, salt, label, width, common(t, idx, |s| s.join), &JOINS, |v| join_name(v).to_string()) {
            Some(v) => {
                apply(t, idx, |s| s.join = v);
                true
            }
            None => false,
        },
        Prop::Fill => match choice(ui, salt, label, width, common(t, idx, |s| s.fill), &FILLS, |v| fill_name(v).to_string()) {
            Some(v) => {
                apply(t, idx, |s| s.fill = v);
                true
            }
            None => false,
        },
    }
}

/// The swatch of a style in the lists: its index colour in a colour-dependent table.
fn style_swatch(t: &PlotStyleTable, i: usize) -> Option<Rgb> {
    if t.is_color_dependent() { u8::try_from(i + 1).ok().map(cadcraft_color::aci_rgb) } else { t.styles.get(i).and_then(|s| s.color) }
}

/// Table View: one column per style, one row per property; only the columns in view are drawn.
fn table_view(ui: &mut egui::Ui, e: &mut Editor, linetypes: &[String]) {
    let n = e.table.styles.len();
    let total = vec2(LABEL_W + COL_W * n as f32, ROW_H * (PROPS.len() as f32 + 1.0) + 8.0);
    egui::ScrollArea::both().id_salt("pste_table").auto_shrink([false, false]).show_viewport(ui, |ui, vp| {
        let (_, outer) = ui.allocate_exact_size(total, Sense::hover());
        let origin = outer.rect.min;
        let first = ((vp.min.x - LABEL_W).max(0.0) / COL_W).floor() as usize;
        let last = (((vp.max.x - LABEL_W).max(0.0) / COL_W).ceil() as usize + 1).min(n);
        let t = Tokens::get();
        for i in first..last {
            let x = origin.x + LABEL_W + COL_W * i as f32;
            let head = egui::Rect::from_min_size(egui::pos2(x, origin.y), vec2(COL_W - 6.0, ROW_H));
            ui.scope_builder(egui::UiBuilder::new().max_rect(head), |ui| {
                ui.horizontal(|ui| {
                    swatch(ui, style_swatch(&e.table, i), 12.0);
                    ui.label(RichText::new(e.table.styles[i].name.clone()).strong());
                });
            });
            for (r, p) in PROPS.iter().enumerate().skip(1) {
                let cell = egui::Rect::from_min_size(egui::pos2(x, origin.y + ROW_H * (r as f32)), vec2(COL_W - 6.0, ROW_H));
                let salt = egui::Id::unique(("pste_cell", i));
                ui.scope_builder(egui::UiBuilder::new().max_rect(cell), |ui| {
                    if prop_ui(ui, e, *p, &[i], linetypes, Field { width: COL_W - 10.0, salt, label: None }) {
                        e.dirty = true;
                    }
                });
            }
        }
        // Row labels stay at the left edge of the view.
        let lx = origin.x + vp.min.x;
        let bg = egui::Rect::from_min_size(egui::pos2(lx, origin.y), vec2(LABEL_W, total.y));
        ui.painter().rect_filled(bg, 0.0, ui.visuals().panel_fill);
        for (r, p) in PROPS.iter().enumerate() {
            let pos = egui::pos2(lx + 4.0, origin.y + ROW_H * (r as f32) + 4.0);
            ui.painter().text(pos, egui::Align2::LEFT_TOP, prop_label(*p), egui::FontId::proportional(13.0), t.text);
        }
    });
}

/// Form View: the style list (multi-select) and the properties of the selection.
fn form_view(ui: &mut egui::Ui, e: &mut Editor, linetypes: &[String]) {
    let t = Tokens::get();
    let n = e.table.styles.len();
    e.selected.retain(|&i| i < n);
    // Ctrl+A over the editor selects every style (the command line keeps the keyboard focus, so
    // the pointer says which one the user means).
    if pointer_over(ui.ctx()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
        e.selected = (0..n).collect();
    }
    let h = ui.available_height();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(190.0);
            ui.label(RichText::new(crate::tl!("Plot styles:")).strong());
            let row_h = 20.0;
            egui::Frame::group(ui.style()).inner_margin(2.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("pste_list").max_height(h - 70.0).auto_shrink([false, false]).show_rows(
                    ui,
                    row_h,
                    n,
                    |ui, range| {
                        // Rows exactly `row_h` tall, so the rows drawn are the rows in view.
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for i in range {
                            let on = e.selected.contains(&i);
                            let r = ui
                                .horizontal(|ui| {
                                    swatch(ui, style_swatch(&e.table, i), 12.0);
                                    ui.add_sized(vec2(160.0, row_h), egui::Button::selectable(on, e.table.styles[i].name.as_str()))
                                })
                                .inner;
                            if r.clicked() {
                                let m = ui.input(|i| i.modifiers);
                                select_click(e, i, m.command, m.shift);
                            }
                        }
                    },
                );
            });
            ui.horizontal(|ui| {
                if ui.small_button(crate::tl!("Select all")).clicked() {
                    e.selected = (0..n).collect();
                }
                if ui.small_button(crate::tl!("Select none")).clicked() {
                    e.selected.clear();
                }
            });
            ui.label(
                RichText::new(crate::tl!("Ctrl+click adds or removes a style, Shift+click a range, Ctrl+A selects all.")).small().color(t.text_faint),
            );
            if e.table.kind == PlotStyleKind::Named {
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut e.new_style).desired_width(110.0).hint_text(crate::tl!("Style name")));
                    let name = e.new_style.trim().to_string();
                    let ok =
                        !name.is_empty() && !e.table.styles.iter().any(|s| s.name.eq_ignore_ascii_case(&name)) && n < cadcraft_doc::MAX_NAMED_STYLES;
                    if ui.add_enabled(ok, egui::Button::new(crate::tl!("Add Style"))).clicked() {
                        e.table.styles.push(PlotStyle::object(&name));
                        e.selected = vec![e.table.styles.len() - 1];
                        e.new_style.clear();
                        e.dirty = true;
                    }
                });
                let normal = e.selected.iter().any(|&i| e.table.styles[i].name.eq_ignore_ascii_case(cadcraft_doc::NORMAL_STYLE));
                if ui.add_enabled(!e.selected.is_empty() && !normal, egui::Button::new(crate::tl!("Delete Style"))).clicked() {
                    let mut del = e.selected.clone();
                    del.sort_unstable();
                    for i in del.into_iter().rev() {
                        e.table.styles.remove(i);
                    }
                    e.selected = vec![0];
                    e.dirty = true;
                }
            }
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.label(RichText::new(crate::tl!("Properties")).strong());
            let idx = e.selected.clone();
            if idx.is_empty() {
                ui.label(RichText::new(crate::tl!("Select one or more plot styles.")).color(t.text_dim));
                return;
            }
            egui::ScrollArea::vertical().id_salt("pste_props").auto_shrink([false, true]).show(ui, |ui| {
                egui::Grid::new("pste_form").num_columns(2).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
                    for p in PROPS {
                        let l = ui.label(prop_label(p)).id;
                        if prop_ui(ui, e, p, &idx, linetypes, Field { width: 220.0, salt: egui::Id::unique("pste_form_props"), label: Some(l) }) {
                            e.dirty = true;
                        }
                        ui.end_row();
                    }
                });
                ui.add_space(8.0);
                if ui.button(crate::tl!("Edit Lineweights...")).clicked() {
                    e.lineweights = Some((e.table.lineweights(), false, None));
                }
            });
        });
    });
}

/// A click on style `i` of the list: plain picks it alone, Ctrl toggles it, Shift picks the
/// range from the anchor (added to the selection with Ctrl+Shift).
pub fn select_click(e: &mut Editor, i: usize, ctrl: bool, shift: bool) {
    match (ctrl, shift, e.anchor) {
        (_, true, Some(a)) => {
            let (lo, hi) = (a.min(i), a.max(i));
            if !ctrl {
                e.selected.clear();
            }
            for j in lo..=hi {
                if !e.selected.contains(&j) {
                    e.selected.push(j);
                }
            }
        }
        (true, _, _) => {
            if let Some(p) = e.selected.iter().position(|&j| j == i) {
                e.selected.remove(p);
            } else {
                e.selected.push(i);
            }
            e.anchor = Some(i);
        }
        _ => {
            e.selected = vec![i];
            e.anchor = Some(i);
        }
    }
    e.selected.sort_unstable();
}

/// Save As: a name for the copy (.ctb/.stb kept), replacing an existing one only when confirmed.
fn save_as_window(ctx: &egui::Context, e: &mut Editor) -> Option<Outcome> {
    let (mut name, confirmed) = e.save_as.clone()?;
    let ext = if e.table.is_color_dependent() { ".ctb" } else { ".stb" };
    let mut out = None;
    let mut open = true;
    let mut cancel = false;
    egui::Window::new(crate::tl!("Save As")).id(egui::Id::unique("pste_save_as")).open(&mut open).collapsible(false).resizable(false).show(
        ctx,
        |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(crate::tl!("File name"));
                ui.add(egui::TextEdit::singleline(&mut name).desired_width(220.0)).labelled_by(l.id);
            });
            let mut full = name.trim().to_string();
            if !full.to_ascii_lowercase().ends_with(ext) {
                full = format!("{}{ext}", full.trim_end_matches(".ctb").trim_end_matches(".stb"));
            }
            ui.label(RichText::new(crate::tf!("Saves as {name}", name = full)).small());
            let ok = cadcraft_engine::cmd::plot_styles::folder::valid_name(&full);
            ui.horizontal(|ui| {
                let label =
                    if confirmed || e.message.as_deref().is_some_and(|m| m.contains("Replace")) { crate::tl!("Replace") } else { crate::tl!("Save") };
                if ui.add_enabled(ok, egui::Button::new(label)).clicked() {
                    if label == crate::tl!("Replace") {
                        e.save_as = Some((full.clone(), true));
                    }
                    out = Some(Outcome::Save { name: full.clone(), close: false });
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    cancel = true;
                }
            });
        },
    );
    if !open || cancel {
        e.save_as = None;
        e.message = None;
    } else if out.is_none() {
        e.save_as = Some((name, confirmed));
    }
    out
}

/// Edit Lineweights: change the values the table offers; styles using a changed value follow it.
fn lineweights_window(ctx: &egui::Context, e: &mut Editor) {
    let Some((mut list, mut inches, mut editing)) = e.lineweights.clone() else { return };
    let mut open = true;
    let mut done: Option<bool> = None;
    egui::Window::new(crate::tl!("Edit Lineweights"))
        .id(egui::Id::unique("pste_lineweights"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(crate::tl!("Lineweights:"));
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                egui::Grid::new("pste_lw").num_columns(2).striped(true).show(ui, |ui| {
                    ui.label(RichText::new(crate::tl!("Value")).strong());
                    ui.label(RichText::new(crate::tl!("In Use")).strong());
                    ui.end_row();
                    for (i, mm) in list.iter_mut().enumerate() {
                        let h = (*mm * 100.0).round() as u16;
                        let in_use = e.table.styles.iter().any(|s| s.lineweight == Some(h));
                        if editing == Some(i) {
                            let mut v = if inches { *mm / 25.4 } else { *mm };
                            let max = if inches { 2.11 / 25.4 } else { 2.11 };
                            if ui.add(egui::DragValue::new(&mut v).range(0.0..=max).speed(0.001).max_decimals(4)).changed() {
                                *mm = if inches { v * 25.4 } else { v };
                            }
                        } else if ui.selectable_label(false, if inches { format!("{:.4}\"", *mm / 25.4) } else { format!("{:.4} mm", *mm) }).clicked()
                        {
                            editing = Some(i);
                        }
                        ui.label(if in_use { "✓" } else { "" });
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(crate::tl!("Units for listing"));
                ui.radio_value(&mut inches, true, crate::tl!("Inches"));
                ui.radio_value(&mut inches, false, crate::tl!("Millimeters (mm)"));
            });
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("Sort Lineweights")).clicked() {
                    list.sort_by(f64::total_cmp);
                    editing = None;
                }
                if ui.button(crate::tl!("OK")).clicked() {
                    done = Some(true);
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    done = Some(false);
                }
            });
        });
    match done {
        Some(true) => {
            // Styles keep their place in the list: a changed value moves them with it.
            let old = e.table.lineweights();
            for (o, n) in old.iter().zip(&list) {
                let (oh, nh) = ((o * 100.0).round() as u16, (n * 100.0).round() as u16);
                if oh != nh {
                    for s in &mut e.table.styles {
                        if s.lineweight == Some(oh) {
                            s.lineweight = Some(nh);
                        }
                    }
                }
            }
            e.table.lineweights_mm = list;
            e.lineweights = None;
            e.dirty = true;
        }
        Some(false) => e.lineweights = None,
        None if !open => e.lineweights = None,
        None => e.lineweights = Some((list, inches, editing)),
    }
}

/// Select Color: an index colour grid or a true colour, for every selected style.
fn color_window(ctx: &egui::Context, e: &mut Editor) {
    let Some((mut rgb, mut aci)) = e.pick_color else { return };
    let mut open = true;
    let mut done: Option<bool> = None;
    egui::Window::new(crate::tl!("Select Color")).id(egui::Id::unique("pste_color")).open(&mut open).collapsible(false).resizable(false).show(
        ctx,
        |ui| {
            ui.label(RichText::new(crate::tl!("Index Color")).strong());
            let cell = 13.0;
            egui::Grid::new("pste_aci").spacing(vec2(1.0, 1.0)).show(ui, |ui| {
                for row in 0..10u16 {
                    for col in 0..24u16 {
                        let i = 10 + row + col * 10;
                        if i > 249 {
                            continue;
                        }
                        let i = i as u8;
                        let c = cadcraft_color::aci_rgb(i);
                        let (r, resp) = ui.allocate_exact_size(vec2(cell, cell), Sense::click());
                        ui.painter().rect_filled(r, 0.0, c32(c));
                        if aci == Some(i) {
                            ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(2.0, Color32::WHITE), egui::StrokeKind::Inside);
                        }
                        if resp.on_hover_text(crate::tf!("Index color: {i}", i = i)).clicked() {
                            aci = Some(i);
                            rgb = c;
                        }
                    }
                    ui.end_row();
                }
            });
            ui.horizontal(|ui| {
                for i in (1..=9u8).chain(250..=255) {
                    let c = cadcraft_color::aci_rgb(i);
                    let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::click());
                    ui.painter().rect_filled(r, 0.0, c32(c));
                    if aci == Some(i) {
                        ui.painter().rect_stroke(r, 0.0, egui::Stroke::new(2.0, Color32::GRAY), egui::StrokeKind::Inside);
                    }
                    if resp.on_hover_text(crate::tf!("Index color: {i}", i = i)).clicked() {
                        aci = Some(i);
                        rgb = c;
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::tl!("True Color")).strong());
                let mut a = [rgb.0, rgb.1, rgb.2];
                if ui.color_edit_button_srgb(&mut a).changed() {
                    rgb = Rgb(a[0], a[1], a[2]);
                    aci = None;
                }
                ui.label(format!("{},{},{}", rgb.0, rgb.1, rgb.2));
            });
            ui.horizontal(|ui| {
                if ui.button(crate::tl!("OK")).clicked() {
                    done = Some(true);
                }
                if ui.button(crate::tl!("Cancel")).clicked() {
                    done = Some(false);
                }
            });
        },
    );
    match done {
        Some(true) => {
            let idx = e.selected.clone();
            apply(&mut e.table, &idx, |s| s.color = Some(rgb));
            e.pick_color = None;
            e.dirty = true;
        }
        Some(false) => e.pick_color = None,
        None if !open => e.pick_color = None,
        None => e.pick_color = Some((rgb, aci)),
    }
}

/// The STYLESMANAGER `put` parameters Save & Close sends for `e` (for tests and scripts).
pub fn put_params(e: &Editor, folder: bool) -> Value {
    json!({ "action": "put", "name": e.opened, "table": e.table, "replace": true, "folder": folder })
}

#[cfg(test)]
mod ui_tests;

#[cfg(test)]
mod tests {
    use super::*;

    fn ctb() -> Editor {
        Editor::new(PlotStyleTable::color_dependent("office.ctb", "", |_| None), "test".into())
    }

    /// AutoCAD's "leave green alone": select all, Ctrl+click Green (3) off, Color = Black.
    #[test]
    fn everything_black_but_green() {
        let mut e = ctb();
        e.selected = (0..255).collect();
        e.anchor = Some(0);
        select_click(&mut e, 2, true, false);
        assert_eq!(e.selected.len(), 254);
        assert!(!e.selected.contains(&2));
        let idx = e.selected.clone();
        apply(&mut e.table, &idx, |s| s.color = Some(Rgb(0, 0, 0)));
        assert_eq!(e.table.styles[2].color, None, "Color_3 (green) keeps the object's colour");
        assert!(e.table.styles.iter().enumerate().all(|(i, s)| i == 2 || s.color == Some(Rgb(0, 0, 0))));
        let p = put_params(&e, false);
        assert_eq!(p["table"]["styles"][2].get("color"), None);
        assert_eq!(p["table"]["styles"][0]["color"], "#000000");
    }

    #[test]
    fn clicks_select_like_a_list() {
        let mut e = ctb();
        select_click(&mut e, 5, false, false);
        assert_eq!(e.selected, vec![5]);
        select_click(&mut e, 9, false, true);
        assert_eq!(e.selected, (5..=9).collect::<Vec<_>>());
        select_click(&mut e, 7, true, false);
        assert_eq!(e.selected, vec![5, 6, 8, 9]);
        select_click(&mut e, 20, true, false);
        select_click(&mut e, 22, true, true);
        assert_eq!(e.selected, vec![5, 6, 8, 9, 20, 21, 22]);
        select_click(&mut e, 1, false, false);
        assert_eq!(e.selected, vec![1]);
    }

    #[test]
    fn common_values_show_blank_when_they_differ() {
        let mut e = ctb();
        e.table.styles[1].screening = 40;
        assert_eq!(common(&e.table, &[0, 2], |s| s.screening), Some(100));
        assert_eq!(common(&e.table, &[0, 1], |s| s.screening), None);
        assert_eq!(color_text(Some(Rgb(0, 255, 0))), "Green");
        assert_eq!(color_text(None), "Use object color");
        assert_eq!(color_text(Some(Rgb(1, 2, 3))), "1,2,3");
    }
}
