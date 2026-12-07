// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! REFEDIT of an external reference: REFCLOSE Save writes the edits back into the referenced
//! drawing, as AutoCAD does.
//!
//! The xref's block holds the referenced drawing's model space in its order, with its symbols
//! renamed `xref|name` ([`super::xref::load`]). At REFCLOSE the referenced file is read again and
//! checked against the block as it was loaded (same objects, in the same order); if the file
//! changed since, nothing is written and the edit stays open. Otherwise the file's model space is
//! rebuilt object by object: unchanged objects are kept exactly as the file has them (handles,
//! associativity and all), edited ones take the new geometry and properties under their own
//! handles, erased ones go, and objects drawn during the edit are added. Symbol names lose the
//! `xref|` prefix; a layer, linetype or style the edit used that the file lacks is copied from
//! the host. The file is replaced atomically, the previous version kept as its `.bak`
//! ([`crate::cmd::file::store`]); a file format that would lose content the drawing holds is not
//! written unless `acceptLoss` says so. Writing the file is not undone by U.

use std::collections::{HashMap, HashSet};

use cadcraft_doc::{Drawing, Entity, EntityKind, Handle};
use serde_json::{Value, json};

use super::xref::load::{Sym, find, has_prefix, rename_refs, shared};
use crate::cmd::bad;
use crate::{Result, Session};

fn err(msg: impl Into<String>) -> crate::EngineError {
    bad("refclose", msg)
}

/// Whether REFEDIT may edit block `b` in place as an xref: loaded, attached directly (not nested)
/// and its file found. `Ok(None)` for an ordinary block.
pub(super) fn check_editable(s: &Session, b: &cadcraft_doc::Block) -> Result<Option<String>> {
    let Some(path) = &b.xref_path else { return Ok(None) };
    if b.name.contains('|') {
        return Err(bad("refedit", format!("external reference \"{}\" is nested in another xref: open that drawing to edit it", b.name)));
    }
    if b.xref_status != cadcraft_doc::XrefStatus::Loaded {
        return Err(bad("refedit", format!("external reference \"{}\" is not loaded: reload it first", b.name)));
    }
    let host = s.state().ok().and_then(|st| st.path.clone());
    let file = find(path, host.as_deref().map(std::path::Path::new), false)
        .map_err(|_| bad("refedit", format!("the drawing of external reference \"{}\" ({path}) can't be found", b.name)))?;
    Ok(Some(file.to_string_lossy().into_owned()))
}

/// Read the referenced drawing at `file` for writing back.
fn read_source(file: &str) -> Result<Drawing> {
    let hooks = crate::cmd::file::io().ok_or_else(|| err("file formats are not available in this build"))?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::file_access::check_read(file).map_err(err)?;
        let bytes = crate::capped_read::read_capped(std::path::Path::new(file), crate::cmd::file::MAX_DRAWING_BYTES)
            .map_err(|e| err(format!("{file}: {e}")))?;
        (hooks.read)(&bytes, file).map_err(|e| err(format!("{file}: {e}")))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (hooks, file);
        Err(err("files are not available on the web"))
    }
}

/// The source object as the xref's block holds it (to compare with the block as loaded).
fn as_loaded(e: &Entity, key: &str, h: Handle) -> Entity {
    let prefix = |sym: Sym, n: &str| -> Option<String> { (!shared(sym, n)).then(|| format!("{key}|{n}")) };
    let mut a = e.clone();
    a.handle = h;
    rename_refs(&mut a, &prefix);
    if let EntityKind::Dimension(dm) = &mut a.kind {
        dm.assoc.clear();
    }
    a
}

/// The names (by kind) a set of objects refers to without the `key|` prefix: the host's own
/// symbols, which the source may lack.
fn host_symbols(ents: &[Entity], key: &str) -> HashMap<Sym, HashSet<String>> {
    let out = std::cell::RefCell::new(HashMap::<Sym, HashSet<String>>::new());
    for e in ents {
        let mut c = e.clone();
        rename_refs(&mut c, &|sym, n| {
            if !n.is_empty() && !has_prefix(n, &format!("{key}|")) {
                out.borrow_mut().entry(sym).or_default().insert(n.to_string());
            }
            None
        });
    }
    out.into_inner()
}

/// Copy into `src` the host symbols `names` refers to that `src` lacks. A block the source lacks
/// can't come along: that is an error.
fn bring_symbols(src: &mut Drawing, host: &Drawing, names: &HashMap<Sym, HashSet<String>>) -> Result<()> {
    let empty = HashSet::new();
    let get = |s: Sym| names.get(&s).unwrap_or(&empty);
    for n in get(Sym::Linetype) {
        if src.linetype(n).is_none()
            && let Some(lt) = host.linetype(n)
        {
            src.linetypes.push(lt.clone());
        }
    }
    for n in get(Sym::Layer) {
        if src.layer(n).is_none() {
            match host.layer(n) {
                Some(l) => {
                    if src.linetype(&l.linetype).is_none()
                        && let Some(lt) = host.linetype(&l.linetype)
                    {
                        src.linetypes.push(lt.clone());
                    }
                    src.layers.push(l.clone());
                }
                None => {
                    src.ensure_layer(n);
                }
            }
        }
    }
    let copy_style = |src: &mut Drawing, n: &str| {
        if !src.text_styles.iter().any(|t| t.name.eq_ignore_ascii_case(n))
            && let Some(t) = host.text_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n))
        {
            src.text_styles.push(t.clone());
        }
    };
    for n in get(Sym::Style) {
        copy_style(src, n);
    }
    for n in get(Sym::DimStyle) {
        if !src.dim_styles.iter().any(|t| t.name.eq_ignore_ascii_case(n))
            && let Some(t) = host.dim_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n))
        {
            copy_style(src, &t.text_style.clone());
            src.dim_styles.push(t.clone());
        }
    }
    for n in get(Sym::MLeaderStyle) {
        if !src.mleader_styles.iter().any(|t| t.name.eq_ignore_ascii_case(n))
            && let Some(t) = host.mleader_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n))
        {
            copy_style(src, &t.text_style.clone());
            src.mleader_styles.push(t.clone());
        }
    }
    for n in get(Sym::TableStyle) {
        if !src.table_styles.iter().any(|t| t.name.eq_ignore_ascii_case(n))
            && let Some(t) = host.table_styles.iter().find(|t| t.name.eq_ignore_ascii_case(n))
        {
            src.table_styles.push(t.clone());
        }
    }
    if let Some(b) = get(Sym::Block).iter().find(|b| src.block(b).is_none()) {
        return Err(err(format!(
            "block \"{b}\" is only in this drawing, not in the referenced one: remove its references from the working set, or insert the block in the referenced drawing first"
        )));
    }
    Ok(())
}

