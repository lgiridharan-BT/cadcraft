// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! DesignCenter (ADCENTER, Tools ▸ DesignCenter): browse another drawing's named content (blocks,
//! layers, linetypes and text, dimension, table, multileader and multiline styles) and copy what
//! you pick into the current drawing, as AutoCAD's DesignCenter does.
//!
//! `adcenter {path}` lists the drawing's content, marking the names the current drawing already
//! has; `adcenter.add {path, kind, names}` copies definitions in one undo step. A name the drawing
//! already has keeps its own definition (it is reported as skipped), as when AutoCAD drags a
//! duplicate in. What a definition needs comes with it: a layer's linetype, a style's text style,
//! a dimension style's arrowhead blocks, a multiline style's linetypes, and for blocks the layers,
//! linetypes, styles and nested blocks their objects use.
//!
//! TOOLPALETTES is registered here too; the desktop app answers it.

use cadcraft_doc::Drawing;
use serde_json::{Value, json};

use super::library::{import_from, library_blocks, read_library_file};
use crate::cmd::{CommandSpec, always, bad, has_doc, str_param};
use crate::{Result, Session};

/// The kinds of content DesignCenter lists, in its order, with their labels.
pub const KINDS: [(&str, &str); 8] = [
    ("blocks", "Blocks"),
    ("dimStyles", "Dimstyles"),
    ("layers", "Layers"),
    ("linetypes", "Linetypes"),
    ("mleaderStyles", "Multileaderstyles"),
    ("mlineStyles", "Multilinestyles"),
    ("tableStyles", "Tablestyles"),
    ("textStyles", "Textstyles"),
];

/// Most names one ADCENTER.ADD call copies.
const MAX_NAMES: usize = 1000;

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new("adcenter", "DesignCenter", run_list)
            .menu(&["Tools", "DesignCenter"])
            .alias(&["dc", "adc", "dcenter"])
            .params("{path: DWG/DXF file} → {path, blocks: [{name, description, exists}], layers|linetypes|textStyles|dimStyles|tableStyles|mleaderStyles|mlineStyles: [{name, exists}]}")
            .enabled(always)
            .noundo(),
        CommandSpec::new("adcenter.add", "DesignCenter Add", run_add)
            .params("{path: DWG/DXF file, kind: \"blocks\"|\"layers\"|\"linetypes\"|\"textStyles\"|\"dimStyles\"|\"tableStyles\"|\"mleaderStyles\"|\"mlineStyles\", names: [name]} → {added: [name], skipped: [name] (already in the drawing)}")
            .enabled(has_doc),
        // The Tool Palettes live in the desktop interface (it keeps them with its preferences and
        // answers this command, typed or as JSON); registered here so it is typed and listed.
        CommandSpec::new("toolpalettes", "Tool Palettes", run_toolpalettes)
            .menu(&["Tools", "Tool Palettes"])
            .alias(&["tp"])
            .params("(desktop app) {} shows or hides the window | {op: \"list\"|\"add\"|\"remove\"|\"newPalette\"|\"deletePalette\"|\"use\", palette?, index?, tool?: {type: \"block\", name, source?} | {type: \"hatch\", pattern} | {type: \"command\", label, command}} → {palettes, open}")
            .enabled(always)
            .noundo(),
    ]
}

fn run_toolpalettes(_s: &mut Session, _p: &Value) -> Result<Value> {
    Err(bad("toolpalettes", "the Tool Palettes are part of the desktop app"))
}

fn read(cmd: &str, path: &str) -> Result<std::sync::Arc<Drawing>> {
    crate::file_access::check_read(path).map_err(|e| bad(cmd, e))?;
    read_library_file(path)
}

