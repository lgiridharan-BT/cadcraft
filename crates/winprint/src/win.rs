// Added by BridgeTower GP, December 2026: Windows system printing. See BRIDGETOWER-CHANGES.md.
//! The Win32 side: the spooler's printers (EnumPrintersW), each driver's papers
//! (DeviceCapabilitiesW), its Properties dialog (DocumentPropertiesW) and GDI printing
//! (CreateDCW, StartDocW, StretchDIBits). Every unsafe call is here, with a SAFETY note.
#![allow(unsafe_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cadcraft_engine::cmd::plotters::{PrintJob, SystemPrinters, set_system_printers};
use cadcraft_engine::doc::{DevicePaper, Orientation, PlotOutput, PlotterConfig};
use serde_json::{Value, json};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateDCW, CreateICW, DEVMODEW, DIB_RGB_COLORS, DM_COLLATE, DM_COPIES, DM_IN_BUFFER, DM_IN_PROMPT,
    DM_ORIENTATION, DM_OUT_BUFFER, DM_PAPERLENGTH, DM_PAPERSIZE, DM_PAPERWIDTH, DMCOLLATE_TRUE, DMORIENT_LANDSCAPE, DMORIENT_PORTRAIT, DeleteDC,
    GetDeviceCaps, HALFTONE, HDC, HORZRES, LOGPIXELSX, LOGPIXELSY, PHYSICALHEIGHT, PHYSICALOFFSETX, PHYSICALOFFSETY, PHYSICALWIDTH, SRCCOPY,
    SetBrushOrgEx, SetStretchBltMode, StretchDIBits, VERTRES,
};
use windows::Win32::Graphics::Printing::{
    ClosePrinter, DocumentPropertiesW, EnumPrintersW, GetDefaultPrinterW, OpenPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL, PRINTER_HANDLE,
    PRINTER_INFO_4W,
};
use windows::Win32::Storage::Xps::{
    AbortDoc, DC_PAPERNAMES, DC_PAPERS, DC_PAPERSIZE, DOCINFOW, DeviceCapabilitiesW, EndDoc, EndPage, StartDocW, StartPage,
};
use windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use windows::core::{PCWSTR, PWSTR};

use crate::{DevicePage, DriverPaper, MAX_PAPERS, TILE, from_wide, job_paper, pick_paper, wide};

/// How long a printer list is used before it is read again (in the background).
const FRESH: Duration = Duration::from_secs(60);
/// Most printers listed.
const MAX_PRINTERS: usize = 200;
/// A driver that reports more papers than this is skipped (its answer can't be trusted).
const MAX_DRIVER_PAPERS: i32 = 4096;
/// `DMPAPER_USER`: a custom paper size.
const DMPAPER_USER: i16 = 256;
/// DocumentPropertiesW's answers.
const IDOK: i32 = 1;
const IDCANCEL: i32 = 2;

/// One printer as read from the system.
#[derive(Clone)]
struct Printer {
    config: PlotterConfig,
    papers: Vec<DriverPaper>,
}

#[derive(Default)]
struct Shared {
    list: Mutex<Option<(Instant, Vec<Printer>)>>,
    loading: AtomicBool,
    /// Driver settings chosen in a printer's Properties dialog this session (by lower-case name).
    devmodes: Mutex<HashMap<String, DevMode>>,
}

struct Printers(Arc<Shared>);

/// Register the printers with the engine and read them in the background.
pub fn install() {
    let shared = Arc::new(Shared::default());
    refresh(&shared);
    set_system_printers(Box::new(Printers(shared)));
}

/// Read the printer list again on a background thread (once at a time): drivers can take a
/// while, and network printers longer, so the Plot dialog never waits for them.
fn refresh(shared: &Arc<Shared>) {
    if shared.loading.swap(true, Ordering::AcqRel) {
        return;
    }
    let s = Arc::clone(shared);
    let started = std::thread::Builder::new().name("cadcraft-printers".into()).spawn(move || {
        let list = read_printers();
        if let Ok(mut g) = s.list.lock() {
            *g = Some((Instant::now(), list));
        }
        s.loading.store(false, Ordering::Release);
    });
    if started.is_err() {
        shared.loading.store(false, Ordering::Release);
    }
}

