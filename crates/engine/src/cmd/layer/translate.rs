// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! LAYTRANS, the Layer Translator: change the drawing's layers to a standard's. Each mapping moves
//! the objects on a layer (model space, layouts and, unless `blocks` is false, block definitions)
//! to a target layer. A target the standards drawing defines takes that drawing's colour,
//! linetype, lineweight, plot setting, plot style, transparency and description (its linetype is
//! loaded from the standard when the drawing lacks it); a target found nowhere is made with
//! default properties. `purge` (default true) then deletes source layers left empty.
//!
//! `laytrans {map: {"OLD": "NEW", ...} | [{from, to}], standard?: path to a DWG/DWT/DWS/DXF,
//! purge?: true, forceColor?: false, forceLinetype?: false, blocks?: true}`. The desktop app's
//! Layer Translator dialog builds this call; `laytrans.layers {standard}` lists a standard's
//! layers for it.

use std::collections::{HashMap, HashSet};

use cadcraft_color::Color;
use cadcraft_doc::{Drawing, EntityStore, Handle, Layer};
use serde_json::{Value, json};

use super::super::{bad, bool_or, str_param};
use super::{merge, valid_name};
use crate::{Result, Session};

const CMD: &str = "laytrans";
/// The most mappings one call takes.
const MAX_MAPPINGS: usize = 10_000;

/// The mappings of `p`: `map` as an object or a list of `{from, to}`, in order.
fn mappings(p: &Value) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    match p.get("map") {
        Some(Value::Object(m)) => {
            for (k, v) in m {
                out.push((
                    k.trim().to_string(),
                    v.as_str().ok_or_else(|| bad(CMD, format!("map: the target of \"{k}\" must be a layer name")))?.trim().to_string(),
                ));
            }
        }
        Some(Value::Array(a)) => {
            for e in a {
                let f = str_param(e, "from").ok_or_else(|| bad(CMD, "map: each entry needs `from` and `to`"))?;
                let t = str_param(e, "to").ok_or_else(|| bad(CMD, "map: each entry needs `from` and `to`"))?;
                out.push((f.trim().to_string(), t.trim().to_string()));
            }
        }
        _ => return Err(bad(CMD, "`map` is required: {\"OLD\": \"NEW\"} or [{from, to}]")),
    }
    if out.is_empty() || out.len() > MAX_MAPPINGS {
        return Err(bad(CMD, format!("`map` needs 1 to {MAX_MAPPINGS} mappings")));
    }
    Ok(out)
}

