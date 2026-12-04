//! Plot styles: PLOTSTYLE (an object's or the current named plot style) and STYLESMANAGER (the
//! plot style tables: list, view, create, edit, delete, load and save in our own file format).
//!
//! Tables the drawing keeps live in `Drawing::plot_style_tables` and are saved with it; they
//! shadow built-in tables of the same name. Editing a built-in table stores an edited copy in
//! the drawing.
//!
//! Like AutoCAD's Plot Styles folder, tables can also be kept as files in the `plotstyles`
//! folder of the CADCraft settings directory, offered to every drawing. A folder table chosen
//! for a layout is copied into the drawing, so the drawing plots the same anywhere.

use cadcraft_doc::{Drawing, PlotStyle, PlotStyleKind, PlotStyleTable};
use serde_json::{Value, json};

use super::super::targets;
use super::{CommandSpec, Result, Session, bad, str_param};

pub fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("plotstyle", "Plot Style...", run_plotstyle)
            .menu(&["Format", "Plot Style..."])
            .params(
                "{name?: \"ByLayer\"|\"ByBlock\"|style name, handles?|handle? (default: the selection; nothing selected sets the current plot style for new objects, CPLOTSTYLE)} (no name: reports the current style and the named styles)",
            ),
        CommandSpec::new("stylesmanager", "Plot Style Manager...", run_stylesmanager)
            .menu(&["File", "Plot Styles..."])
            .params(
                "{action?: list (default)|get|new|set|put|delete|load|save, name?: table (\"x.ctb\"/\"x.stb\"), kind?: colorDependent|named (new), from?: table to copy (new), description?, style?: {name, color?: \"#rrggbb\"|null, grayscale?, dither?, screening?: 0-100, pen?: \"automatic\"|1-32, virtualPen?: \"automatic\"|1-255, linetype?: name|null, adaptive?, lineweight?: mm|null, end?, join?, fill?, description?} (set), colors?: [1-255] | styles?: [name] (set: `style`'s properties, without its name, on every one), applyGlobalScale?, globalScale?, lineweights?: [mm] (set), removeStyle?: name (set, named tables), table?: whole table (put; `name` renames it, `replace: false` refuses an existing name), path? (load/save; save without one returns `text`), text? (load)}",
            ),
    ]
}

// ---------- PLOTSTYLE ----------

/// The style names an object can be given: those of the named tables the layouts use, else of
/// every named table the drawing can use.
fn named_styles(d: &Drawing) -> Vec<String> {
    let mut used: Vec<PlotStyleTable> =
        d.layouts.iter().filter_map(|l| cadcraft_doc::plot_style_table(d, &l.page.plot_style_table)).filter(|t| !t.is_color_dependent()).collect();
    if used.is_empty() {
        used = cadcraft_doc::plot_style_table_names(d)
            .iter()
            .filter_map(|n| cadcraft_doc::plot_style_table(d, n))
            .filter(|t| !t.is_color_dependent())
            .collect();
    }
    let mut out: Vec<String> = Vec::new();
    for s in used.iter().flat_map(|t| t.styles.iter()) {
        if !out.iter().any(|n| n.eq_ignore_ascii_case(&s.name)) {
            out.push(s.name.clone());
        }
    }
    out
}

/// A plot style property value: `ByLayer`, `ByBlock` or a style name (at most 255 characters).
fn style_value(cmd: &str, v: &str) -> Result<String> {
    let v = v.trim();
    if v.is_empty() {
        return Err(bad(cmd, "the plot style name is empty"));
    }
    Ok(if v.eq_ignore_ascii_case("bylayer") {
        "ByLayer".into()
    } else if v.eq_ignore_ascii_case("byblock") {
        "ByBlock".into()
    } else {
        v.chars().take(255).collect()
    })
}

