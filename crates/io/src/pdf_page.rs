// Added by BridgeTower GP, November 2026. See BRIDGETOWER-CHANGES.md.
//! PDF pages as pictures: each page's size, and a page rendered to PNG, so a PDF page can be
//! attached as an image (IMAGEATTACH of a `.pdf`). PDFIMPORT's vector reading is
//! [`crate::pdf_read`].
//!
//! A PDF from another program is untrusted input: the input size is capped, and the rendered
//! picture is kept within the renderer's side and area limits (the resolution is lowered for very
//! large sheets rather than the picture cut).

use craft_pdf::interpret::InterpreterSettings;

use crate::{IoError, Result};

/// Largest PDF read (bytes).
pub const MAX_INPUT: usize = 128 * 1024 * 1024;
/// A PDF point in paper inches.
const PT: f64 = 1.0 / 72.0;

fn err(e: impl std::fmt::Display) -> IoError {
    IoError::Format(format!("PDF: {e}"))
}

fn open(bytes: &[u8]) -> Result<craft_pdf::syntax::Pdf> {
    if bytes.len() > MAX_INPUT {
        return Err(err(format!("the file is larger than {} MB", MAX_INPUT / (1024 * 1024))));
    }
    let options = craft_pdf::OpenOptions { max_input_bytes: MAX_INPUT, ..Default::default() };
    craft_pdf::open_slice_with_options(bytes, None, &options).map_err(|e| err(format!("{e} (a password-protected or damaged PDF can't be read)")))
}

/// Whether `bytes` look like a PDF file.
pub fn is_pdf(bytes: &[u8]) -> bool {
    bytes.len() > 5 && bytes[..bytes.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

/// Each page's size in inches (width, height), as displayed.
pub fn pages(bytes: &[u8]) -> Result<Vec<(f64, f64)>> {
    let pdf = open(bytes)?;
    Ok(pdf
        .pages()
        .iter()
        .map(|p| {
            let (w, h) = p.render_dimensions();
            (f64::from(w) * PT, f64::from(h) * PT)
        })
        .collect())
}

/// Render page `index` (0-based) at `dpi` to PNG, on white. Returns the PNG and its pixel size.
pub fn render_page_png(bytes: &[u8], index: usize, dpi: f64) -> Result<(Vec<u8>, u32, u32)> {
    let pdf = open(bytes)?;
    let pages = pdf.pages();
    let page = pages.get(index).ok_or_else(|| err(format!("there is no page {} (the file has {})", index + 1, pages.len())))?;
    let (w, h) = page.render_dimensions();
    // Keep within the renderer's bounds: the longest side at most MAX_SIDE pixels, and the area
    // under MAX_PIXELS, lowering the resolution for very large sheets.
    let mut scale = (dpi / 72.0).clamp(0.1, 20.0);
    let side = f64::from(w.max(h)) * scale;
    if side > f64::from(craft_pdf::raster::MAX_SIDE) {
        scale *= f64::from(craft_pdf::raster::MAX_SIDE) / side;
    }
    let area = f64::from(w) * f64::from(h) * scale * scale;
    if area > craft_pdf::raster::MAX_PIXELS as f64 {
        scale *= (craft_pdf::raster::MAX_PIXELS as f64 / area).sqrt() * 0.999;
    }
    let options = craft_pdf::raster::Options { scale: [scale as f32, scale as f32], background: [255, 255, 255, 255], ..Default::default() };
    let cache = craft_pdf::raster::RenderCache::new();
    let raster = craft_pdf::raster::render(page, &cache, &InterpreterSettings::default(), &options).map_err(err)?;
    let mut out = Vec::new();
    // Opaque white background: premultiplied and straight RGBA are the same.
    cadcraft_render::raster::write_rgba_png(&mut out, raster.width, raster.height, raster.bytes()).ok_or_else(|| err("PNG encoding failed"))?;
    Ok((out, raster.width, raster.height))
}
