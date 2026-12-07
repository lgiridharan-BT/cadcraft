// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! GROUPDISPLAYMODE: with group selection on (PICKSTYLE bit 1), a selectable group whose shown
//! members are all selected shows as one: a single grip at the centre of its bounding box (mode 1
//! and 2) and the box itself (mode 2), as in AutoCAD. Dragging that grip moves the group
//! ([`Session::start_group_grip_edit`]); mode 0 shows every member's grips as before.

use std::collections::HashSet;

use cadcraft_doc::Handle;
use cadcraft_geom::{Bounds2, Vec2};

use crate::Session;

/// Most groups shown as one at a time (each is measured every frame).
const MAX_SHOWN: usize = 64;

/// A selected group shown as one.
#[derive(Clone, Debug, PartialEq)]
pub struct GroupShown {
    pub name: String,
    /// Its members the view being edited shows (all of them selected).
    pub members: Vec<Handle>,
    /// Their bounding box, in the coordinates of the space being edited.
    pub bounds: Bounds2,
}

impl GroupShown {
    /// Where the group's grip sits.
    pub fn grip(&self) -> Vec2 {
        self.bounds.center()
    }
}

impl Session {
    /// The selected groups GROUPDISPLAYMODE shows as one (none in mode 0, with group selection
    /// off, or while grips are not shown for this many objects).
    pub fn groups_shown(&self) -> Vec<GroupShown> {
        if self.settings.groupdisplaymode == 0 || self.settings.pickstyle & 1 == 0 {
            return Vec::new();
        }
        let Ok(st) = self.state() else { return Vec::new() };
        let d = &st.doc;
        if !d.groups.iter().any(|g| g.selectable) {
            return Vec::new();
        }
        let sel: HashSet<Handle> = self.selection().into_iter().collect();
        if sel.is_empty() || !self.shows_grips(sel.len()) {
            return Vec::new();
        }
        let Some(store) = d.space(&self.space()) else { return Vec::new() };
        let mut out = Vec::new();
        for g in d.groups.iter().filter(|g| g.selectable) {
            let members: Vec<Handle> = g.members.iter().copied().filter(|m| store.get(*m).is_some_and(|e| st.shows(e))).collect();
            if members.is_empty() || !members.iter().all(|m| sel.contains(m)) {
                continue;
            }
            let mut bounds = Bounds2::EMPTY;
            for m in &members {
                if let Some(e) = store.get(*m) {
                    let b = cadcraft_doc::entity_bounds(d, e, 0);
                    if !b.is_empty() {
                        bounds = bounds.union(&b);
                    }
                }
            }
            if bounds.is_empty() || !bounds.min.x.is_finite() || !bounds.max.y.is_finite() {
                continue;
            }
            out.push(GroupShown { name: g.name.clone(), members, bounds });
            if out.len() >= MAX_SHOWN {
                break;
            }
        }
        out
    }
}
