//! The plot hook the apps install ([`plot`]): PDF, PNG or SVG output of a plotter configuration (`output`), on the
//! device's paper (`width`/`height`, `margins` in mm) at its `resolution`.
//!
//! PDF goes to [`crate::pdf`]. PNG draws the sheet on white paper at the device resolution
//! (capped at [`MAX_PNG_PIXELS`]), with the plot style table and lineweights as PDF uses them.
//! SVG shows the sheet of a layout or the model-space extents.

use cadcraft_color::Rgb;
use cadcraft_doc::{Drawing, Space};
use cadcraft_geom::{Bounds2, Vec2};
use cadcraft_render::{Sheet, paper, raster};
use serde_json::Value;

use crate::{IoError, PdfOptions, Result, pdf};

/// Largest PNG plot (pixels); larger sheets are drawn at a lower resolution.
pub const MAX_PNG_PIXELS: f64 = 40.0e6;

/// Plot `space` with JSON options (the engine's `plot` hook): PDF unless `output` is `png` or
/// `svg`. `margins: [l, b, r, t]` (mm) bound the printable area of this plot (model space or a
/// layout).
pub fn plot(d: &Drawing, space: &Space, opts: &Value) -> Result<Vec<u8>> {
    plot_noted(d, space, opts).map(|(bytes, _)| bytes)
}

/// [`plot`], also returning what the plot draws short of the drawing because of a render limit,
/// one note each ([`crate::undashed_note`]).
pub fn plot_noted(d: &Drawing, space: &Space, opts: &Value) -> Result<(Vec<u8>, Vec<String>)> {
    pdf::validate_plot_offset_json(opts)?;
    if matches!(space, Space::Model)
        && opts.get("output").and_then(Value::as_str).is_some_and(|output| output.eq_ignore_ascii_case("svg"))
        && opts.get("center").and_then(Value::as_bool) == Some(false)
    {
        return Err(IoError::Format("model-space plot offsets are not supported for SVG; choose PDF/PNG or center the plot".into()));
    }
    let margins = pdf::margins(opts.get("margins"));
    let with_margins;
    let d = match (space, margins) {
        (Space::Paper(n), Some(m)) => {
            let mut c = d.clone();
            if let Some(l) = c.layouts.by_name_mut(n) {
                l.page.margins_mm = m;
            }
            with_margins = c;
            &with_margins
        }
        _ => d,
    };
    let (bytes, undashed) = match opts.get("output").and_then(Value::as_str).map(str::to_ascii_lowercase).as_deref() {
        None | Some("pdf") => pdf::plot_noted(d, space, opts)?,
        Some("png") => png(d, space, opts)?,
        Some("svg") => svg(d, space, opts)?,
        Some(other) => return Err(IoError::Unsupported(other.to_string())),
    };
    Ok((bytes, crate::undashed_note(undashed).into_iter().collect()))
}

/// The sheet a plot draws on (a model-space plot's printable area inside the device margins).
fn sheet(d: &Drawing, space: &Space, o: &PdfOptions) -> Result<(Sheet, cadcraft_doc::PageSetup)> {
    let page = pdf::page_for(d, space, o)?;
    Ok((Sheet::from_page(&page, paper::page_unit_mm(d, &page)), page))
}

/// Paper units per drawing unit fitting `b` into the printable area; with `fit: false`, the
/// `scale` option or 1:1, as PDF plots it.
fn fit_scale(b: &Bounds2, sheet: &Sheet, o: &PdfOptions) -> f64 {
    pdf::plot_scale(b, sheet, o.fit != Some(false), o.scale)
}

/// A raster plot laid out on its sheet: the display list and the view that maps it.
struct Raster {
    list: cadcraft_render::DisplayList,
    /// The whole sheet's view (pixels).
    view: raster::View,
    ro: raster::RasterOptions,
    /// Printable area to keep (the rest is blanked), in sheet pixels (top-left, bottom-right).
    keep: Option<((f64, f64), (f64, f64))>,
    /// Pixels per inch the plot was drawn at.
    dpi: f64,
    /// Plot upside-down: the image is turned half a turn.
    upside_down: bool,
}

