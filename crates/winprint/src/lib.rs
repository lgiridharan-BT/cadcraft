// Added by BridgeTower GP, December 2026: Windows system printing. See BRIDGETOWER-CHANGES.md.
//! Printing to the installed Windows printers and plotters, as AutoCAD's Plot dialog lists them:
//! every printer in Settings ▸ Printers & scanners (office printers, large-format plotters,
//! network and USB printers, "Microsoft Print to PDF"), each with its driver's paper sizes,
//! printable area and resolution, its driver Properties dialog, and copies.
//!
//! The sheet is drawn by CADCraft's own plotter ([`cadcraft_io::plotter::print_tiles`]) at the
//! printer's resolution, with the plot style table, lineweights and transparency, and sent to the
//! printer through GDI in tiles, so a 36 x 48 in sheet at 600 dpi never needs one huge image.
//!
//! [`install`] registers the printers with the engine (`cmd::plotters::set_system_printers`);
//! on other systems it does nothing. The placement arithmetic below is platform-neutral and
//! tested everywhere; the Win32 calls are in `win.rs`.

#[cfg(windows)]
mod win;

/// Register the system's printers with the engine (Windows; elsewhere nothing).
pub fn install() {
    #[cfg(windows)]
    win::install();
}

/// Most papers read from one driver.
pub const MAX_PAPERS: usize = 512;
/// Highest resolution a sheet is drawn at (dpi); a printer above it gets the image scaled up.
pub const MAX_RENDER_DPI: f64 = 600.0;
/// Tile side (pixels) the sheet is sent in.
pub const TILE: u32 = 2048;

/// A paper a driver offers: its id (`DMPAPER_*`), name and portrait size (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct DriverPaper {
    pub id: i16,
    pub name: String,
    pub width_mm: f64,
    pub height_mm: f64,
}

/// The driver paper for a plot: by name (any case), else the one within 1 mm of `size_mm`
/// (either orientation). `None`: a custom size.
pub fn pick_paper<'a>(papers: &'a [DriverPaper], name: Option<&str>, size_mm: Option<(f64, f64)>) -> Option<&'a DriverPaper> {
    if let Some(n) = name.map(str::trim).filter(|n| !n.is_empty())
        && let Some(p) = papers.iter().find(|p| p.name.trim().eq_ignore_ascii_case(n))
    {
        return Some(p);
    }
    let (w, h) = size_mm?;
    let (a, b) = (w.min(h), w.max(h));
    papers.iter().find(|p| (p.width_mm - a).abs() <= 1.0 && (p.height_mm - b).abs() <= 1.0)
}

/// What a printer's page offers, from its device context.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DevicePage {
    /// Dots per inch across and down.
    pub dpi_x: f64,
    pub dpi_y: f64,
    /// Top-left of the printable area on the paper (device pixels).
    pub offset_x: f64,
    pub offset_y: f64,
    /// The whole paper (device pixels).
    pub physical_w: f64,
    pub physical_h: f64,
    /// The printable area (device pixels).
    pub printable_w: f64,
    pub printable_h: f64,
}

impl DevicePage {
    /// Margins (left, bottom, right, top; mm) of the printable area.
    pub fn margins_mm(&self) -> [f64; 4] {
        let mm_x = |v: f64| (v / self.dpi_x * 25.4).max(0.0);
        let mm_y = |v: f64| (v / self.dpi_y * 25.4).max(0.0);
        let right = self.physical_w - self.printable_w - self.offset_x;
        let bottom = self.physical_h - self.printable_h - self.offset_y;
        [mm_x(self.offset_x), mm_y(bottom), mm_x(right), mm_y(self.offset_y)]
    }

    /// The resolution a sheet is drawn at for this printer.
    pub fn render_dpi(&self) -> f64 {
        self.dpi_x.min(self.dpi_y).clamp(72.0, MAX_RENDER_DPI)
    }

    /// Where a tile of the sheet (sheet pixels at `sheet_dpi`, origin at the paper's top-left)
    /// goes on the page: device pixels relative to the printable area, as GDI draws (x, y,
    /// width, height). Neighbouring tiles meet without gaps or overlaps.
    pub fn tile_rect(&self, sheet_dpi: f64, x: u32, y: u32, w: u32, h: u32) -> (i32, i32, i32, i32) {
        let sx = self.dpi_x / sheet_dpi;
        let sy = self.dpi_y / sheet_dpi;
        let x0 = (f64::from(x) * sx - self.offset_x).round();
        let y0 = (f64::from(y) * sy - self.offset_y).round();
        let x1 = (f64::from(x + w) * sx - self.offset_x).round();
        let y1 = (f64::from(y + h) * sy - self.offset_y).round();
        (x0 as i32, y0 as i32, (x1 - x0).max(1.0) as i32, (y1 - y0).max(1.0) as i32)
    }
}