impl Printers {
    fn snapshot(&self) -> Vec<Printer> {
        let (list, stale) = match self.0.list.lock() {
            Ok(g) => match &*g {
                Some((at, list)) => (list.clone(), at.elapsed() > FRESH),
                None => (Vec::new(), true),
            },
            Err(_) => (Vec::new(), true),
        };
        if stale {
            refresh(&self.0);
        }
        list
    }

    fn printer(&self, name: &str) -> Option<Printer> {
        self.snapshot().into_iter().find(|p| p.config.name.eq_ignore_ascii_case(name)).or_else(|| read_printer(name))
    }

    fn stored_devmode(&self, name: &str) -> Option<DevMode> {
        self.0.devmodes.lock().ok()?.get(&name.to_lowercase()).cloned()
    }
}

impl SystemPrinters for Printers {
    fn printers(&self) -> Vec<PlotterConfig> {
        self.snapshot().into_iter().map(|p| p.config).collect()
    }

    fn default_printer(&self) -> Option<String> {
        let mut len = 0u32;
        // SAFETY: a size query: no buffer, a valid length pointer.
        let _ = unsafe { GetDefaultPrinterW(None, &mut len) };
        if len == 0 || len > 4096 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        // SAFETY: `buf` holds `len` characters, as the call asked for.
        let ok = unsafe { GetDefaultPrinterW(Some(PWSTR(buf.as_mut_ptr())), &mut len) };
        ok.as_bool().then(|| from_wide(&buf)).filter(|n| !n.is_empty())
    }

    fn properties(&self, printer: &str) -> Result<bool, String> {
        let name = wide(printer);
        let h = Handle::open(&name)?;
        // SAFETY: GetActiveWindow has no preconditions; a null window is allowed below.
        let hwnd = unsafe { GetActiveWindow() };
        let owner = (!hwnd.is_invalid()).then_some(hwnd);
        let stored = self.stored_devmode(printer);
        let mut out = DevMode::for_printer(owner, &h, &name).ok_or("the printer's driver did not answer")?;
        let mut mode = DM_IN_PROMPT.0 | DM_OUT_BUFFER.0;
        if stored.is_some() {
            mode |= DM_IN_BUFFER.0;
        }
        // SAFETY: `h` is an open printer handle, `name` is zero-terminated, `out` holds the
        // driver's full DEVMODE size and `stored` (when given) one this driver returned.
        let r = unsafe { DocumentPropertiesW(owner, h.0, PCWSTR(name.as_ptr()), Some(out.as_mut_ptr()), stored.as_ref().map(DevMode::as_ptr), mode) };
        match r {
            IDOK => {
                if let Ok(mut m) = self.0.devmodes.lock() {
                    m.insert(printer.to_lowercase(), out);
                }
                Ok(true)
            }
            IDCANCEL => Ok(false),
            _ => Err("the printer's Properties dialog could not be shown".into()),
        }
    }