/// Lay out a raster plot at `dpi`; `cap` keeps the image within [`MAX_PNG_PIXELS`] (PNG files).
fn raster_plot(d: &Drawing, space: &Space, opts: &Value, dpi: f64, cap: bool) -> Result<Raster> {
    let o = pdf::with_saved_setup(d, space, &PdfOptions::from_json(opts));
    let (sheet, page) = sheet(d, space, &o)?;
    // Pixels per paper unit, lowered so the image stays within the caps.
    let mut k = sheet.unit_mm / 25.4 * dpi;
    let (w, h) = (sheet.size.x * k, sheet.size.y * k);
    let shrink = if cap { (MAX_PNG_PIXELS / (w * h).max(1.0)).sqrt().min(16384.0 / w.max(h).max(1.0)).min(1.0) } else { 1.0 };
    if !(shrink.is_finite() && shrink > 0.0) {
        return Err(IoError::Format("the sheet is too large to plot as an image".into()));
    }
    k *= shrink;
    let limit = if cap { 16384.0 } else { MAX_PRINT_SIDE };
    let px = |v: f64| (v * k).round().clamp(1.0, limit) as u32;
    let (width, height) = (px(sheet.size.x), px(sheet.size.y));
    let lineweights = o.lineweights.unwrap_or(if space.is_paper() { page.lineweights } else { true });
    let table = pdf::plot_table(d, &page);
    let ordered = pdf::plot_drawing(d, space, &page, None);
    let d = ordered.as_ref();
    // Paper units per drawing unit: the fitted scale for model space or a fitted layout, else the
    // `scale` option or 1:1, as PDF plots it.
    let fit = matches!(space, Space::Model) || o.fit == Some(true);
    let window = o.window.filter(|w| !w.is_empty());
    // A layout over a saved window is placed like model space, the window on the printable area.
    let placed = fit || window.is_some();
    let est = if fit {
        fit_scale(&window.unwrap_or_else(|| d.extents(space)), &sheet, &o)
    } else {
        pdf::plot_scale(&Bounds2::EMPTY, &sheet, false, o.scale)
    };
    // Chord tolerance: a fifth of a pixel.
    let tolerance = (0.2 / (k * est)).max(1e-9);
    let transparency = o.plot_transparency.unwrap_or(page.plot_transparency);
    let ropts = cadcraft_render::Options { tolerance, lineweights, plot_style_table: table, transparency, ..cadcraft_render::Options::default() };
    let list = cadcraft_render::build_plot(d, space, &ropts);
    let half = Vec2::new(f64::from(width), f64::from(height)) / (2.0 * k);
    let b = window.unwrap_or(list.bounds);
    let s = if fit { fit_scale(&b, &sheet, &o) } else { est };
    let (from, to) = if placed {
        // A window is placed like model space, whatever the space (as in PDF).
        pdf::placement(if window.is_some() { &Space::Model } else { space }, &b, fit, &sheet, &o)
    } else {
        (Vec2::ZERO, Vec2::ZERO)
    };
    // The plot stamp is drawn with the plot, where the mapping puts the printable area's corner.
    let mut list = match &o.stamp {
        Some(text) => cadcraft_render::build_plot(&pdf::plot_drawing(d, space, &page, Some((text, &sheet, from, s, to))), space, &ropts),
        None => list,
    };
    // Plot style ends, joins and fill patterns at the plot scale, as PDF draws them (a layout's
    // are already drawn).
    cadcraft_render::pen::apply(&mut list, s * sheet.unit_mm);
    // The world point at the image centre, mapped through the same paper origin as PDF.
    let center = from + (half - to) / s;
    let view = raster::View { center, scale: k * s, width, height };
    let px_per_mm = if lineweights { (k / sheet.unit_mm) as f32 } else { 0.0 };
    let ro = raster::RasterOptions { background: Rgb(255, 255, 255), hairline: 1.0, px_per_mm, antialias: true };
    // PDF clips a placed plot to the printable area, and a window plot to the window (#3087):
    // blank the rest of the sheet.
    let ph = f64::from(height);
    let keep = placed.then(|| {
        let area = pdf::plot_area(&sheet.printable, window.as_ref().map(|w| (w, from, s, to)));
        ((area.min.x * k, ph - area.max.y * k), (area.max.x * k, ph - area.min.y * k))
    });
    Ok(Raster { list, view, ro, keep, dpi: dpi * shrink, upside_down: page.upside_down })
}

/// The PNG plot and the dashed runs it drew continuous because of a dash limit.
fn png(d: &Drawing, space: &Space, opts: &Value) -> Result<(Vec<u8>, usize)> {
    let dpi = opts.get("resolution").and_then(Value::as_f64).filter(|r| r.is_finite()).unwrap_or(300.0).clamp(50.0, 2400.0);
    let r = raster_plot(d, space, opts, dpi, true)?;
    let mut pm = raster::render(&r.list, &r.view, &r.ro).ok_or_else(|| IoError::Format("render failed".into()))?;
    if let Some((a, b)) = r.keep {
        raster::blank_outside_pixels(&mut pm, a, b);
    }
    if r.upside_down {
        // Half a turn: the pixels in reverse order.
        pm.pixels_mut().reverse();
    }
    let png = raster::encode_png(&pm).ok_or_else(|| IoError::Format("render failed".into()))?;
    Ok((png, r.list.undashed))
}

/// Longest side of a printed sheet (pixels): a 60-inch plotter roll at 1200 dpi.
pub const MAX_PRINT_SIDE: f64 = 72_000.0;
/// Most pixels one printed tile holds (a 2048 x 2048 tile is 16 MB).
pub const PRINT_TILE: u32 = 2048;

/// The whole sheet a print covers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintSheet {
    /// Sheet size in pixels at `dpi`.
    pub width: u32,
    pub height: u32,
    pub dpi: f64,
}