/// A UTF-16 string with its terminating zero.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The text of a zero-terminated (or full) UTF-16 buffer.
pub fn from_wide(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

/// The plot options a print job carries that pick the paper: the printer's paper name
/// (`printerPaper`, else `paper`) and the sheet size (`width`/`height`, mm), and `landscape`.
pub fn job_paper(opts: &serde_json::Value) -> (Option<String>, Option<(f64, f64)>, bool) {
    use serde_json::Value;
    let name = opts.get("printerPaper").or_else(|| opts.get("paper")).and_then(Value::as_str).map(str::to_string);
    let sheet = opts.get("sheetSize").and_then(Value::as_array);
    let w = opts.get("width").and_then(Value::as_f64).or_else(|| sheet.and_then(|a| a.first()?.as_f64()));
    let h = opts.get("height").and_then(Value::as_f64).or_else(|| sheet.and_then(|a| a.get(1)?.as_f64()));
    let size = match (w, h) {
        (Some(w), Some(h)) if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 => Some((w, h)),
        _ => None,
    };
    let landscape = opts.get("landscape").and_then(Value::as_bool).unwrap_or(false);
    (name, size, landscape)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn papers() -> Vec<DriverPaper> {
        vec![
            DriverPaper { id: 1, name: "Letter".into(), width_mm: 215.9, height_mm: 279.4 },
            DriverPaper { id: 9, name: "A4".into(), width_mm: 210.0, height_mm: 297.0 },
            DriverPaper { id: 24, name: "ARCH D (24 x 36 in)".into(), width_mm: 609.6, height_mm: 914.4 },
        ]
    }

    #[test]
    fn papers_by_name_then_size() {
        let p = papers();
        assert_eq!(pick_paper(&p, Some(" a4 "), None).map(|x| x.id), Some(9));
        assert_eq!(pick_paper(&p, Some("ANSI A"), Some((279.4, 215.9))).map(|x| x.id), Some(1), "landscape letter by size");
        assert_eq!(pick_paper(&p, None, Some((914.0, 609.0))).map(|x| x.id), Some(24));
        assert_eq!(pick_paper(&p, Some("nope"), Some((100.0, 100.0))), None);
        assert_eq!(pick_paper(&p, None, None), None);
    }

    /// A Letter page at 600 dpi with quarter-inch hardware margins.
    fn letter() -> DevicePage {
        DevicePage {
            dpi_x: 600.0,
            dpi_y: 600.0,
            offset_x: 150.0,
            offset_y: 150.0,
            physical_w: 5100.0,
            physical_h: 6600.0,
            printable_w: 4800.0,
            printable_h: 6300.0,
        }
    }

    #[test]
    fn margins_and_resolution() {
        let m = letter().margins_mm();
        for v in m {
            assert!((v - 6.35).abs() < 1e-9, "{m:?}");
        }
        assert_eq!(letter().render_dpi(), 600.0);
        let plotter = DevicePage { dpi_x: 1200.0, dpi_y: 1200.0, ..letter() };
        assert_eq!(plotter.render_dpi(), MAX_RENDER_DPI);
    }

    /// Tiles drawn at 300 dpi on a 600 dpi page land side by side, shifted by the printable
    /// area's offset, with no seams.
    #[test]
    fn tiles_meet_without_seams() {
        let page = letter();
        let a = page.tile_rect(300.0, 0, 0, 1001, 700);
        let b = page.tile_rect(300.0, 1001, 0, 1549, 700);
        assert_eq!(a, (-150, -150, 2002, 1400));
        assert_eq!(a.0 + a.2, b.0, "{a:?} {b:?}");
        let c = page.tile_rect(300.0, 0, 700, 1001, 1);
        assert_eq!(a.1 + a.3, c.1);
        // Odd ratios still meet.
        let odd = DevicePage { dpi_x: 360.0, dpi_y: 360.0, ..letter() };
        let mut x = 0;
        let mut end = odd.tile_rect(301.0, 0, 0, 1, 1).0;
        for w in [97, 313, 1024, 7] {
            let r = odd.tile_rect(301.0, x, 0, w, 10);
            assert_eq!(r.0, end);
            end = r.0 + r.2;
            x += w;
        }
    }

    #[test]
    fn utf16_round_trip() {
        let w = wide("Microsoft Print to PDF");
        assert_eq!(*w.last().unwrap(), 0);
        assert_eq!(from_wide(&w), "Microsoft Print to PDF");
        let mut fixed = [0u16; 64];
        for (i, c) in "A3".encode_utf16().enumerate() {
            fixed[i] = c;
        }
        assert_eq!(from_wide(&fixed), "A3");
        assert_eq!(from_wide(&[0x41, 0x42]), "AB");
    }

    #[test]
    fn job_paper_from_options() {
        let (n, s, l) = job_paper(&json!({"printerPaper": "A3", "width": 297, "height": 420, "landscape": true}));
        assert_eq!((n.as_deref(), s, l), (Some("A3"), Some((297.0, 420.0)), true));
        let (n, s, l) = job_paper(&json!({"width": -1, "height": 5}));
        assert_eq!((n, s, l), (None, None, false));
        // A layout's own sheet.
        let (n, s, _) = job_paper(&json!({"printerPaper": "ANSI D", "sheetSize": [558.8, 863.6]}));
        assert_eq!((n.as_deref(), s), (Some("ANSI D"), Some((558.8, 863.6))));
    }
}