    fn print(&self, job: &PrintJob) -> Result<Value, String> {
        let printer = self.printer(job.printer).ok_or_else(|| format!("printer `{}` is not installed", job.printer))?;
        let name = wide(&printer.config.name);
        let h = Handle::open(&name)?;
        let (paper_name, size, landscape) = job_paper(job.options);
        let mut dm = match self.stored_devmode(&printer.config.name) {
            Some(d) => d,
            None => DevMode::default_for(&h, &name).ok_or("the printer's driver did not answer")?,
        };
        let paper = pick_paper(&printer.papers, paper_name.as_deref(), size);
        dm.set(|d| {
            d.dmFields |= DM_ORIENTATION | DM_COPIES | DM_COLLATE;
            d.dmCollate = DMCOLLATE_TRUE;
            // SAFETY: writes to the printer half of the DEVMODE union, which a printer's DEVMODE uses.
            unsafe {
                let p = &mut d.Anonymous1.Anonymous1;
                p.dmOrientation = if landscape { DMORIENT_LANDSCAPE as i16 } else { DMORIENT_PORTRAIT as i16 };
                p.dmCopies = job.copies.clamp(1, 999) as i16;
                match (paper, size) {
                    (Some(pp), _) => {
                        p.dmPaperSize = pp.id;
                        d.dmFields |= DM_PAPERSIZE;
                        d.dmFields &= !(DM_PAPERLENGTH | DM_PAPERWIDTH);
                    }
                    (None, Some((w, hh))) => {
                        // A custom size, portrait, in tenths of a millimetre.
                        let tenth = |v: f64| (v * 10.0).round().clamp(1.0, f64::from(i16::MAX)) as i16;
                        p.dmPaperSize = DMPAPER_USER;
                        p.dmPaperWidth = tenth(w.min(hh));
                        p.dmPaperLength = tenth(w.max(hh));
                        d.dmFields |= DM_PAPERSIZE | DM_PAPERLENGTH | DM_PAPERWIDTH;
                    }
                    (None, None) => {}
                }
            }
        });
        // The driver checks the changes and fills in what follows from them.
        if let Some(mut merged) = DevMode::for_printer(None, &h, &name) {
            // SAFETY: as in `properties`, both buffers are this driver's DEVMODE size.
            let r = unsafe {
                DocumentPropertiesW(None, h.0, PCWSTR(name.as_ptr()), Some(merged.as_mut_ptr()), Some(dm.as_ptr()), DM_IN_BUFFER.0 | DM_OUT_BUFFER.0)
            };
            if r == IDOK {
                dm = merged;
            }
        }
        let dc = Dc::create(&name, &dm)?;
        let page = dc.page();
        let title = wide(job.title);
        let doc = DOCINFOW { cbSize: std::mem::size_of::<DOCINFOW>() as i32, lpszDocName: PCWSTR(title.as_ptr()), ..Default::default() };
        // SAFETY: `dc` is a valid printer DC and `doc` points at a zero-terminated title that
        // outlives the call. "Microsoft Print to PDF" asks for a file name here.
        if unsafe { StartDocW(dc.0, &doc) } <= 0 {
            return Err("the print job was cancelled or the printer refused it".into());
        }
        // SAFETY: a document was started on `dc`.
        if unsafe { StartPage(dc.0) } <= 0 {
            // SAFETY: as above.
            unsafe { AbortDoc(dc.0) };
            return Err("the printer could not start a page".into());
        }
        // SAFETY: `dc` is valid; halftone scaling wants the brush origin set after it.
        unsafe {
            SetStretchBltMode(dc.0, HALFTONE);
            let _ = SetBrushOrgEx(dc.0, 0, 0, None::<*mut POINT>);
        }
        let dpi = page.render_dpi();
        let mut tiles = 0u32;
        let sent = cadcraft_io::plotter::print_tiles(job.drawing, job.space, job.options, dpi, TILE, &mut |sheet, t| {
            let (x, y, w, hgt) = page.tile_rect(sheet.dpi, t.x, t.y, t.width, t.height);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: t.width as i32,
                    // Negative: rows run top-down.
                    biHeight: -(t.height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            debug_assert_eq!(t.bgra.len(), t.width as usize * t.height as usize * 4);
            if t.bgra.len() != t.width as usize * t.height as usize * 4 {
                return Err("a tile has the wrong size".into());
            }
            // SAFETY: `bgra` holds width x height 32-bit pixels as `bmi` describes them, and
            // stays alive for the call; `dc` has a page started.
            let r = unsafe {
                StretchDIBits(dc.0, x, y, w, hgt, 0, 0, t.width as i32, t.height as i32, Some(t.bgra.as_ptr().cast()), &bmi, DIB_RGB_COLORS, SRCCOPY)
            };
            if r <= 0 {
                return Err("the printer refused the image".into());
            }
            tiles += 1;
            Ok(())
        });
        let sheet = match sent {
            Ok(s) => s,
            Err(e) => {
                // SAFETY: a document is in progress on `dc`.
                unsafe { AbortDoc(dc.0) };
                return Err(e.to_string());
            }
        };
        // SAFETY: a page and a document are in progress on `dc`.
        let ended = unsafe { EndPage(dc.0) > 0 && EndDoc(dc.0) > 0 };
        if !ended {
            return Err("the printer did not finish the job".into());
        }
        let mut r = json!({
            "printer": printer.config.name,
            "paper": paper.map(|p| p.name.clone()),
            "copies": job.copies,
            "dpi": sheet.dpi,
            "printerDpi": page.dpi_x,
            "tiles": tiles,
        });
        // A driver that kept portrait for a landscape sheet (or the reverse) clips it.
        let sheet_wide = sheet.width > sheet.height;
        let page_wide = page.physical_w > page.physical_h;
        if sheet_wide != page_wide
            && let Some(o) = r.as_object_mut()
        {
            o.insert("warning".into(), json!("the printer kept the other orientation: check Landscape/Portrait in its Properties"));
        }
        Ok(r)
    }
}

/// An open printer, closed when dropped.
struct Handle(PRINTER_HANDLE);

impl Handle {
    fn open(name: &[u16]) -> Result<Handle, String> {
        let mut h = PRINTER_HANDLE::default();
        // SAFETY: `name` is zero-terminated and `h` is a valid out pointer.
        unsafe { OpenPrinterW(PCWSTR(name.as_ptr()), &mut h, None) }.map_err(|e| format!("the printer could not be opened ({e})"))?;
        Ok(Handle(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: the handle came from OpenPrinterW and is closed once.
        let _ = unsafe { ClosePrinter(self.0) };
    }
}

/// A printer device context, deleted when dropped.
struct Dc(HDC);

impl Dc {
    fn create(name: &[u16], dm: &DevMode) -> Result<Dc, String> {
        // SAFETY: `name` is zero-terminated and `dm` a DEVMODE this driver returned.
        let hdc = unsafe { CreateDCW(PCWSTR::null(), PCWSTR(name.as_ptr()), PCWSTR::null(), Some(dm.as_ptr())) };
        if hdc.is_invalid() { Err("the printer could not be opened for printing".into()) } else { Ok(Dc(hdc)) }
    }

    fn page(&self) -> DevicePage {
        page_of(self.0)
    }
}

impl Drop for Dc {
    fn drop(&mut self) {
        // SAFETY: the DC came from CreateDCW/CreateICW and is deleted once.
        let _ = unsafe { DeleteDC(self.0) };
    }
}

/// The page a printer DC (or information context) offers.
fn page_of(hdc: HDC) -> DevicePage {
    // SAFETY: `hdc` is a valid printer DC or IC.
    let cap = |i| f64::from(unsafe { GetDeviceCaps(Some(hdc), i) });
    let dpi = |v: f64| if v > 0.0 { v } else { 300.0 };
    DevicePage {
        dpi_x: dpi(cap(LOGPIXELSX)),
        dpi_y: dpi(cap(LOGPIXELSY)),
        offset_x: cap(PHYSICALOFFSETX),
        offset_y: cap(PHYSICALOFFSETY),
        physical_w: cap(PHYSICALWIDTH),
        physical_h: cap(PHYSICALHEIGHT),
        printable_w: cap(HORZRES),
        printable_h: cap(VERTRES),
    }
}

/// A driver's DEVMODE (public part and the driver's private data), 8-byte aligned.
#[derive(Clone)]
struct DevMode(Vec<u64>);

impl DevMode {
    fn zeroed(bytes: usize) -> DevMode {
        let bytes = bytes.max(std::mem::size_of::<DEVMODEW>());
        DevMode(vec![0u64; bytes.div_ceil(8)])
    }

    /// A buffer of the size the driver's DEVMODE needs.
    fn for_printer(owner: Option<HWND>, h: &Handle, name: &[u16]) -> Option<DevMode> {
        // SAFETY: a size query: no buffers.
        let size = unsafe { DocumentPropertiesW(owner, h.0, PCWSTR(name.as_ptr()), None, None, 0) };
        (size > 0).then(|| DevMode::zeroed(size as usize))
    }

    /// The printer's default settings.
    fn default_for(h: &Handle, name: &[u16]) -> Option<DevMode> {
        let mut d = DevMode::for_printer(None, h, name)?;
        // SAFETY: `d` holds the size the driver asked for.
        let r = unsafe { DocumentPropertiesW(None, h.0, PCWSTR(name.as_ptr()), Some(d.as_mut_ptr()), None, DM_OUT_BUFFER.0) };
        (r == IDOK).then_some(d)
    }

    fn as_ptr(&self) -> *const DEVMODEW {
        self.0.as_ptr().cast()
    }

    fn as_mut_ptr(&mut self) -> *mut DEVMODEW {
        self.0.as_mut_ptr().cast()
    }

    fn get(&self) -> &DEVMODEW {
        // SAFETY: the buffer is at least a DEVMODEW, 8-byte aligned, and holds one the driver
        // wrote (or zeros, a valid DEVMODEW).
        unsafe { &*self.as_ptr() }
    }

    fn set(&mut self, f: impl FnOnce(&mut DEVMODEW)) {
        // SAFETY: as in `get`, and the borrow is unique.
        f(unsafe { &mut *self.as_mut_ptr() });
    }

    /// The printer half of the union: paper id and orientation.
    fn paper_and_orientation(&self) -> (i16, i16) {
        // SAFETY: a printer DEVMODE uses the printer half of the union.
        unsafe { (self.get().Anonymous1.Anonymous1.dmPaperSize, self.get().Anonymous1.Anonymous1.dmOrientation) }
    }
}

/// The names of the installed printers (local and network connections).
fn printer_names() -> Vec<String> {
    let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
    let (mut needed, mut count) = (0u32, 0u32);
    // SAFETY: a size query: no buffer, valid out pointers. It "fails" with the size needed.
    let _ = unsafe { EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut needed, &mut count) };
    if needed == 0 {
        return Vec::new();
    }
    let mut buf = vec![0u64; (needed as usize).div_ceil(8)];
    // SAFETY: the u64 buffer is at least `needed` bytes, viewed as bytes for the call.
    let bytes = unsafe { std::slice::from_raw_parts_mut(buf.as_mut_ptr().cast::<u8>(), needed as usize) };
    // SAFETY: `bytes` is writable for its whole length; out pointers are valid.
    if unsafe { EnumPrintersW(flags, PCWSTR::null(), 4, Some(bytes), &mut needed, &mut count) }.is_err() {
        return Vec::new();
    }
    let count = (count as usize).min(needed as usize / std::mem::size_of::<PRINTER_INFO_4W>());
    // SAFETY: the spooler wrote `count` PRINTER_INFO_4W records at the start of the buffer
    // (aligned for them), their strings after them in the same buffer.
    let infos = unsafe { std::slice::from_raw_parts(buf.as_ptr().cast::<PRINTER_INFO_4W>(), count) };
    let mut names: Vec<String> = infos
        .iter()
        // SAFETY: each name is null or a zero-terminated string in `buf`, which is alive.
        .filter_map(|i| if i.pPrinterName.is_null() { None } else { unsafe { i.pPrinterName.to_string() }.ok() })
        .filter(|n| !n.trim().is_empty())
        .take(MAX_PRINTERS)
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

fn read_printers() -> Vec<Printer> {
    printer_names().iter().filter_map(|n| read_printer(n)).collect()
}

/// One printer: its papers, default paper and orientation, resolution and printable area.
fn read_printer(name: &str) -> Option<Printer> {
    let w = wide(name);
    let dev = PCWSTR(w.as_ptr());
    // SAFETY: a count query with no output buffer.
    let n = unsafe { DeviceCapabilitiesW(dev, PCWSTR::null(), DC_PAPERS, None, None) };
    if !(1..=MAX_DRIVER_PAPERS).contains(&n) {
        return None;
    }
    let count = n as usize;
    let mut ids = vec![0u16; count];
    let mut names = vec![0u16; count * 64];
    let mut sizes = vec![POINT::default(); count];
    // SAFETY: each buffer holds `count` entries of what the capability writes (WORD ids,
    // 64-character names, POINT sizes in tenths of a millimetre).
    let ok = unsafe {
        DeviceCapabilitiesW(dev, PCWSTR::null(), DC_PAPERS, Some(PWSTR(ids.as_mut_ptr())), None) == n
            && DeviceCapabilitiesW(dev, PCWSTR::null(), DC_PAPERNAMES, Some(PWSTR(names.as_mut_ptr())), None) == n
            && DeviceCapabilitiesW(dev, PCWSTR::null(), DC_PAPERSIZE, Some(PWSTR(sizes.as_mut_ptr().cast())), None) == n
    };
    if !ok {
        return None;
    }
    let papers: Vec<DriverPaper> = (0..count)
        .take(MAX_PAPERS)
        .map(|i| {
            let (a, b) = (f64::from(sizes[i].x) / 10.0, f64::from(sizes[i].y) / 10.0);
            DriverPaper { id: ids[i] as i16, name: from_wide(&names[i * 64..(i + 1) * 64]), width_mm: a.min(b), height_mm: a.max(b) }
        })
        .filter(|p| !p.name.trim().is_empty() && p.width_mm > 1.0)
        .collect();
    // The default settings and the printable area of the default paper.
    let defaults = Handle::open(&w).ok().and_then(|h| DevMode::default_for(&h, &w));
    let (paper_id, orient) = defaults.as_ref().map_or((0, DMORIENT_PORTRAIT as i16), DevMode::paper_and_orientation);
    // The printable area as a portrait page (papers are listed portrait).
    let portrait = defaults.clone().map(|mut d| {
        d.set(|dm| {
            dm.dmFields |= DM_ORIENTATION;
            // The printer half of the union (a plain field write).
            dm.Anonymous1.Anonymous1.dmOrientation = DMORIENT_PORTRAIT as i16;
        });
        d
    });
    // SAFETY: `dev` is zero-terminated; the IC is deleted below.
    let ic = unsafe { CreateICW(PCWSTR::null(), dev, PCWSTR::null(), portrait.as_ref().map(DevMode::as_ptr)) };
    let page = if ic.is_invalid() {
        None
    } else {
        let p = page_of(ic);
        // SAFETY: created above, deleted once.
        let _ = unsafe { DeleteDC(ic) };
        Some(p)
    };
    let margins = page.map_or([6.35; 4], |p| p.margins_mm());
    let default_paper = papers.iter().find(|p| p.id == paper_id).or(papers.first()).map(|p| p.name.clone()).unwrap_or_default();
    let config = PlotterConfig {
        name: name.to_string(),
        description: "Windows printer".into(),
        output: PlotOutput::Png,
        resolution: page.map_or(300.0, |p| p.dpi_x.min(p.dpi_y)) as u32,
        orientation: if orient == DMORIENT_LANDSCAPE as i16 { Orientation::Landscape } else { Orientation::Portrait },
        default_paper,
        papers: papers.iter().map(|p| DevicePaper { name: p.name.clone(), width: p.width_mm, height: p.height_mm, margins }).collect(),
        system: true,
    };
    Some(Printer { config, papers })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On a real Windows PC: every installed printer reads without panicking, with sane papers.
    /// (Lists nothing on a machine without printers.)
    #[test]
    fn installed_printers_read_cleanly() {
        for p in read_printers() {
            let c = &p.config;
            assert!(!c.name.is_empty() && c.system);
            assert!(c.resolution >= 72, "{}: {} dpi", c.name, c.resolution);
            for paper in &c.papers {
                assert!(paper.width > 0.0 && paper.height >= paper.width, "{}: {paper:?}", c.name);
            }
            eprintln!("{}: {} papers, default {}, {} dpi", c.name, c.papers.len(), c.default_paper, c.resolution);
        }
    }
}