/// One tile of a printed sheet: `bgra` rows top-down (blue, green, red, 255), as GDI's 32-bit
/// device-independent bitmaps take them; `x`, `y` are its top-left in sheet pixels.
pub struct PrintTile {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// Render a plot for a printer at `dpi`, tile by tile (at most `tile` pixels a side), so a
/// full-size sheet at the printer's resolution never needs one huge image. `sink` gets the
/// sheet size and each tile; tiles that are blank paper are skipped. Returns the sheet.
pub fn print_tiles(
    d: &Drawing,
    space: &Space,
    opts: &Value,
    dpi: f64,
    tile: u32,
    sink: &mut dyn FnMut(&PrintSheet, &PrintTile) -> std::result::Result<(), String>,
) -> Result<PrintSheet> {
    let dpi = if dpi.is_finite() { dpi.clamp(50.0, 2400.0) } else { 300.0 };
    let r = raster_plot(d, space, opts, dpi, false)?;
    let sheet = PrintSheet { width: r.view.width, height: r.view.height, dpi: r.dpi };
    let tile = tile.clamp(64, 4096);
    let (w, h) = (f64::from(r.view.width), f64::from(r.view.height));
    let mut y = 0;
    while y < sheet.height {
        let th = tile.min(sheet.height - y);
        let mut x = 0;
        while x < sheet.width {
            let tw = tile.min(sheet.width - x);
            // Upside-down: the tile at (x, y) of the turned sheet is the one opposite it, turned.
            let (sx, sy) = if r.upside_down { (sheet.width - x - tw, sheet.height - y - th) } else { (x, y) };
            // The tile's view: the sheet's view moved so the tile's centre is the image centre.
            let cx = f64::from(sx) + f64::from(tw) / 2.0 - w / 2.0;
            let cy = f64::from(sy) + f64::from(th) / 2.0 - h / 2.0;
            let center = r.view.center + Vec2::new(cx / r.view.scale, -cy / r.view.scale);
            let view = raster::View { center, scale: r.view.scale, width: tw, height: th };
            let mut pm = raster::render(&r.list, &view, &r.ro).ok_or_else(|| IoError::Format("render failed".into()))?;
            if let Some((a, b)) = r.keep {
                let (ox, oy) = (f64::from(sx), f64::from(sy));
                raster::blank_outside_pixels(&mut pm, (a.0 - ox, a.1 - oy), (b.0 - ox, b.1 - oy));
            }
            if r.upside_down {
                pm.pixels_mut().reverse();
            }
            let mut blank = true;
            let mut bgra = Vec::with_capacity(tw as usize * th as usize * 4);
            for p in pm.pixels() {
                let c = p.demultiply();
                // Paper is white: blend any transparency over it.
                let a = u16::from(c.alpha());
                let over = |v: u8| ((u16::from(v) * a + 255 * (255 - a)) / 255) as u8;
                let (r_, g, b_) = (over(c.red()), over(c.green()), over(c.blue()));
                blank &= r_ == 255 && g == 255 && b_ == 255;
                bgra.extend_from_slice(&[b_, g, r_, 255]);
            }
            if !blank {
                sink(&sheet, &PrintTile { x, y, width: tw, height: th, bgra }).map_err(IoError::Format)?;
            }
            x += tw;
        }
        y += th;
    }
    Ok(sheet)
}

/// The SVG plot and the dashed runs it drew continuous because of a dash limit.
fn svg(d: &Drawing, space: &Space, opts: &Value) -> Result<(Vec<u8>, usize)> {
    let o = PdfOptions::from_json(opts);
    let Space::Model = space else {
        let (sheet, page) = sheet(d, space, &o)?;
        let transparency = o.plot_transparency.unwrap_or(page.plot_transparency);
        let (svg, undashed) = crate::svg::export_noted(d, space, Some(sheet.bounds()), transparency);
        return Ok((svg.into_bytes(), undashed));
    };
    // Model space as plotted: the plot style table, lineweights, and the table's ends, joins and
    // fills at the scale that fits the window (or the extents) on the device's paper.
    let (sheet, page) = sheet(d, space, &o)?;
    let window = o.window.filter(|w| !w.is_empty());
    let table = pdf::plot_table(d, &page);
    let lineweights = o.lineweights.unwrap_or(true);
    let est = fit_scale(&window.unwrap_or_else(|| d.extents(space)), &sheet, &o);
    // Chord tolerance: about 0.05 mm on paper.
    let tolerance = (0.05 / (sheet.unit_mm * est)).max(1e-9);
    let tolerance = if tolerance.is_finite() { tolerance } else { cadcraft_render::Options::default().tolerance };
    let transparency = o.plot_transparency.unwrap_or(page.plot_transparency);
    let ropts = cadcraft_render::Options { tolerance, lineweights, plot_style_table: table, transparency, ..cadcraft_render::Options::default() };
    let mut list = cadcraft_render::build_plot(d, space, &ropts);
    let s = fit_scale(&window.unwrap_or(list.bounds), &sheet, &o);
    cadcraft_render::pen::apply(&mut list, s * sheet.unit_mm);
    Ok((crate::svg::export_list(&list, window).into_bytes(), list.undashed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_doc::{Common, EntityKind, Line};
    use cadcraft_geom::{Bounds2, Vec2, Vec3};
    use serde_json::json;

    /// Width and height from a PNG's header.
    fn png_size(b: &[u8]) -> (u32, u32) {
        let be = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        (be(16), be(20))
    }

    fn drawing() -> Drawing {
        let mut d = Drawing::new_metric();
        d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(100.0, 50.0, 0.0) })).unwrap();
        d
    }