/// The standards drawing at `path`, read as OPEN reads drawings (the automation roots apply).
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn read_standard(cmd: &str, path: &str) -> Result<Drawing> {
    let hooks = crate::cmd::file::io().ok_or_else(|| bad(cmd, "file formats are not available in this build"))?;
    crate::file_access::check_read(path).map_err(|e| bad(cmd, e))?;
    let bytes = crate::capped_read::read_capped(std::path::Path::new(path), crate::cmd::file::MAX_DRAWING_BYTES)
        .map_err(|e| bad(cmd, format!("{path}: {e}")))?;
    (hooks.read)(&bytes, path).map_err(|e| bad(cmd, format!("{path}: {e}")))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn read_standard(cmd: &str, _path: &str) -> Result<Drawing> {
    Err(bad(cmd, "standards drawings can't be read here"))
}

/// `laytrans.layers {standard}`: the standard's layers, as the dialog lists them.
pub(super) fn run_layers(_s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_param(p, "standard").ok_or_else(|| bad("laytrans.layers", "`standard` is required"))?;
    let d = read_standard("laytrans.layers", path)?;
    let layers: Vec<Value> = d
        .layers
        .iter()
        .map(|l| json!({ "name": l.name, "color": color_json(l.color), "linetype": l.linetype, "lineweight": l.lineweight.name(), "description": l.description }))
        .collect();
    Ok(json!({ "standard": path, "layers": layers }))
}

fn color_json(c: Color) -> Value {
    match c {
        Color::Index(i) => json!(i),
        Color::True(rgb) => json!(format!("#{:02x}{:02x}{:02x}", rgb.0, rgb.1, rgb.2)),
        Color::ByLayer => json!("ByLayer"),
        Color::ByBlock => json!("ByBlock"),
    }
}

/// Move the objects of `store` on `from` (lower case) to `to`, forcing ByLayer colour and
/// linetype when asked. Returns how many moved.
fn move_in(store: &mut EntityStore, from: &HashSet<String>, to: &str, force_color: bool, force_linetype: bool) -> usize {
    let hs: Vec<Handle> = store.iter().filter(|e| from.contains(&e.common.layer.to_ascii_lowercase())).map(|e| e.handle).collect();
    for h in &hs {
        store.modify(*h, |e| {
            e.common.layer = to.to_string();
            if force_color {
                e.common.color = Color::ByLayer;
            }
            if force_linetype {
                e.common.linetype = "ByLayer".into();
            }
        });
    }
    hs.len()
}

/// Whether any object of the drawing (model, layouts, local blocks) is on `name`.
fn used(d: &Drawing, name: &str) -> bool {
    let on = |s: &EntityStore| s.iter().any(|e| e.common.layer.eq_ignore_ascii_case(name));
    on(&d.model) || d.layouts.iter().any(|l| on(&l.entities)) || d.blocks.values().any(|b| b.xref_path.is_none() && on(&b.entities))
}

pub(super) fn run_laytrans(s: &mut Session, p: &Value) -> Result<Value> {
    let maps = mappings(p)?;
    let purge = bool_or(p, "purge", true);
    let force_color = bool_or(p, "forceColor", false);
    let force_linetype = bool_or(p, "forceLinetype", false);
    let blocks = bool_or(p, "blocks", true);
    let standard = match str_param(p, "standard") {
        Some(path) => Some(read_standard(CMD, path)?),
        None => None,
    };
    // Check everything before changing anything.
    let d = s.doc()?;
    let mut plan: Vec<(String, String)> = Vec::new();
    for (from, to) in &maps {
        let src = d.layer(from).ok_or_else(|| bad(CMD, format!("no layer `{from}` in this drawing")))?.name.clone();
        if src.contains('|') {
            return Err(bad(CMD, format!("cannot translate xref-dependent layer \"{src}\"")));
        }
        if !valid_name(to) || to.contains('|') {
            return Err(bad(CMD, format!("\"{to}\" is not a valid layer name")));
        }
        if plan.iter().any(|(f, _)| f.eq_ignore_ascii_case(&src)) {
            return Err(bad(CMD, format!("layer \"{src}\" is mapped twice")));
        }
        plan.push((src, to.clone()));
    }
    let std_layer = |name: &str| standard.as_ref().and_then(|sd| sd.layer(name).cloned());
    let std_linetypes: HashMap<String, cadcraft_doc::Linetype> =
        standard.as_ref().map(|sd| sd.linetypes.iter().map(|l| (l.name.to_ascii_lowercase(), l.clone())).collect()).unwrap_or_default();

    let d = s.doc_mut()?;
    let mut created = Vec::new();
    let mut updated = Vec::new();
    let mut targets: Vec<String> = Vec::new();
    for (_, to) in &plan {
        if targets.iter().any(|t| t.eq_ignore_ascii_case(to)) {
            continue;
        }
        let from_std = std_layer(to);
        if let Some(sl) = &from_std
            && d.linetype(&sl.linetype).is_none()
            && let Some(lt) = std_linetypes.get(&sl.linetype.to_ascii_lowercase())
        {
            d.linetypes.push(lt.clone());
        }
        let linetype_ok = |d: &Drawing, lt: &str| d.linetype(lt).is_some() || lt.eq_ignore_ascii_case("Continuous");
        match (d.layer(to).map(|l| l.name.clone()), from_std) {
            (Some(name), Some(sl)) => {
                let lt_ok = linetype_ok(d, &sl.linetype);
                if let Some(l) = d.layer_mut(&name) {
                    l.color = sl.color;
                    if lt_ok {
                        l.linetype = sl.linetype.clone();
                    }
                    l.lineweight = sl.lineweight;
                    l.plot = sl.plot;
                    l.plot_style = sl.plot_style.clone();
                    l.transparency = sl.transparency;
                    l.description = sl.description.clone();
                }
                updated.push(name.clone());
                targets.push(name);
            }
            (Some(name), None) => targets.push(name),
            (None, Some(sl)) => {
                let mut l = Layer { on: true, frozen: false, locked: false, vp_freeze_new: false, ..sl.clone() };
                if !linetype_ok(d, &l.linetype) {
                    l.linetype = "Continuous".into();
                }
                created.push(l.name.clone());
                targets.push(l.name.clone());
                d.layers.push(l);
            }
            (None, None) => {
                d.layers.push(Layer { name: to.clone(), ..Layer::default() });
                created.push(to.clone());
                targets.push(to.clone());
            }
        }
    }
    let target_of = |to: &str| targets.iter().find(|t| t.eq_ignore_ascii_case(to)).cloned().unwrap_or_else(|| to.to_string());
    let mut translated = Vec::new();
    let mut purged = Vec::new();
    let current = d.header.str("CLAYER", "0").to_string();
    for (from, to) in &plan {
        let to = target_of(to);
        if from.eq_ignore_ascii_case(&to) {
            translated.push(json!({ "from": from, "to": to, "moved": 0 }));
            continue;
        }
        let set: HashSet<String> = [from.to_ascii_lowercase()].into_iter().collect();
        let mut moved = move_in(&mut d.model, &set, &to, force_color, force_linetype);
        for layout in &mut d.layouts {
            moved += move_in(&mut layout.entities, &set, &to, force_color, force_linetype);
        }
        if blocks {
            for b in d.blocks.values_mut() {
                if b.xref_path.is_none() && b.entities.iter().any(|e| set.contains(&e.common.layer.to_ascii_lowercase())) {
                    moved += move_in(&mut std::sync::Arc::make_mut(b).entities, &set, &to, force_color, force_linetype);
                }
            }
        }
        if from.eq_ignore_ascii_case(&current) {
            if let Some(l) = d.layer_mut(&to) {
                l.frozen = false;
            }
            d.header.set_str("CLAYER", &to);
        }
        translated.push(json!({ "from": from, "to": to, "moved": moved }));
        let keep = from == "0" || from.eq_ignore_ascii_case("Defpoints") || used(d, from);
        if purge && !keep {
            merge::rename_in_viewports(d, from, &to);
            d.layers.retain(|l| !l.name.eq_ignore_ascii_case(from));
            purged.push(from.clone());
        }
    }
    let moved: u64 = translated.iter().filter_map(|t| t["moved"].as_u64()).sum();
    let message = format!("Translated {} layer(s): {moved} object(s) moved; {} layer(s) purged.", translated.len(), purged.len());
    Ok(json!({ "translated": translated, "created": created, "updated": updated, "purged": purged, "message": message }))
}