/// The names of one kind of content in `d`, in the drawing's order (blocks: the ones a library
/// lists, sorted).
fn names(d: &Drawing, kind: &str) -> Vec<String> {
    fn of<T>(v: &[T], name: fn(&T) -> &str) -> Vec<String> {
        v.iter().map(|t| name(t).to_string()).collect()
    }
    match kind {
        "blocks" => library_blocks(d).0.iter().map(|b| b.name.clone()).collect(),
        "layers" => of(&d.layers, |l| &l.name),
        "linetypes" => of(&d.linetypes, |l| &l.name),
        "textStyles" => of(&d.text_styles, |t| &t.name),
        "dimStyles" => of(&d.dim_styles, |t| &t.name),
        "tableStyles" => of(&d.table_styles, |t| &t.name),
        "mleaderStyles" => of(&d.mleader_styles, |t| &t.name),
        "mlineStyles" => of(&d.mline_styles, |t| &t.name),
        _ => Vec::new(),
    }
}

fn has(names: &[String], n: &str) -> bool {
    names.iter().any(|m| m.eq_ignore_ascii_case(n))
}

/// ADCENTER: a drawing's content, each name marked with whether this drawing has it.
fn run_list(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "path").map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| bad("adcenter", "`path` is required"))?;
    let src = read("adcenter", path)?;
    let doc = s.doc().ok();
    let mut out = serde_json::Map::new();
    out.insert("path".into(), json!(path));
    for (kind, _) in KINDS {
        let ours = doc.map(|d| names(d, kind)).unwrap_or_default();
        let list: Vec<Value> = if kind == "blocks" {
            library_blocks(&src).0.iter().map(|b| json!({ "name": b.name, "description": b.description, "exists": has(&ours, &b.name) })).collect()
        } else {
            names(&src, kind).iter().map(|n| json!({ "name": n, "exists": has(&ours, n) })).collect()
        };
        out.insert(kind.into(), Value::Array(list));
    }
    Ok(Value::Object(out))
}

/// Copy `name`'s record of `src` into `d` when `d` lacks it; the name as the source spells it.
fn copy_one<T: Clone>(ours: &mut Vec<T>, theirs: &[T], name: fn(&T) -> &str, n: &str) -> Option<String> {
    let t = theirs.iter().find(|t| name(t).eq_ignore_ascii_case(n))?;
    if ours.iter().any(|o| name(o).eq_ignore_ascii_case(n)) {
        return None;
    }
    ours.push(t.clone());
    Some(name(t).to_string())
}

/// Bring along the text style `n` of `src` when `d` has none of that name.
fn need_text_style(d: &mut Drawing, src: &Drawing, n: &str) {
    if !n.trim().is_empty() {
        copy_one(&mut d.text_styles, &src.text_styles, |t| &t.name, n.trim());
    }
}

fn need_linetype(d: &mut Drawing, src: &Drawing, n: &str) {
    if !n.trim().is_empty() {
        copy_one(&mut d.linetypes, &src.linetypes, |t| &t.name, n.trim());
    }
}

/// ADCENTER.ADD: copy the picked definitions, skipping the names this drawing already has.
fn run_add(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "path").map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| bad("adcenter.add", "`path` is required"))?;
    let kind = str_param(p, "kind").ok_or_else(|| bad("adcenter.add", "`kind` is required"))?;
    if !KINDS.iter().any(|(k, _)| *k == kind) {
        let known: Vec<&str> = KINDS.iter().map(|(k, _)| *k).collect();
        return Err(bad("adcenter.add", format!("unknown kind \"{kind}\" ({})", known.join(", "))));
    }
    let wanted: Vec<String> = match p.get("names") {
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect(),
        Some(Value::String(n)) if !n.trim().is_empty() => vec![n.trim().to_string()],
        _ => return Err(bad("adcenter.add", "`names` is required")),
    };
    if wanted.is_empty() {
        return Err(bad("adcenter.add", "`names` is empty"));
    }
    if wanted.len() > MAX_NAMES {
        return Err(bad("adcenter.add", format!("at most {MAX_NAMES} names at once")));
    }
    let src = read("adcenter.add", path)?;
    let theirs = names(&src, kind);
    if let Some(n) = wanted.iter().find(|n| !has(&theirs, n)) {
        return Err(bad("adcenter.add", format!("{path} has no {} \"{n}\"", kind_label(kind))));
    }
    let before = s.doc()?.clone();
    match add(s, &src, kind, &wanted) {
        Ok((added, skipped)) => Ok(json!({ "added": added, "skipped": skipped })),
        Err(e) => {
            // All or nothing.
            *s.doc_mut()? = before;
            Err(e)
        }
    }
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "blocks" => "block",
        "layers" => "layer",
        "linetypes" => "linetype",
        "textStyles" => "text style",
        "dimStyles" => "dimension style",
        "tableStyles" => "table style",
        "mleaderStyles" => "multileader style",
        _ => "multiline style",
    }
}