    #[test]
    fn png_and_svg_devices() {
        let d = drawing();
        let a4 = json!({"output": "png", "resolution": 100, "width": 210, "height": 297, "landscape": true, "margins": [5, 5, 5, 5]});
        let png = plot(&d, &Space::Model, &a4).unwrap();
        assert_eq!(png_size(&png), (1169, 827), "A4 landscape at 100 dpi");
        // Huge sheets at a high resolution are capped.
        let big = json!({"output": "png", "resolution": 2400, "width": 841, "height": 1189});
        let (w, h) = png_size(&plot(&d, &Space::Model, &big).unwrap());
        assert!(f64::from(w) * f64::from(h) <= MAX_PNG_PIXELS * 1.01 && w <= 16384 && h <= 16384);
        let layout = Space::Paper(d.layouts[0].name.clone());
        let svg = String::from_utf8(plot(&d, &layout, &json!({"output": "svg"})).unwrap()).unwrap();
        assert!(svg.starts_with("<svg"));
        assert!(plot(&d, &layout, &json!({"output": "png", "resolution": f64::NAN, "margins": [1, 2, 3]})).is_ok());
        assert!(plot(&d, &Space::Model, &json!({"output": "dwf"})).is_err());
        assert!(plot(&d, &Space::Model, &json!({})).unwrap().starts_with(b"%PDF"));
    }

    #[test]
    fn model_plot_placement_preserves_centering_and_applies_mm_offsets() {
        let model = Space::Model;
        let bounds = Bounds2::new(Vec2::new(10.0, 20.0), Vec2::new(110.0, 70.0));
        let metric = drawing();
        let metric_sheet = Sheet::from_page(&pdf::page_for(&metric, &model, &PdfOptions::default()).unwrap(), 1.0);
        let centered = PdfOptions::from_json(&json!({"center": true}));
        assert_eq!(pdf::placement(&model, &bounds, true, &metric_sheet, &PdfOptions::default()), (bounds.center(), metric_sheet.printable.center()));
        assert_eq!(pdf::placement(&model, &bounds, true, &metric_sheet, &centered), (bounds.center(), metric_sheet.printable.center()));
        let moved = PdfOptions::from_json(&json!({"center": false, "offset": [10.0, 20.0]}));
        assert_eq!(pdf::placement(&model, &bounds, true, &metric_sheet, &moved), (bounds.min, metric_sheet.printable.min + Vec2::new(10.0, 20.0)));
        let origin = PdfOptions::from_json(&json!({"center": false}));
        assert_eq!(pdf::placement(&model, &bounds, true, &metric_sheet, &origin), (bounds.min, metric_sheet.printable.min));
        let negative = PdfOptions::from_json(&json!({"center": false, "offset": [-10.0, -20.0]}));
        assert_eq!(pdf::placement(&model, &bounds, true, &metric_sheet, &negative), (bounds.min, metric_sheet.printable.min - Vec2::new(10.0, 20.0)));

        let imperial = Drawing::new_imperial();
        let imperial_sheet = Sheet::from_page(&pdf::page_for(&imperial, &model, &PdfOptions::default()).unwrap(), 25.4);
        assert_eq!(
            pdf::placement(&model, &bounds, true, &imperial_sheet, &moved),
            (bounds.min, imperial_sheet.printable.min + Vec2::new(10.0 / 25.4, 20.0 / 25.4))
        );
        assert_eq!(
            pdf::placement(&model, &bounds, true, &imperial_sheet, &negative),
            (bounds.min, imperial_sheet.printable.min - Vec2::new(10.0 / 25.4, 20.0 / 25.4))
        );
    }

    #[test]
    fn plot_offsets_keep_default_bytes_and_match_across_pdf_and_png() {
        let d = drawing();
        let model = Space::Model;
        let pdf_default = plot(&d, &model, &json!({})).unwrap();
        let pdf_centered = plot(&d, &model, &json!({"center": true})).unwrap();
        assert_eq!(pdf_default, pdf_centered, "explicit center preserves legacy PDF bytes");

        let png_options = json!({"output": "png", "resolution": 100, "width": 210, "height": 297, "landscape": true, "margins": [5, 5, 5, 5]});
        let png_default = plot(&d, &model, &png_options).unwrap();
        let mut centered_png = png_options.clone();
        centered_png["center"] = json!(true);
        assert_eq!(png_default, plot(&d, &model, &centered_png).unwrap(), "explicit center preserves legacy PNG bytes");

        let mut pdf_moved = json!({"center": false, "offset": [10.0, 20.0]});
        let moved_pdf = plot(&d, &model, &pdf_moved).unwrap();
        assert_ne!(pdf_default, moved_pdf);
        pdf_moved["output"] = json!("png");
        pdf_moved["resolution"] = json!(100);
        pdf_moved["width"] = json!(210);
        pdf_moved["height"] = json!(297);
        pdf_moved["landscape"] = json!(true);
        pdf_moved["margins"] = json!([5, 5, 5, 5]);
        let moved_png = plot(&d, &model, &pdf_moved).unwrap();
        assert_ne!(png_default, moved_png);

        let layout = Space::Paper(d.layouts[0].name.clone());
        assert_eq!(plot(&d, &layout, &json!({})).unwrap(), plot(&d, &layout, &json!({"center": false, "offset": [10.0, 20.0]})).unwrap());
    }