fn run_plotstyle(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "plotstyle";
    let Some(name) = p.get("name") else {
        let d = s.doc()?;
        return Ok(json!({ "current": d.header.str("CPLOTSTYLE", "ByLayer"), "styles": named_styles(d) }));
    };
    let name = style_value(cmd, name.as_str().ok_or_else(|| bad(cmd, "`name` must be a plot style name"))?)?;
    let handles = targets(s, p)?;
    if handles.is_empty() {
        s.doc_mut()?.header.set_str("CPLOTSTYLE", &name);
        return Ok(json!({ "current": name }));
    }
    let mut changed = 0usize;
    for h in &handles {
        if super::super::curves::is_locked(s, *h) {
            continue;
        }
        let d = s.doc_mut()?;
        if d.entity(*h).is_none() {
            return Err(bad(cmd, format!("no object {}", h.hex())));
        }
        d.modify_entity(*h, |e| e.common.plot_style = name.clone())?;
        changed += 1;
    }
    Ok(json!({ "changed": changed, "plotStyle": name }))
}

// ---------- STYLESMANAGER ----------

fn table_summary(d: &Drawing, t: &PlotStyleTable) -> Value {
    let in_drawing = d.plot_style_tables.iter().any(|x| x.name.eq_ignore_ascii_case(&t.name));
    let in_folder = folder::names().iter().any(|n| n.eq_ignore_ascii_case(&t.name));
    json!({
        "inFolder": in_folder,
        "name": t.name,
        "description": t.description,
        "kind": if t.is_color_dependent() { "colorDependent" } else { "named" },
        "styles": t.styles.len(),
        "inDrawing": in_drawing,
        "builtin": PlotStyleTable::builtin(&t.name).is_some() && !in_drawing,
    })
}

fn table_name(cmd: &str, p: &Value) -> Result<String> {
    let n = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()).ok_or_else(|| bad(cmd, "`name` (the table) is required"))?;
    Ok(n.chars().take(255).collect())
}

/// The table `name` as the drawing sees it: its own, then the Plot Styles folder's, then a
/// built-in one.
fn find_table(cmd: &str, d: &Drawing, name: &str) -> Result<PlotStyleTable> {
    if let Some(t) = d.plot_style_tables.iter().find(|t| t.name.eq_ignore_ascii_case(name.trim())) {
        return Ok(t.clone());
    }
    folder::read(name).or_else(|| cadcraft_doc::plot_style_table(d, name)).ok_or_else(|| bad(cmd, format!("no plot style table `{name}`")))
}

/// The table `name` as the drawing sees it (see [`find_table`]); `None` when there is none.
pub fn find(d: &Drawing, name: &str) -> Option<PlotStyleTable> {
    find_table("stylesmanager", d, name).ok()
}

/// Every table a drawing can use: its own, the Plot Styles folder's, then the built-in ones,
/// each name once (the first wins).
pub fn table_names(d: &Drawing) -> Vec<String> {
    let mut v: Vec<String> = d.plot_style_tables.iter().map(|t| t.name.clone()).collect();
    for n in folder::names().into_iter().chain(cadcraft_doc::BUILTIN_PLOT_STYLE_TABLES.iter().map(|b| (*b).to_string())) {
        if !v.iter().any(|x| x.eq_ignore_ascii_case(&n)) {
            v.push(n);
        }
    }
    v
}

/// The table `name` for a layout: copied into the drawing first when only the Plot Styles
/// folder has it, so plots and "Display plot styles" find it. True when it was copied.
pub fn adopt(d: &mut Drawing, name: &str) -> bool {
    if cadcraft_doc::no_plot_style_table(name) || d.plot_style_tables.iter().any(|t| t.name.eq_ignore_ascii_case(name.trim())) {
        return false;
    }
    match folder::read(name) {
        Some(t) => {
            d.plot_style_tables.push(t);
            true
        }
        None => false,
    }
}

/// The Plot Styles folder (`<settings>/plotstyles`): one file per table, named as the table
/// (`office.ctb`), in our JSON format. Missing folder = no tables; unreadable files are skipped.
pub mod folder {
    use cadcraft_doc::PlotStyleTable;

    /// Most tables listed.
    const MAX_TABLES: usize = 500;

    /// The Plot Style Table Search Path (Options ▸ Files), else `<settings>/plotstyles`.
    #[cfg(not(target_arch = "wasm32"))]
    fn dir() -> Option<std::path::PathBuf> {
        crate::user_folders::effective(crate::user_folders::Folder::PlotStyles)
    }

    /// The folder's path, where there is one.
    pub fn path() -> Option<std::path::PathBuf> {
        #[cfg(not(target_arch = "wasm32"))]
        return dir();
        #[cfg(target_arch = "wasm32")]
        None
    }