fn add(s: &mut Session, src: &Drawing, kind: &str, wanted: &[String]) -> Result<(Vec<String>, Vec<String>)> {
    let mut added = Vec::new();
    let mut skipped = Vec::new();
    if kind == "blocks" {
        for n in wanted {
            if s.doc()?.block(n).is_some() || added.iter().any(|a: &String| a.eq_ignore_ascii_case(n)) {
                skipped.push(n.clone());
                continue;
            }
            let real = src.block(n).map(|b| b.name.clone()).unwrap_or_else(|| n.clone());
            added.push(import_from(s, src, Some(&real), &real)?);
        }
        return Ok((added, skipped));
    }
    let mut d = s.doc()?.clone();
    // Arrowhead blocks the copied dimension styles name.
    let mut arrows: Vec<String> = Vec::new();
    for n in wanted {
        let got = match kind {
            "layers" => copy_one(&mut d.layers, &src.layers, |l| &l.name, n).inspect(|_| {
                let lt = src.layer(n).map(|l| l.linetype.clone()).unwrap_or_default();
                need_linetype(&mut d, src, &lt);
            }),
            "linetypes" => copy_one(&mut d.linetypes, &src.linetypes, |l| &l.name, n),
            "textStyles" => copy_one(&mut d.text_styles, &src.text_styles, |t| &t.name, n),
            "dimStyles" => copy_one(&mut d.dim_styles, &src.dim_styles, |t| &t.name, n).inspect(|_| {
                if let Some(st) = src.dim_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n)) {
                    need_text_style(&mut d, src, &st.text_style);
                    for a in [&st.arrow_block, &st.arrow_block1, &st.arrow_block2, &st.leader_arrow_block] {
                        let a = a.trim();
                        if !a.is_empty() && src.block(a).is_some() && !arrows.iter().any(|x| x.eq_ignore_ascii_case(a)) {
                            arrows.push(a.to_string());
                        }
                    }
                }
            }),
            "tableStyles" => copy_one(&mut d.table_styles, &src.table_styles, |t| &t.name, n).inspect(|_| {
                if let Some(st) = src.table_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n)) {
                    for c in &st.cell_styles {
                        need_text_style(&mut d, src, &c.text_style);
                    }
                }
            }),
            "mleaderStyles" => copy_one(&mut d.mleader_styles, &src.mleader_styles, |t| &t.name, n).inspect(|_| {
                if let Some(st) = src.mleader_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n)) {
                    need_text_style(&mut d, src, &st.text_style);
                }
            }),
            _ => copy_one(&mut d.mline_styles, &src.mline_styles, |t| &t.name, n).inspect(|_| {
                if let Some(st) = src.mline_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n)) {
                    for e in &st.elements {
                        need_linetype(&mut d, src, &e.linetype);
                    }
                }
            }),
        };
        match got {
            Some(name) => added.push(name),
            None => skipped.push(n.clone()),
        }
    }
    *s.doc_mut()? = d;
    for a in arrows {
        if s.doc()?.block(&a).is_none() {
            import_from(s, src, Some(&a), &a)?;
        }
    }
    Ok((added, skipped))
}
