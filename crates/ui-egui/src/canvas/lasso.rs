// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! Lasso selection, as AutoCAD's (LASSOMODE 1): a press-drag from empty space that traces a shape
//! selects with the shape instead of a rectangle. Dragged rightwards it is a window lasso (objects
//! wholly inside), leftwards a crossing lasso (objects inside or touching). A drag that traces no
//! shape (a straight corner-to-corner drag) stays the rectangular window.

use super::draw::selection_area_fill;
use super::{Pos2, Shape, Stroke, Tokens, Vec2, Xf};

/// A new lasso point once the pointer is this far (points) from the last.
const STEP: f32 = 4.0;
/// Most points one lasso keeps.
pub(super) const MAX_POINTS: usize = 600;
/// A path is a lasso when the shape it closes covers at least this share of its bounding box…
const MIN_FILL: f32 = 0.2;
/// …and its bounding box is at least this many points on each side.
const MIN_SIDE: f32 = 10.0;
/// How far (points) from the press the first move must go to say which way the lasso runs.
const DIRECTION_AFTER: f32 = 6.0;

/// Add the pointer at `pos` to `path` (started by the press), every [`STEP`] points.
pub(super) fn trace(path: &mut Vec<Vec2>, xf: &Xf, pos: Pos2) {
    let Some(last) = path.last() else { return };
    if path.len() < MAX_POINTS && xf.to_screen(*last).distance(pos) >= STEP {
        path.push(xf.to_world(pos));
    }
}

fn area(pts: &[Pos2]) -> f32 {
    let n = pts.len();
    (0..n).map(|i| pts[i].x * pts[(i + 1) % n].y - pts[(i + 1) % n].x * pts[i].y).sum::<f32>() / 2.0
}

/// `Some(crossing)` when `path` is a lasso: LASSOMODE 1, and the shape it closes is big and full
/// enough ([`MIN_FILL`], [`MIN_SIDE`]). Crossing when the drag set off leftwards on screen.
pub(super) fn shape(s: &cadcraft_engine::Session, xf: &Xf, path: &[Vec2]) -> Option<bool> {
    if s.settings.lassomode != 1 || path.len() < 3 {
        return None;
    }
    let pts: Vec<Pos2> = path.iter().map(|p| xf.to_screen(*p)).collect();
    let r = egui::Rect::from_points(&pts);
    if r.width() < MIN_SIDE || r.height() < MIN_SIDE || area(&pts).abs() < MIN_FILL * r.area() {
        return None;
    }
    let start = pts[0];
    let first = pts.iter().find(|p| p.distance(start) >= DIRECTION_AFTER)?;
    Some(first.x < start.x)
}

/// Triangles filling the simple polygon `pts` (ear clipping); `None` when it crosses itself too
/// badly to fill.
fn triangulate(pts: &[Pos2]) -> Option<Vec<[usize; 3]>> {
    let n = pts.len();
    if n < 3 {
        return None;
    }
    let ccw = area(pts) > 0.0;
    let mut idx: Vec<usize> = if ccw { (0..n).collect() } else { (0..n).rev().collect() };
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let inside = |p: Pos2, a: Pos2, b: Pos2, c: Pos2| cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0;
    let mut out = Vec::with_capacity(n - 2);
    let mut guard = 0;
    while idx.len() > 3 {
        guard += 1;
        if guard > n * n {
            return None;
        }
        let m = idx.len();
        let mut cut = None;
        for i in 0..m {
            let (ia, ib, ic) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            if cross(a, b, c) <= 0.0 {
                continue;
            }
            if idx.iter().any(|&j| j != ia && j != ib && j != ic && inside(pts[j], a, b, c)) {
                continue;
            }
            cut = Some(i);
            out.push([ia, ib, ic]);
            break;
        }
        idx.remove(cut?);
    }
    out.push([idx[0], idx[1], idx[2]]);
    Some(out)
}

/// Draw the lasso `path` traces, if it is one; returns whether it was drawn.
pub(super) fn draw(s: &cadcraft_engine::Session, painter: &egui::Painter, xf: &Xf, path: &[Vec2], t: &Tokens) -> bool {
    let Some(crossing) = shape(s, xf, path) else { return false };
    let pts: Vec<Pos2> = path.iter().map(|p| xf.to_screen(*p)).collect();
    if let Some(fill) = selection_area_fill(&s.settings, crossing)
        && let Some(tris) = triangulate(&pts)
    {
        let mut mesh = egui::Mesh::default();
        for p in &pts {
            mesh.colored_vertex(*p, fill);
        }
        for [a, b, c] in tris {
            mesh.add_triangle(a as u32, b as u32, c as u32);
        }
        painter.add(Shape::mesh(mesh));
    }
    let st = Stroke::new(1.0, if crossing { t.crossing_stroke } else { t.window_stroke });
    let mut closed = pts.clone();
    closed.push(pts[0]);
    if crossing {
        painter.extend(dashed(&closed, st, 5.0, 3.0));
    } else {
        painter.add(Shape::line(closed, st));
    }
    true
}

/// `line` dashed along its whole length (its many short edges share one dash pattern).
fn dashed(line: &[Pos2], st: Stroke, dash: f32, gap: f32) -> Vec<Shape> {
    let period = dash + gap;
    let mut out = Vec::new();
    let mut at = 0.0_f32;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        let mut t = 0.0_f32;
        while t < len {
            let phase = at % period;
            let (on, left) = if phase < dash { (true, dash - phase) } else { (false, period - phase) };
            let step = left.min(len - t);
            if on {
                out.push(Shape::line_segment([a + (b - a) * (t / len), a + (b - a) * ((t + step) / len)], st));
            }
            t += step;
            at += step;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    #[test]
    fn ear_clipping_fills_concave_shapes() {
        // An L shape: 6 points, 4 triangles, either winding.
        let l = [pos2(0.0, 0.0), pos2(20.0, 0.0), pos2(20.0, 10.0), pos2(10.0, 10.0), pos2(10.0, 20.0), pos2(0.0, 20.0)];
        for pts in [l.to_vec(), l.iter().rev().copied().collect::<Vec<_>>()] {
            let tris = triangulate(&pts).unwrap();
            assert_eq!(tris.len(), 4);
            let covered: f32 = tris.iter().map(|[a, b, c]| area(&[pts[*a], pts[*b], pts[*c]]).abs()).sum();
            assert!((covered - 300.0).abs() < 1e-3, "{covered}");
        }
        assert!(triangulate(&l[..2]).is_none());
    }
}