    /// Whether this build has a Plot Styles folder (a settings directory on a desktop).
    pub fn available() -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        return dir().is_some();
        #[cfg(target_arch = "wasm32")]
        false
    }

    /// A plain table file name: ends in .ctb or .stb, no separators or parent references.
    pub fn valid_name(n: &str) -> bool {
        let l = n.to_ascii_lowercase();
        (l.ends_with(".ctb") || l.ends_with(".stb"))
            && n.len() > 4
            && n.len() <= 255
            && !n.starts_with('.')
            && !n.contains(['/', '\\', ':', '\0'])
            && n.trim() == n
    }

    /// The tables in the folder.
    pub fn names() -> Vec<String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(d) = dir() else { return Vec::new() };
            if crate::file_access::check_read(&d).is_err() {
                return Vec::new();
            }
            let Ok(rd) = std::fs::read_dir(d) else { return Vec::new() };
            let mut v: Vec<String> = rd.filter_map(|e| e.ok()?.file_name().into_string().ok()).filter(|n| valid_name(n)).take(MAX_TABLES).collect();
            v.sort_by_key(|n| n.to_ascii_lowercase());
            v
        }
        #[cfg(target_arch = "wasm32")]
        Vec::new()
    }

    /// The folder's table `name`, if it has a readable one.
    pub fn read(name: &str) -> Option<PlotStyleTable> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let name = name.trim();
            let file = names().into_iter().find(|n| n.eq_ignore_ascii_case(name))?;
            let p = dir()?.join(&file);
            crate::file_access::check_read(&p).ok()?;
            let bytes = crate::capped_read::read_capped(&p, cadcraft_doc::MAX_TABLE_FILE).ok()?;
            let mut t = PlotStyleTable::from_file_text(std::str::from_utf8(&bytes).ok()?).ok()?;
            t.name = file;
            Some(t.sanitized())
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = name;
            None
        }
    }

    /// Save `t` in the folder as `t.name`.
    pub fn write(t: &PlotStyleTable) -> std::result::Result<std::path::PathBuf, String> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !valid_name(&t.name) {
                return Err(format!("`{}` is not a plot style table file name", t.name));
            }
            let d = dir().ok_or_else(|| "there is no settings folder for plot style tables".to_string())?;
            let p = d.join(&t.name);
            crate::file_access::check_write(&p)?;
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            crate::atomic_write::write_atomic(&p, t.to_file_text().as_bytes()).map_err(|e| format!("{}: {e}", t.name))?;
            Ok(p)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = t;
            Err("there is no Plot Styles folder in the browser".into())
        }
    }
}

/// Store `t` in the drawing, replacing a table of the same name.
fn store(d: &mut Drawing, t: PlotStyleTable) {
    match d.plot_style_tables.iter_mut().find(|x| x.name.eq_ignore_ascii_case(&t.name)) {
        Some(x) => *x = t,
        None => d.plot_style_tables.push(t),
    }
}