/// Write the xref's edits back to `file`. `original` is the block as loaded (before this edit),
/// `edited` the block's objects after REFCLOSE put the working set in, `untouched` the block
/// objects the edit left as they were (whatever the round trip through the reference's transform
/// made of their numbers). Returns what was written.
pub(super) fn write_back(
    host: &Drawing,
    key: &str,
    file: &str,
    original: &cadcraft_doc::Block,
    edited: &cadcraft_doc::Block,
    untouched: &HashSet<Handle>,
    accept_loss: bool,
) -> Result<Value> {
    let mut src = read_source(file)?;
    let loaded: Vec<&Entity> = original.entities.iter().map(|e| &**e).collect();
    let source: Vec<Entity> = src.model.iter().map(|e| (**e).clone()).collect();
    let changed_since = || {
        err(format!("{file} changed since xref \"{key}\" was loaded: nothing was written. Use REFCLOSE Discard, reload the xref and edit it again."))
    };
    if source.len() != loaded.len() {
        return Err(changed_since());
    }
    if source.iter().zip(&loaded).any(|(s, l)| as_loaded(s, key, l.handle) != **l) {
        return Err(changed_since());
    }
    let prefix = format!("{key}|");
    let strip = |_: Sym, n: &str| has_prefix(n, &prefix).then(|| n[prefix.len()..].to_string());
    let by_handle: HashMap<Handle, &Entity> = edited.entities.iter().map(|e| (e.handle, &**e)).collect();
    let old: HashSet<Handle> = loaded.iter().map(|e| e.handle).collect();
    let mut kept = 0usize;
    let mut changed = 0usize;
    let mut erased = 0usize;
    let mut model = cadcraft_doc::EntityStore::new();
    let mut back_to_source: Vec<Entity> = Vec::new();
    for (s_e, l_e) in source.iter().zip(&loaded) {
        match by_handle.get(&l_e.handle) {
            None => erased += 1,
            Some(now) if untouched.contains(&l_e.handle) || **now == **l_e => {
                model.push(s_e.clone());
                kept += 1;
            }
            Some(now) => {
                let mut e = (*now).clone();
                e.handle = s_e.handle;
                rename_refs(&mut e, &strip);
                back_to_source.push((*now).clone());
                model.push(e);
                changed += 1;
            }
        }
    }
    let mut added = 0usize;
    for now in edited.entities.iter().filter(|e| !old.contains(&e.handle)) {
        let mut e = (**now).clone();
        e.handle = src.new_handle();
        rename_refs(&mut e, &strip);
        if let EntityKind::Dimension(dm) = &mut e.kind {
            dm.assoc.clear();
        }
        back_to_source.push((**now).clone());
        model.push(e);
        added += 1;
    }
    bring_symbols(&mut src, host, &host_symbols(&back_to_source, key))?;
    if changed + erased + added == 0 {
        return Ok(json!({ "file": file, "written": false, "kept": kept, "changed": 0, "erased": 0, "added": 0 }));
    }
    src.model = model;
    // Groups lose the objects that are gone (an empty group goes away).
    let live: HashSet<Handle> = src.model.iter().map(|e| e.handle).collect();
    let in_blocks: HashSet<Handle> = src.blocks.values().flat_map(|b| b.entities.iter().map(|e| e.handle)).collect();
    let in_layouts: HashSet<Handle> = src.layouts.iter().flat_map(|l| l.entities.iter().map(|e| e.handle)).collect();
    for g in &mut src.groups {
        g.members.retain(|m| live.contains(m) || in_blocks.contains(m) || in_layouts.contains(m));
    }
    src.groups.retain(|g| !g.members.is_empty());
    let version = crate::cmd::file::own_version(&src, file);
    let lost = crate::cmd::file::lost_writing(&src, file, version);
    if !lost.is_empty() && !accept_loss {
        let list: Vec<String> = lost.iter().map(|(k, n)| format!("{n} {k}")).collect();
        return Err(err(format!(
            "writing {file} would leave out {} it holds: nothing was written. REFCLOSE with acceptLoss to write it anyway, or Discard.",
            list.join(", ")
        )));
    }
    let hooks = crate::cmd::file::io().ok_or_else(|| err("file formats are not available in this build"))?;
    let bytes = (hooks.write)(&src, file).map_err(|e| err(format!("{file}: {e}")))?;
    crate::cmd::file::store(file, &bytes)?;
    Ok(json!({ "file": file, "written": true, "kept": kept, "changed": changed, "erased": erased, "added": added }))
}