    #[test]
    fn invalid_and_unsupported_plot_offsets_are_reported() {
        let d = drawing();
        let model = Space::Model;
        for offset in [json!([1]), json!([1, 2, 3]), json!([1, "2"]), json!([f64::NAN, 2]), json!([100_001, 0])] {
            assert!(plot(&d, &model, &json!({"offset": offset})).is_err());
        }
        let err = plot(&d, &model, &json!({"output": "svg", "center": false, "offset": [0, 0]})).unwrap_err();
        assert!(err.to_string().contains("not supported for SVG"));
        assert!(plot(&d, &model, &json!({"output": "svg", "center": true})).unwrap().starts_with(b"<svg"));
    }

    /// A layout whose saved page setup plots the window (0,0)-(100,60): an A4 landscape sheet with
    /// 10 mm margins. A line crosses the window at y = 30 and a vertical one lies 3 units left of it.
    fn layout_drawing(scale_to_fit: bool) -> Drawing {
        let mut d = Drawing::new_metric();
        let mut l = cadcraft_doc::Layout::new("L1", 3);
        l.page = cadcraft_doc::PageSetup {
            width_mm: 297.0,
            height_mm: 210.0,
            landscape: true,
            margins_mm: [10.0; 4],
            plot_area: "window".into(),
            plot_window: [0.0, 0.0, 100.0, 60.0],
            scale_to_fit,
            scale: 1.0,
            center: true,
            ..cadcraft_doc::PageSetup::default()
        };
        d.layouts.push(l);
        let sp = Space::Paper("L1".into());
        let mut line = |a: (f64, f64), b: (f64, f64)| {
            d.add(&sp, Common::default(), EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(b.0, b.1, 0.0) })).unwrap();
        };
        line((0.0, 30.0), (100.0, 30.0));
        line((-3.0, 0.0), (-3.0, 60.0));
        d
    }

    /// Whether any pixel of the PNG in the column range `x0..=x1` (mm from the sheet's left edge)
    /// at the row of `y_mm` (from the sheet's bottom edge, give or take 2 px) is not white.
    fn inked(png: &[u8], x0_mm: f64, x1_mm: f64, y_mm: f64) -> bool {
        let pm = tiny_skia::Pixmap::decode_png(png).unwrap();
        let px_per_mm = f64::from(pm.width()) / 297.0;
        let row = (f64::from(pm.height()) - y_mm * px_per_mm).round() as i64;
        let (c0, c1) = ((x0_mm * px_per_mm).round() as i64, (x1_mm * px_per_mm).round() as i64);
        (row - 2..=row + 2).any(|r| (c0..=c1).any(|c| pm.pixel(c as u32, r as u32).is_some_and(|p| p.red() < 200)))
    }

    const LAYOUT_PNG: &str = r#"{"output": "png", "resolution": 100}"#;

    /// Without scale to fit, a saved window is still placed (centred on the printable area, 1:1) as PDF
    /// places it, not left at the sheet origin.
    #[test]
    fn png_places_the_saved_window_when_fit_is_off() {
        let d = layout_drawing(false);
        let png = plot(&d, &Space::Paper("L1".into()), &serde_json::from_str(LAYOUT_PNG).unwrap()).unwrap();
        // The 100 mm line is centred on the sheet: 98.5 to 198.5 mm. At the origin it would end at 100 mm.
        assert!(inked(&png, 140.0, 160.0, 105.0), "the window's line crosses the sheet centre");
        assert!(!inked(&png, 10.0, 90.0, 105.0), "nothing at the sheet origin");
    }

    /// An explicit scale overrides a saved scale to fit, and the PNG uses it.
    #[test]
    fn png_explicit_scale_beats_saved_fit() {
        let d = layout_drawing(true);
        let sp = Space::Paper("L1".into());
        let fitted = plot(&d, &sp, &serde_json::from_str(LAYOUT_PNG).unwrap()).unwrap();
        assert!(inked(&fitted, 200.0, 280.0, 105.0), "fitted, the 100 unit line is 277 mm wide");
        let half = plot(&d, &sp, &json!({"output": "png", "resolution": 100, "scale": 0.5})).unwrap();
        assert!(inked(&half, 130.0, 170.0, 105.0));
        assert!(!inked(&half, 200.0, 280.0, 105.0), "at 0.5 the line is 50 mm wide, centred");
    }

    /// A placed window shows only inside the printable area, as PDF clips it.
    #[test]
    fn png_clips_a_placed_window_to_the_printable_area() {
        let d = layout_drawing(true);
        let png = plot(&d, &Space::Paper("L1".into()), &serde_json::from_str(LAYOUT_PNG).unwrap()).unwrap();
        // The line 3 units left of the window lands about 1.7 mm from the sheet edge, in the margin.
        assert!(!inked(&png, 0.0, 9.0, 105.0), "the margin stays blank");
    }

    /// A model-space window plot shows only what lies inside the window, even where the window's
    /// shape leaves paper to spare beside it (#3087). The window (0,0)-(60,100) fitted on A4
    /// landscape with 10 mm margins is 190 mm tall and 114 mm wide, from x = 91.5 to 205.5 mm; a
    /// line 10 units left of it would land at x = 72.5 mm, inside the printable area.
    #[test]
    fn png_clips_a_model_window_plot_to_the_window() {
        let mut d = Drawing::new_metric();
        let mut line = |a: (f64, f64), b: (f64, f64)| {
            d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::new(a.0, a.1, 0.0), b: Vec3::new(b.0, b.1, 0.0) })).unwrap();
        };
        line((0.0, 50.0), (60.0, 50.0));
        line((-10.0, 0.0), (-10.0, 100.0));
        let o = json!({"output": "png", "resolution": 100, "width": 210, "height": 297, "landscape": true, "margins": [10, 10, 10, 10],
            "window": [[0, 0], [60, 100]]});
        let png = plot(&d, &Space::Model, &o).unwrap();
        assert!(inked(&png, 100.0, 200.0, 105.0), "the line inside the window is drawn");
        assert!(!inked(&png, 69.0, 76.0, 105.0), "the line outside the window is clipped away");
    }

    /// At a fixed scale, with fit to paper off, a window plot also shows only the window (#3858):
    /// the window (0,0)-(100,20) at 1:1 is 100 x 20 mm in the middle of the sheet (98.5 to
    /// 198.5 mm across), with printable paper on every side of it.
    #[test]
    fn png_clips_a_window_plot_at_a_fixed_scale_to_the_window() {
        let mut d = Drawing::new_metric();
        // One line through the window and beyond it on both sides, one 30 units above it.
        for y in [10.0, 40.0] {
            d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::new(-100.0, y, 0.0), b: Vec3::new(200.0, y, 0.0) })).unwrap();
        }
        let o = json!({"output": "png", "resolution": 100, "width": 210, "height": 297, "landscape": true, "margins": [5, 5, 5, 5],
            "window": [[0, 0], [100, 20]], "fit": false, "scale": 1.0});
        let png = plot(&d, &Space::Model, &o).unwrap();
        assert!(inked(&png, 120.0, 180.0, 105.0), "the line across the window is drawn");
        assert!(!inked(&png, 20.0, 90.0, 105.0), "its part left of the window is clipped away");
        assert!(!inked(&png, 205.0, 280.0, 105.0), "its part right of the window is clipped away");
        assert!(!inked(&png, 120.0, 180.0, 135.0), "the line above the window is clipped away");
    }

    /// A layout with `window`/`scale` saved (any values, hostile ones included).
    fn saved_drawing(window: [f64; 4], scale: f64, fit: bool) -> Drawing {
        let mut d = layout_drawing(fit);
        let page = &mut d.layouts.iter_mut().find(|l| l.name == "L1").unwrap().page;
        page.plot_window = window;
        page.scale = scale;
        d
    }

    /// Degenerate windows, a window off the drawing, and a saved scale of 0 or not finite fall back
    /// to the plain plot: the setup resolves to no window or scale, and PDF and PNG still plot.
    #[test]
    fn hostile_saved_setups_fall_back_and_never_panic() {
        let sp = Space::Paper("L1".into());
        let nan = f64::NAN;
        let inf = f64::INFINITY;
        for window in [[5.0, 5.0, 5.0, 40.0], [5.0, 5.0, 40.0, 5.0], [nan, 0.0, 10.0, 10.0], [0.0, 0.0, inf, 10.0]] {
            let d = saved_drawing(window, 1.0, true);
            let o = pdf::with_saved_setup(&d, &sp, &PdfOptions::from_json(&json!({})));
            assert!(o.window.is_none(), "{window:?}: a degenerate window is dropped, got {:?}", o.window);
            assert!(plot(&d, &sp, &json!({})).unwrap().starts_with(b"%PDF"), "{window:?}");
            assert!(plot(&d, &sp, &serde_json::from_str(LAYOUT_PNG).unwrap()).is_ok(), "{window:?}");
        }
        for scale in [0.0, -2.0, nan, inf] {
            let d = saved_drawing([0.0, 0.0, 100.0, 60.0], scale, false);
            let o = pdf::with_saved_setup(&d, &sp, &PdfOptions::from_json(&json!({})));
            assert!(o.scale.is_none(), "{scale}: an unusable saved scale is ignored");
            assert!(plot(&d, &sp, &json!({})).unwrap().starts_with(b"%PDF"), "{scale}");
            assert!(plot(&d, &sp, &serde_json::from_str(LAYOUT_PNG).unwrap()).is_ok(), "{scale}");
        }
        // A window far from everything drawn is plotted (an empty sheet), not an error.
        let d = saved_drawing([1e9, 1e9, 1e9 + 10.0, 1e9 + 10.0], 1.0, true);
        assert!(plot(&d, &sp, &json!({})).unwrap().starts_with(b"%PDF"));
        assert!(plot(&d, &sp, &serde_json::from_str(LAYOUT_PNG).unwrap()).is_ok());
    }

    /// A layout with no saved setup (`PageSetup::default()`) plots as the options say: nothing is
    /// filled in from it.
    #[test]
    fn a_layout_without_saved_setup_changes_nothing() {
        let mut d = Drawing::new_metric();
        d.layouts.push(cadcraft_doc::Layout::new("L1", 3));
        let sp = Space::Paper("L1".into());
        let given = PdfOptions::from_json(&json!({"scale": 0.5}));
        let o = pdf::with_saved_setup(&d, &sp, &given);
        assert_eq!((o.window, o.fit, o.scale, o.center), (None, None, Some(0.5), None));
        let o = pdf::with_saved_setup(&d, &sp, &PdfOptions::from_json(&json!({})));
        assert_eq!((o.window, o.fit, o.scale, o.center), (None, None, None, None));
    }

    /// The sheet printed in tiles (any tile size) is the PNG plot pixel for pixel, and
    /// "everything black but green" prints that way (BridgeTower GP).
    #[test]
    fn printed_tiles_match_the_png_and_keep_green() {
        use cadcraft_color::Color;
        use cadcraft_doc::{Lineweight, PlotStyleTable};
        let mut d = Drawing::new_metric();
        let thick = |c: u8| Common { color: Color::Index(c), lineweight: Lineweight::Mm100(100), ..Common::default() };
        d.add(&Space::Model, thick(1), EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(100.0, 0.0, 0.0) })).unwrap();
        d.add(&Space::Model, thick(3), EntityKind::Line(Line { a: Vec3::new(0.0, 30.0, 0.0), b: Vec3::new(100.0, 30.0, 0.0) })).unwrap();
        d.add(&Space::Model, thick(5), EntityKind::Line(Line { a: Vec3::new(0.0, 60.0, 0.0), b: Vec3::new(100.0, 60.0, 0.0) })).unwrap();
        d.plot_style_tables.push(PlotStyleTable::color_dependent("office.ctb", "", |i| {
            (i != 3).then(|| cadcraft_doc::PlotStyle { color: Some(Rgb(0, 0, 0)), ..cadcraft_doc::PlotStyle::default() })
        }));
        let opts = json!({"output": "png", "resolution": 100, "width": 210, "height": 297, "landscape": true, "margins": [5, 5, 5, 5], "plotStyleTable": "office.ctb"});
        let png = plot(&d, &Space::Model, &opts).unwrap();
        let img = crate::raster::decode(&png).unwrap();
        let (w, h) = (img.width(), img.height());
        let mut sheet = vec![255u8; (w * h * 4) as usize];
        let mut tiles = 0;
        let got = print_tiles(&d, &Space::Model, &opts, 100.0, 300, &mut |s, t| {
            assert_eq!((s.width, s.height), (w, h));
            for row in 0..t.height {
                for col in 0..t.width {
                    let src = ((row * t.width + col) * 4) as usize;
                    let dst = (((t.y + row) * w + t.x + col) * 4) as usize;
                    // BGRA to RGBA.
                    sheet[dst] = t.bgra[src + 2];
                    sheet[dst + 1] = t.bgra[src + 1];
                    sheet[dst + 2] = t.bgra[src];
                    sheet[dst + 3] = 255;
                }
            }
            tiles += 1;
            Ok(())
        })
        .unwrap();
        assert_eq!((got.width, got.height, got.dpi), (w, h, 100.0));
        assert!((1..=12).contains(&tiles), "{tiles} tiles of 300 px");
        let rgba = img.rgba();
        let differ = rgba.chunks(4).zip(sheet.chunks(4)).filter(|(a, b)| a[..3] != b[..3]).count();
        assert!(differ * 1000 < (w * h) as usize, "{differ} pixels differ");
        let count = |want: [u8; 3]| rgba.chunks(4).filter(|p| p[..3] == want).count();
        assert!(count([0, 255, 0]) > 100, "green keeps its colour");
        assert!(count([0, 0, 0]) > 200, "red and blue print black");
        assert_eq!(count([255, 0, 0]) + count([0, 0, 255]), 0, "no red or blue");
        // A failing sink stops the print with its error.
        let e = print_tiles(&d, &Space::Model, &opts, 100.0, 300, &mut |_, _| Err("paper jam".into())).err().unwrap();
        assert!(e.to_string().contains("paper jam"), "{e}");
    }

    /// AutoCAD's Plot options (BridgeTower GP): upside-down, "Plot with plot styles" off, the
    /// plot stamp, and the flags kept through DXF.
    #[test]
    fn plot_options_upside_down_styles_off_stamp_and_dxf() {
        use cadcraft_color::Color;
        use cadcraft_doc::{Lineweight, PlotStyleTable};
        let mut d = Drawing::new_metric();
        let red = Common { color: Color::Index(1), lineweight: Lineweight::Mm100(100), ..Common::default() };
        d.add(&Space::Model, red, EntityKind::Line(Line { a: Vec3::ZERO, b: Vec3::new(100.0, 0.0, 0.0) })).unwrap();
        d.add(&Space::Model, Common::default(), EntityKind::Line(Line { a: Vec3::new(0.0, 50.0, 0.0), b: Vec3::new(30.0, 50.0, 0.0) })).unwrap();
        d.plot_style_tables.push(PlotStyleTable::color_dependent("black.ctb", "", |_| {
            Some(cadcraft_doc::PlotStyle { color: Some(Rgb(0, 0, 0)), ..cadcraft_doc::PlotStyle::default() })
        }));
        let base = json!({"output": "png", "resolution": 60, "width": 210, "height": 297, "landscape": true, "margins": [5, 5, 5, 5], "plotStyleTable": "black.ctb"});
        let png = |extra: Value| {
            let mut o = base.clone();
            for (k, v) in extra.as_object().unwrap() {
                o[k] = v.clone();
            }
            crate::raster::decode(&plot(&d, &Space::Model, &o).unwrap()).unwrap()
        };
        let count = |img: &cadcraft_doc::Raster, want: [u8; 3]| img.rgba().chunks(4).filter(|p| p[..3] == want).count();
        // The table prints red black; "Plot with plot styles" off keeps red.
        let normal = png(json!({}));
        assert!(count(&normal, [0, 0, 0]) > 100 && count(&normal, [255, 0, 0]) == 0);
        let own = png(json!({"plotWithPlotStyles": false}));
        assert!(count(&own, [255, 0, 0]) > 100, "objects keep their own colour");
        // Upside-down is the same picture turned half a turn.
        let turned = png(json!({"upsideDown": true}));
        let rev: Vec<&[u8]> = normal.rgba().chunks(4).rev().collect();
        assert!(turned.rgba().chunks(4).zip(rev).all(|(a, b)| a == b), "half a turn");
        // Printed tiles turn the same way.
        let mut o = base.clone();
        o["upsideDown"] = json!(true);
        let (w, _) = (turned.width(), turned.height());
        let mut checked = 0;
        print_tiles(&d, &Space::Model, &o, 60.0, 200, &mut |_, t| {
            for row in 0..t.height {
                for col in 0..t.width {
                    let src = ((row * t.width + col) * 4) as usize;
                    let dst = (((t.y + row) * w + t.x + col) * 4) as usize;
                    assert_eq!([t.bgra[src + 2], t.bgra[src + 1], t.bgra[src]], turned.rgba()[dst..dst + 3], "tile at {},{}", t.x, t.y);
                    checked += 1;
                }
            }
            Ok(())
        })
        .unwrap();
        assert!(checked > 0);
        // The plot stamp adds text near the printable area's lower-left corner.
        let stamped = png(json!({"plotStampText": "Drawing1  |  Model  |  2026-12-04 19:00 UTC"}));
        let dark = |img: &cadcraft_doc::Raster, x0: u32, x1: u32, y0: u32, y1: u32| {
            let mut n = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y * img.width() + x) * 4) as usize;
                    n += usize::from(img.rgba()[i] < 128);
                }
            }
            n
        };
        let (iw, ih) = (stamped.width(), stamped.height());
        let corner = |img| dark(img, 0, iw / 3, ih - ih / 12, ih);
        assert!(corner(&stamped) > corner(&normal) + 20, "stamp text in the lower-left corner: {} vs {}", corner(&stamped), corner(&normal));

        // The page setup's flags survive DXF: hide paperspace (8), plot styles (32), paperspace
        // last (512) and upside-down (rotation 2/3).
        let mut d2 = Drawing::new_metric();
        let p = &mut d2.layouts[0].page;
        p.hide_paperspace_objects = true;
        p.plot_with_plot_styles = false;
        p.plot_paperspace_last = false;
        p.upside_down = true;
        p.landscape = true;
        let bytes = crate::write(&d2, "t.dxf").unwrap();
        let back = crate::read(&bytes, "t.dxf").unwrap();
        let q = &back.layouts[0].page;
        assert_eq!(
            (q.hide_paperspace_objects, q.plot_with_plot_styles, q.plot_paperspace_last, q.upside_down, q.landscape),
            (true, false, false, true, true)
        );
        let plain = crate::read(&crate::write(&Drawing::new_metric(), "t.dxf").unwrap(), "t.dxf").unwrap();
        let q = &plain.layouts[0].page;
        assert_eq!(
            (q.hide_paperspace_objects, q.plot_with_plot_styles, q.plot_paperspace_last, q.upside_down),
            (false, true, true, false),
            "defaults unchanged"
        );
    }
}