/// Apply the fields present in `v` to style `st`.
fn edit_style(cmd: &str, st: &mut PlotStyle, v: &Value) -> Result<()> {
    let opt_str = |k: &str| -> Result<Option<Option<String>>> {
        match v.get(k) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(None)),
            Some(Value::String(s)) if s.trim().is_empty() || s.eq_ignore_ascii_case("object") => Ok(Some(None)),
            Some(Value::String(s)) => Ok(Some(Some(s.trim().chars().take(255).collect()))),
            Some(_) => Err(bad(cmd, format!("`{k}` must be a string or null"))),
        }
    };
    if let Some(c) = opt_str("color")? {
        st.color = match c {
            None => None,
            Some(h) => {
                Some(cadcraft_color::Rgb::parse_hex(h.trim_start_matches('#')).ok_or_else(|| bad(cmd, "`color` must be \"#rrggbb\" or null"))?)
            }
        };
    }
    if let Some(lt) = opt_str("linetype")? {
        st.linetype = lt;
    }
    if let Some(d) = opt_str("description")? {
        st.description = d.unwrap_or_default();
    }
    if let Some(g) = v.get("grayscale") {
        st.grayscale = g.as_bool().ok_or_else(|| bad(cmd, "`grayscale` must be true or false"))?;
    }
    if let Some(sc) = v.get("screening") {
        let n = sc.as_f64().filter(|n| n.is_finite() && (0.0..=100.0).contains(n)).ok_or_else(|| bad(cmd, "`screening` must be 0 to 100"))?;
        st.screening = n.round() as u8;
    }
    match v.get("lineweight") {
        None => {}
        Some(Value::Null) => st.lineweight = None,
        Some(Value::String(s)) if s.eq_ignore_ascii_case("object") => st.lineweight = None,
        Some(w) => {
            let mm = w
                .as_f64()
                .filter(|n| n.is_finite() && (0.0..=2.11).contains(n))
                .ok_or_else(|| bad(cmd, "`lineweight` must be 0 to 2.11 mm or null"))?;
            st.lineweight = Some((mm * 100.0).round() as u16);
        }
    }
    fn field<T: serde::de::DeserializeOwned>(cmd: &str, v: &Value, k: &str, msg: &str) -> Result<Option<T>> {
        v.get(k).map(|x| serde_json::from_value(x.clone()).map_err(|_| bad(cmd, msg))).transpose()
    }
    if let Some(e) = field(cmd, v, "end", "`end` must be object, butt, square, round or diamond")? {
        st.end = e;
    }
    if let Some(j) = field(cmd, v, "join", "`join` must be object, miter, bevel, round or diamond")? {
        st.join = j;
    }
    if let Some(f) = field(
        cmd,
        v,
        "fill",
        "`fill` must be object, solid, checkerboard, crosshatch, diamonds, horizontalBars, slantLeft, slantRight, squareDots or verticalBars",
    )? {
        st.fill = f;
    }
    let flag = |k: &str| -> Result<Option<bool>> {
        v.get(k).map(|x| x.as_bool().ok_or_else(|| bad(cmd, format!("`{k}` must be true or false")))).transpose()
    };
    if let Some(b) = flag("dither")? {
        st.dither = b;
    }
    if let Some(b) = flag("adaptive")? {
        st.adaptive = b;
    }
    // Pen numbers: 0 or "automatic" = Automatic.
    let pen = |k: &str, max: u16| -> Result<Option<u16>> {
        match v.get(k) {
            None => Ok(None),
            Some(Value::Null) => Ok(Some(0)),
            Some(Value::String(s)) if s.trim().eq_ignore_ascii_case("automatic") => Ok(Some(0)),
            Some(x) => x
                .as_f64()
                .filter(|n| n.is_finite() && n.fract() == 0.0 && (0.0..=f64::from(max)).contains(n))
                .map(|n| Some(n as u16))
                .ok_or_else(|| bad(cmd, format!("`{k}` must be \"automatic\" or 1 to {max}"))),
        }
    };
    if let Some(n) = pen("pen", 32)? {
        st.pen = n;
    }
    if let Some(n) = pen("virtualPen", 255)? {
        st.virtual_pen = n;
    }
    Ok(())
}

/// The styles a bulk edit names: `colors` (index colours 1..=255 of a colour-dependent table) or
/// `styles` (style names), as the editor's Form View sends its multi-selection.
fn bulk_targets(cmd: &str, t: &PlotStyleTable, p: &Value) -> Result<Option<Vec<usize>>> {
    if let Some(cs) = p.get("colors") {
        if !t.is_color_dependent() {
            return Err(bad(cmd, "`colors` names styles of a colour-dependent table; use `styles` for a named table"));
        }
        let a = cs.as_array().ok_or_else(|| bad(cmd, "`colors` is an array of index colours 1 to 255"))?;
        let mut out = Vec::new();
        for c in a {
            let i = c.as_u64().filter(|i| (1..=255).contains(i)).ok_or_else(|| bad(cmd, "`colors` is an array of index colours 1 to 255"))?;
            out.push(i as usize - 1);
        }
        return Ok(Some(out));
    }
    if let Some(ns) = p.get("styles") {
        let a = ns.as_array().ok_or_else(|| bad(cmd, "`styles` is an array of style names"))?;
        let mut out = Vec::new();
        for n in a {
            let n = n.as_str().map(str::trim).ok_or_else(|| bad(cmd, "`styles` is an array of style names"))?;
            let i =
                t.styles.iter().position(|x| x.name.eq_ignore_ascii_case(n)).ok_or_else(|| bad(cmd, format!("`{}` has no style `{n}`", t.name)))?;
            out.push(i);
        }
        return Ok(Some(out));
    }
    Ok(None)
}

