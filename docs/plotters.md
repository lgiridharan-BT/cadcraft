# Plotters

A plotter (output device) decides what a plot writes and on which paper sizes. Page setups
and plots pick a device and one of its papers. Each paper carries margins, which bound its
printable area. Layouts show the printable area as a dashed outline on the sheet.

## Devices

The built-in devices come first:

| Device | Output |
|---|---|
| `CADCraft PDF` | vector PDF |
| `CADCraft PNG` | raster PNG on white paper at the device resolution (300 dpi) |
| `CADCraft SVG` | vector SVG |

They offer the standard sizes:

- ISO 216 A0–A6 and B0–B5
- ANSI A–E and Legal
- ARCH A–E and E1

ISO sheets have 5 mm margins. Inch sheets have quarter-inch (6.35 mm) margins. A page setup
with the device `None` plots to PDF on the page setup's paper, as before.

User devices are files in our own format, kept in the `plotters` folder of the CADCraft
settings directory:

| System | Folder |
|---|---|
| Linux and FreeBSD | `$XDG_CONFIG_HOME/cadcraft/plotters` or `~/.config/cadcraft/plotters` |
| macOS | `~/Library/Application Support/CADCraft/plotters` |
| Windows | `%APPDATA%\CADCraft\plotters` |

`CADCRAFT_CONFIG_DIR` replaces the settings directory; empty means none (`cadcraft-cli`:
`--config-dir`, which falls back to the same variable). On the web, devices last for the
session unless the host provides storage (`cmd::plotters::set_plotter_store`). Binary `.pc3`
files are not read; we haven't found a public specification of that format.

## Files

`<name>.plotter.json`, UTF-8 JSON with a format marker:

```json
{
  "cadcraftPlotter": 1,
  "name": "Office A3",
  "description": "Raster proofs",
  "output": "png",
  "resolution": 150,
  "orientation": "landscape",
  "defaultPaper": "A3 borderless",
  "papers": [
    { "name": "A3 borderless", "width": 297, "height": 420, "margins": [0, 0, 0, 0] },
    { "name": "ISO A4 (210.00 x 297.00 MM)", "width": 210, "height": 297, "margins": [5, 5, 5, 5] }
  ]
}
```

- `output` is `pdf`, `png` or `svg`.
- `resolution` is in dots per inch (50–2400) and applies to PNG.
- `orientation` (`portrait` or `landscape`) is used when a page setup switches to the device.
- Paper sizes are in millimetres on the portrait sheet. `margins` are left, bottom, right and
  top, in mm.

Reading fixes hostile values:

- Sizes are kept within 1–5080 mm, and width and height are swapped to portrait.
- Margins are kept within 0–1000 mm. Margins that leave no printable area are dropped.
- Paper names are unique, and a device keeps at most 512 papers.
- A missing or unknown `defaultPaper` becomes the first paper.
- Files over 1 MB are refused.

In the file name, characters other than letters, digits, spaces and `-_()+,` become `_`.

## Commands

- `plottermanager {action, …}` (also **File ▸ Plotter Manager...**) manages the devices:
  - `list` (the default) shows the built-in devices first.
  - `get {name}` returns a device.
  - `new {name, from?, output?, …}` copies `from`, or the built-in device for `output` with
    the standard papers.
  - `set {name, description?, output?, resolution?, orientation?, defaultPaper?, paper?: {name,
    width, height, margins?}, removePaper?}` edits a device. `paper` adds a paper or replaces
    the one of that name.
  - `delete {name}` removes a device.
  - `load {text, name?}` stores a device file's contents.
  - `save {name, path?}` writes the file to `path`, or returns it as `text`.

  Built-in devices can't be edited or deleted.
- Typed `PLOTTERMANAGER` or `-PLOTTERMANAGER` prompts for an option:
  - `?` lists the devices.
  - `New` asks for a name and an output (`Pdf`, `PNg`, `Svg`).
  - `Delete` asks for a device.
  - `Paper` asks for a device, a paper name and `width,height` in mm, and adds that paper.
- `pagesetup {layout, device, paper?}` sets the layout's device. `paper` names one of the
  device's papers, or a standard size by its short name (`A3`, `Letter`). The paper's
  margins become the layout's printable area. Without `paper`, a device change keeps the
  current paper if the device has it, else takes the device's default paper. A device change
  also takes the device's orientation unless `landscape` is given. `device: "None"` clears it.