/// The table-wide settings of the General tab and Edit Lineweights: `applyGlobalScale`,
/// `globalScale`, `lineweights` (mm; [] = the standard list).
fn edit_table(cmd: &str, t: &mut PlotStyleTable, p: &Value) -> Result<()> {
    if let Some(b) = p.get("applyGlobalScale") {
        t.apply_global_scale = b.as_bool().ok_or_else(|| bad(cmd, "`applyGlobalScale` must be true or false"))?;
    }
    if let Some(g) = p.get("globalScale") {
        t.global_scale = g.as_f64().filter(|g| g.is_finite() && *g > 0.0).ok_or_else(|| bad(cmd, "`globalScale` must be above 0"))?;
    }
    if let Some(l) = p.get("lineweights") {
        let a = l.as_array().ok_or_else(|| bad(cmd, "`lineweights` is an array of millimetres (0 to 2.11)"))?;
        let mut v = Vec::new();
        for w in a {
            v.push(
                w.as_f64()
                    .filter(|w| w.is_finite() && (0.0..=2.11).contains(w))
                    .ok_or_else(|| bad(cmd, "`lineweights` is an array of millimetres (0 to 2.11)"))?,
            );
        }
        t.lineweights_mm = v;
    }
    Ok(())
}

/// List, read, change, load and export plot style tables; any file is held to the automation roots.
fn run_stylesmanager(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "stylesmanager";
    let action = str_param(p, "action").unwrap_or("list").to_ascii_lowercase();
    match action.as_str() {
        "list" => {
            let d = s.doc()?;
            let tables: Vec<Value> = table_names(d).iter().filter_map(|n| find_table(cmd, d, n).ok()).map(|t| table_summary(d, &t)).collect();
            Ok(json!({ "tables": tables }))
        }
        "get" => {
            let d = s.doc()?;
            let t = find_table(cmd, d, &table_name(cmd, p)?)?;
            let mut v = serde_json::to_value(&t).unwrap_or(Value::Null);
            if let (Some(o), Value::Object(sum)) = (v.as_object_mut(), table_summary(d, &t)) {
                o.insert("inDrawing".into(), sum.get("inDrawing").cloned().unwrap_or(Value::Null));
                o.insert("builtin".into(), sum.get("builtin").cloned().unwrap_or(Value::Null));
            }
            Ok(v)
        }
        "new" => {
            let mut name = table_name(cmd, p)?;
            let d = s.doc()?;
            let mut t = match str_param(p, "from") {
                Some(from) => find_table(cmd, d, from)?,
                None => {
                    let named = match str_param(p, "kind").map(str::to_ascii_lowercase).as_deref() {
                        None if name.to_ascii_lowercase().ends_with(".stb") => true,
                        None | Some("colordependent" | "ctb") => false,
                        Some("named" | "stb") => true,
                        Some(_) => return Err(bad(cmd, "`kind` must be colorDependent or named")),
                    };
                    if named { PlotStyleTable::named("", "", Vec::new()) } else { PlotStyleTable::color_dependent("", "", |_| None) }
                }
            };
            let ext = if t.is_color_dependent() { ".ctb" } else { ".stb" };
            let lower = name.to_ascii_lowercase();
            if !lower.ends_with(ext) {
                if lower.ends_with(".ctb") || lower.ends_with(".stb") {
                    return Err(bad(cmd, format!("a {} table's name ends in {ext}", if ext == ".ctb" { "colour-dependent" } else { "named" })));
                }
                name.push_str(ext);
            }
            if d.plot_style_tables.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                return Err(bad(cmd, format!("plot style table `{name}` already exists")));
            }
            t.name = name;
            if let Some(desc) = str_param(p, "description") {
                t.description = desc.chars().take(255).collect();
            }
            let t = t.sanitized();
            let summary_of = t.clone();
            store(s.doc_mut()?, t);
            Ok(table_summary(s.doc()?, &summary_of))
        }
        "set" => {
            let name = table_name(cmd, p)?;
            let mut t = find_table(cmd, s.doc()?, &name)?;
            if let Some(desc) = str_param(p, "description") {
                t.description = desc.chars().take(255).collect();
            }
            if let Some(rm) = str_param(p, "removeStyle") {
                if t.is_color_dependent() {
                    return Err(bad(cmd, "a colour-dependent table always has 255 styles"));
                }
                if rm.trim().eq_ignore_ascii_case(cadcraft_doc::NORMAL_STYLE) {
                    return Err(bad(cmd, "the Normal style can't be removed"));
                }
                let before = t.styles.len();
                t.styles.retain(|x| !x.name.eq_ignore_ascii_case(rm.trim()));
                if t.styles.len() == before {
                    return Err(bad(cmd, format!("`{name}` has no style `{rm}`")));
                }
            }
            edit_table(cmd, &mut t, p)?;
            let mut changed: Option<String> = None;
            if let Some(idx) = bulk_targets(cmd, &t, p)? {
                // One undoable edit of every named style (the Form View's multi-selection).
                let v = p.get("style").ok_or_else(|| bad(cmd, "`style` (the properties to set) is required with `colors` or `styles`"))?;
                if v.get("name").is_some() {
                    return Err(bad(cmd, "with `colors` or `styles`, `style` holds only the properties"));
                }
                for i in &idx {
                    if let Some(st) = t.styles.get_mut(*i) {
                        edit_style(cmd, st, v)?;
                    }
                }
                let t = t.sanitized();
                let out = json!({ "name": t.name, "changed": idx.len() });
                store(s.doc_mut()?, t);
                return Ok(out);
            }
            if let Some(v) = p.get("style") {
                let sname = v.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
                let sname = sname.ok_or_else(|| bad(cmd, "`style.name` is required"))?;
                // The name as it is stored (at most 255 characters, as `sanitized` cuts it, and
                // without a space the cut leaves at the end, which `sanitized` trims), so a long
                // name finds the style it was stored as and the reply finds the edited style.
                let cut: String = sname.chars().take(255).collect();
                let sname = cut.trim_end();
                changed = Some(sname.to_string());
                let idx = match t.styles.iter().position(|x| x.name.eq_ignore_ascii_case(sname)) {
                    Some(i) => i,
                    None if t.kind == PlotStyleKind::Named => {
                        if t.styles.len() >= cadcraft_doc::MAX_NAMED_STYLES {
                            return Err(bad(cmd, "the table has too many styles"));
                        }
                        t.styles.push(PlotStyle::object(sname));
                        t.styles.len() - 1
                    }
                    None => return Err(bad(cmd, format!("`{name}` has no style `{sname}` (colour-dependent styles are Color_1 to Color_255)"))),
                };
                if let Some(st) = t.styles.get_mut(idx) {
                    edit_style(cmd, st, v)?;
                }
            }
            let t = t.sanitized();
            // Only what changed, not the table (a colour-dependent one has 255 styles): the table's
            // name, the description if given, the edited style and the removed style's name.
            let mut out = json!({ "name": t.name });
            if let Some(o) = out.as_object_mut() {
                if str_param(p, "description").is_some() {
                    o.insert("description".into(), json!(t.description));
                }
                let edited = changed.and_then(|n| t.styles.iter().find(|x| x.name.eq_ignore_ascii_case(&n)));
                if let Some(e) = edited.and_then(|x| serde_json::to_value(x).ok()) {
                    o.insert("style".into(), e);
                }
                if let Some(r) = str_param(p, "removeStyle") {
                    o.insert("removedStyle".into(), json!(r.trim()));
                }
            }
            store(s.doc_mut()?, t);
            Ok(out)
        }
        // The Plot Style Table Editor's Save & Close / Apply (`put`: the whole table, edited in the
        // dialog) and Save As (`put` with a new `name`; `replace: false` refuses an existing one).
        "put" => {
            let v = p.get("table").ok_or_else(|| bad(cmd, "`table` (the whole table) is required"))?;
            let mut t: PlotStyleTable = serde_json::from_value(v.clone()).map_err(|e| bad(cmd, format!("bad `table`: {e}")))?;
            if let Some(n) = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
                t.name = n.chars().take(255).collect();
            }
            if t.name.trim().is_empty() {
                return Err(bad(cmd, "the table has no name"));
            }
            let ext = if t.is_color_dependent() { ".ctb" } else { ".stb" };
            let lower = t.name.trim().to_ascii_lowercase();
            if !lower.ends_with(ext) {
                if lower.ends_with(".ctb") || lower.ends_with(".stb") {
                    return Err(bad(cmd, format!("a {} table's name ends in {ext}", if ext == ".ctb" { "colour-dependent" } else { "named" })));
                }
                t.name = format!("{}{ext}", t.name.trim());
            }
            if p.get("replace").and_then(Value::as_bool) == Some(false) && table_names(s.doc()?).iter().any(|x| x.eq_ignore_ascii_case(t.name.trim()))
            {
                return Err(bad(cmd, format!("plot style table `{}` already exists", t.name.trim())));
            }
            let t = t.sanitized();
            // Save & Close also keeps the table in the Plot Styles folder (`folder: true`).
            let saved = if p.get("folder").and_then(Value::as_bool) == Some(true) { Some(folder::write(&t).map_err(|e| bad(cmd, e))?) } else { None };
            let summary_of = t.clone();
            store(s.doc_mut()?, t);
            let mut out = table_summary(s.doc()?, &summary_of);
            if let (Some(path), Some(o)) = (saved, out.as_object_mut()) {
                o.insert("inFolder".into(), json!(true));
                o.insert("path".into(), json!(path.to_string_lossy()));
            }
            Ok(out)
        }
        "delete" => {
            let name = table_name(cmd, p)?;
            let d = s.doc_mut()?;
            let before = d.plot_style_tables.len();
            d.plot_style_tables.retain(|t| !t.name.eq_ignore_ascii_case(&name));
            if d.plot_style_tables.len() == before {
                return Err(bad(cmd, format!("the drawing keeps no plot style table `{name}` (built-in tables can't be deleted)")));
            }
            Ok(json!({ "deleted": name }))
        }
        "load" => {
            let text = match (str_param(p, "text"), str_param(p, "path")) {
                (Some(t), _) => t.to_string(),
                (None, Some(_path)) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        crate::file_access::check_read(_path).map_err(|e| bad(cmd, e))?;
                        let bytes = crate::capped_read::read_capped(std::path::Path::new(_path), cadcraft_doc::MAX_TABLE_FILE)
                            .map_err(|e| bad(cmd, format!("{_path}: {e}")))?;
                        String::from_utf8(bytes).map_err(|e| bad(cmd, format!("{_path}: {e}")))?
                    }
                    #[cfg(target_arch = "wasm32")]
                    return Err(bad(cmd, "files can't be read here: pass `text`"));
                }
                (None, None) => return Err(bad(cmd, "`path` or `text` is required")),
            };
            let mut t = PlotStyleTable::from_file_text(&text).map_err(|e| bad(cmd, e))?;
            if let Some(n) = str_param(p, "name").map(str::trim).filter(|n| !n.is_empty()) {
                t.name = n.chars().take(255).collect();
            }
            if t.name.is_empty() {
                return Err(bad(cmd, "the table has no name: pass `name`"));
            }
            let out = table_summary(s.doc()?, &t);
            store(s.doc_mut()?, t);
            Ok(out)
        }
        "save" => {
            let name = table_name(cmd, p)?;
            let text = find_table(cmd, s.doc()?, &name)?.to_file_text();
            match str_param(p, "path") {
                None => Ok(json!({ "name": name, "text": text })),
                Some(_path) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        crate::file_access::check_write(_path).map_err(|e| bad(cmd, e))?;
                        crate::atomic_write::write_atomic(std::path::Path::new(_path), text.as_bytes())
                            .map_err(|e| bad(cmd, format!("{_path}: {e}")))?;
                        Ok(json!({ "name": name, "path": _path, "bytes": text.len() }))
                    }
                    #[cfg(target_arch = "wasm32")]
                    Err(bad(cmd, "files can't be written here: leave out `path` to get `text`"))
                }
            }
        }
        other => Err(bad(cmd, format!("unknown action `{other}` (list, get, new, set, put, delete, load, save)"))),
    }
}