- `plot {device?, paper?, …}` plots with `device`, or with the layout's page setup device.
  - The device sets the output and resolution.
  - `paper` (one of the device's papers) sets the size and margins for this plot.
  - A model-space plot without `paper` uses the device's default paper and orientation.
  - For Model plots, `center` defaults to `true`, preserving the existing centered output. Set
    `center: false` with `offset: [x, y]` to place the plotted bounds' lower-left corner from the
    printable area's lower-left origin; offsets are millimetres, default to `[0, 0]`, and are
    bounded to ±100,000 mm. PDF and PNG support these controls. SVG plots keep their extents view;
    an active offset is rejected rather than ignored. Layout plots do not use model offsets.
  - `exportpdf` takes the same options and always writes PDF.

Model-space PDF plots apply the device paper's margins as the printable area (#633; `io/src/pdf.rs`),
as PNG plots do. SVG plots show a layout's whole sheet, or the model-space extents.

## Plot transparency

Objects plot with their transparency (their own, their layer's when ByLayer, the block
reference's when ByBlock) only when asked, as in AutoCAD:

- `pagesetup {layout, plotTransparency: bool}` stores the layout's "Plot transparency" (off by
  default). The Page Setup Manager and the Plot dialog have the checkbox.
- `plot {plotTransparency?: bool}` (and `exportpdf`, `preview`) overrides it for one plot.
  Model-space plots have it off unless asked.
- `PLOTTRANSPARENCYOVERRIDE` decides first: 0 never plots transparency, 1 (default) uses the
  setting above, 2 always plots it.

PDF plots write it as alpha (`/ExtGState` with `/ca` and `/CA`), PNG plots blend it, SVG plots use
`opacity`. A plot without transparency is written exactly as before. The DXF plot layout flags
have no bit for the option, so it isn't saved in DXF or DWG files.

On screen, `TRANSPARENCYDISPLAY` (on by default; the status bar's Transparency button) shows
transparency; PNG and SVG exports of a drawing always draw it.

## System printers (BridgeTower GP, Windows)

On Windows, every installed printer and plotter (Settings ▸ Printers & scanners: office printers,
large-format plotters, network and USB printers, "Microsoft Print to PDF") is a device after the
built-in ones. The list is read in the background at start-up and again every minute.

- Its papers are the driver's (names, sizes and printable area), and its resolution is the
  driver's.
- **Properties...** beside the device in the Plot dialog and Page Setup opens the driver's own
  settings (paper source, quality, colour and so on). They are kept for the session's prints.
- The Plot dialog's **Number of copies** and **Plot to file** work as in AutoCAD.
- `plot {device: "<printer>", copies?: 1-999}` prints instead of writing a file. A layout prints
  on its page setup's paper; `layouts` prints each sheet as its own job. With `path`, the sheet is
  written as an image instead. EXPORTPDF never prints.

CADCraft draws the sheet itself at the printer's resolution (at most 600 dpi), with the plot
style table, lineweights and transparency, and sends it to the printer through GDI in 2048-pixel
tiles. A 36 x 48 in sheet never needs one huge image. The code is `crates/winprint` (the only crate
with `unsafe` Win32 calls, each with a SAFETY note).

Other systems list no system printers yet (CUPS on macOS and Linux is upstream PR #755). Binary
`.pc3` files are not read.

## Plot options (BridgeTower GP)

The Plot dialog and Page Setup have AutoCAD's Plot options. PAGESETUP and PLOT take the same
names:

- **Plot with plot styles** (`plotWithPlotStyles`, DXF plot layout flag 32): off plots every
  object with its own colour, lineweight and linetype, whatever the plot style table.
- **Plot paperspace last** (`plotPaperspaceLast`, flag 512, layouts): on plots the viewports
  first and the sheet's own objects over them; off plots the sheet's objects first.
- **Hide paperspace objects** (`hidePaperspaceObjects`, flag 8, layouts): kept and saved for
  AutoCAD. CADCraft plots 2D, where it changes nothing.
- **Plot stamp on** (`plotStamp`): prints the drawing name, layout, date and time (UTC), device,
  paper and scale along the printable area's lower-left edge. AutoCAD keeps this outside the
  drawing, so it is kept for the session and in JSON, not in DXF/DWG.
- **Plot upside-down** (`upsideDown`, plot rotation 2/3): turns the sheet half a turn.
- **Save changes to layout** (Plot dialog, layouts): OK also stores the settings in the layout's
  page setup, as Apply to Layout does.

The Plot dialog starts on the device the last plot used, else the Windows default printer, as
AutoCAD does. "None" (a PDF file) stays in the list.

## Options ▸ Files and Plot and Publish (BridgeTower GP)

- **Printer Configuration Search Path** (Options ▸ Files, `plottersFolder`): where plotter
  configurations are read from and saved; empty is the settings folder's `plotters`. A shared
  network folder lets the office use the same configurations.
- **Plot Style Table Search Path** (`plotStylesFolder`): the Plot Styles folder; empty is the
  settings folder's `plotstyles`.
- **Default output device** (Options ▸ Plot and Publish, `defaultOutputDevice`,
  `useLastPlotSettings`): with "Use last successful plot settings" (the default) the Plot dialog
  starts on the device the last plot used; with "Use as default output device" on the device
  chosen there (empty: the Windows default printer; "None": a PDF file). A device that is not
  installed is skipped. The last device is kept across restarts.
- **Default location for plot to file** (`plotToFileFolder`): where the Save dialog starts.
- **Plot Stamp Settings** (PLOTSTAMP, also from the Plot dialog): drawing name, layout name, date
  and time, login name, device name, paper size, plot scale and two user-defined fields.
  `plotstamp {"login": true, "user1": "Job 2041"}` sets them from scripts.

These are user settings kept in the profile with the other Options, not in the drawing.
