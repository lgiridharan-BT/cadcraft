// Added by BridgeTower GP, December 2026. See BRIDGETOWER-CHANGES.md.
//! More hatch patterns under the names CAD users know (material, block and brick, roofing and
//! flooring patterns, and the ISO 128 line patterns). Like the rest of the library these
//! definitions were written for CADCraft: the geometry is drawn from each pattern's description,
//! not copied from another program's pattern file. Lengths are inches (a metric drawing scales
//! them by 25.4, [`super::pattern_for`]); the architectural ones are full size, as CAD programs
//! ship them, and the ISO ones are defined in millimetres for a 1 mm pen (ISO 128-20).

use super::{HatchPattern, PatternLine, pl};

/// Millimetres in inches.
const MM: f64 = 1.0 / 25.4;

pub(super) fn patterns() -> Vec<HatchPattern> {
    let mut v = vec![
        HatchPattern {
            name: "ANGLE",
            description: "Angle steel",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 0.25), &[0.1875, -0.0625]), pl(90.0, (0.0, 0.0), (0.0, 0.25), &[0.1875, -0.0625])],
        },
        HatchPattern {
            name: "BOX",
            description: "Box steel",
            lines: vec![
                pl(0.0, (0.0, 0.0), (0.0, 0.5), &[]),
                pl(90.0, (0.0, 0.0), (0.0, 0.5), &[]),
                pl(0.0, (0.125, 0.125), (0.0, 0.5), &[0.25, -0.25]),
                pl(0.0, (0.125, 0.375), (0.0, 0.5), &[0.25, -0.25]),
                pl(90.0, (0.125, 0.125), (0.0, 0.5), &[0.25, -0.25]),
                pl(90.0, (0.375, 0.125), (0.0, 0.5), &[0.25, -0.25]),
            ],
        },
        HatchPattern {
            name: "BRASS",
            description: "Brass material",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 0.25), &[]), pl(0.0, (0.0, 0.125), (0.0, 0.25), &[0.125, -0.0625])],
        },
        HatchPattern {
            name: "CLAY",
            description: "Clay material",
            lines: vec![
                pl(0.0, (0.0, 0.0), (0.0, 0.1875), &[]),
                pl(0.0, (0.0, 0.03125), (0.0, 0.1875), &[]),
                pl(0.0, (0.0, 0.0625), (0.0, 0.1875), &[]),
                pl(0.0, (0.0, 0.125), (0.0, 0.1875), &[0.1875, -0.125]),
            ],
        },
        HatchPattern {
            name: "CORK",
            description: "Cork material",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 0.125), &[]), pl(135.0, (0.0625, 0.0), (0.0, 0.176777), &[0.088388, -0.088388])],
        },
        HatchPattern {
            name: "DOLMIT",
            description: "Geological rock layering",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 0.25), &[]), pl(45.0, (0.0, 0.0), (-0.353553, 0.353553), &[0.353553, -0.353553])],
        },
        HatchPattern {
            name: "FLEX",
            description: "Flexible material",
            // Staggered dashes, each with a short rising tick from its end.
            lines: vec![pl(0.0, (0.0, 0.0), (0.25, 0.25), &[0.25, -0.25]), pl(45.0, (0.25, 0.0), (0.0, 0.353553), &[0.176777, -0.176777])],
        },
        HatchPattern {
            name: "GRATE",
            description: "Grated area",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 0.03125), &[]), pl(90.0, (0.0, 0.0), (0.0, 0.125), &[])],
        },
        HatchPattern {
            name: "INSUL",
            description: "Insulation material",
            lines: vec![
                pl(0.0, (0.0, 0.0), (0.0, 0.375), &[]),
                pl(0.0, (0.0, 0.125), (0.0, 0.375), &[0.125, -0.125]),
                pl(0.0, (0.0, 0.25), (0.0, 0.375), &[0.125, -0.125]),
            ],
        },
        HatchPattern { name: "MUDST", description: "Mud and sand", lines: vec![pl(0.0, (0.0, 0.0), (0.25, 0.125), &[0.125, -0.0625, 0.0, -0.0625])] },
        HatchPattern {
            name: "PLAST",
            description: "Plastic material",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 0.25), &[]), pl(0.0, (0.0, 0.03125), (0.0, 0.25), &[]), pl(0.0, (0.0, 0.0625), (0.0, 0.25), &[])],
        },
        HatchPattern {
            name: "PLASTI",
            description: "Plastic material with a dashed layer",
            lines: vec![
                pl(0.0, (0.0, 0.0), (0.0, 0.25), &[]),
                pl(0.0, (0.0, 0.03125), (0.0, 0.25), &[]),
                pl(0.0, (0.0, 0.0625), (0.0, 0.25), &[]),
                pl(0.0, (0.0, 0.15625), (0.0, 0.25), &[0.125, -0.0625]),
            ],
        },
        HatchPattern {
            name: "SACNCR",
            description: "Concrete",
            lines: vec![pl(45.0, (0.0, 0.0), (0.0, 0.09375), &[]), pl(45.0, (0.066291, 0.0), (0.0, 0.09375), &[0.0, -0.09375])],
        },
        HatchPattern {
            name: "STEEL",
            description: "Steel material",
            lines: vec![pl(45.0, (0.0, 0.0), (0.0, 0.125), &[]), pl(45.0, (0.0, 0.0625), (0.0, 0.125), &[])],
        },
        HatchPattern {
            name: "SWAMP",
            description: "Swampy area",
            // Short dashes, each with a tuft of three strokes rising from its middle.
            lines: vec![
                pl(0.0, (0.0, 0.0), (0.5, 0.5), &[0.125, -0.875]),
                pl(90.0, (0.0625, 0.0), (0.5, 0.5), &[0.0625, -0.9375]),
                pl(45.0, (0.0625, 0.0), (0.0, std::f64::consts::FRAC_1_SQRT_2), &[0.05, 0.05 - std::f64::consts::FRAC_1_SQRT_2]),
                pl(135.0, (0.0625, 0.0), (0.0, std::f64::consts::FRAC_1_SQRT_2), &[0.05, 0.05 - std::f64::consts::FRAC_1_SQRT_2]),
            ],
        },
        HatchPattern {
            name: "TRANS",
            description: "Heat transfer material",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 0.25), &[]), pl(0.0, (0.0, 0.125), (0.0, 0.25), &[0.125, -0.125])],
        },
        HatchPattern { name: "TRIANG", description: "Equilateral triangles", lines: triangles(0.1875) },
        // Architectural patterns, full size in inches.
        HatchPattern {
            name: "AR-B816",
            description: "8x16 block elevation stretcher bond",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 8.0), &[]), pl(90.0, (0.0, 0.0), (8.0, 8.0), &[8.0, -8.0])],
        },
        HatchPattern {
            name: "AR-B816C",
            description: "8x16 block elevation stretcher bond with mortar joints",
            lines: vec![
                pl(0.0, (0.0, 0.0), (0.0, 8.0), &[]),
                pl(0.0, (0.0, 0.375), (0.0, 8.0), &[]),
                pl(90.0, (0.0, 0.375), (8.0, 8.0), &[7.625, -8.375]),
                pl(90.0, (0.375, 0.375), (8.0, 8.0), &[7.625, -8.375]),
            ],
        },
        HatchPattern {
            name: "AR-B88",
            description: "8x8 block elevation stretcher bond",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 8.0), &[]), pl(90.0, (0.0, 0.0), (8.0, 4.0), &[8.0, -8.0])],
        },
        HatchPattern {
            name: "AR-BRELM",
            description: "Standard brick elevation English bond",
            lines: vec![
                pl(0.0, (0.0, 0.0), (0.0, 2.666667), &[]),
                pl(90.0, (0.0, 0.0), (0.0, 8.0), &[2.666667, -2.666667]),
                pl(90.0, (2.0, 2.666667), (0.0, 4.0), &[2.666667, -2.666667]),
            ],
        },
        HatchPattern {
            name: "AR-BRSTD",
            description: "Standard brick elevation",
            lines: vec![pl(0.0, (0.0, 0.0), (0.0, 2.666667), &[]), pl(90.0, (0.0, 0.0), (2.666667, 4.0), &[2.666667, -2.666667])],
        },
        HatchPattern { name: "AR-HBONE", description: "Standard brick herringbone pattern @ 45 degrees", lines: herringbone(4.0) },
        HatchPattern { name: "AR-PARQ1", description: "2x12 parquet flooring: pattern of 12x12", lines: parquet(12.0, 2.0) },
        HatchPattern {
            name: "AR-RROOF",
            description: "Roof shingle texture",
            lines: vec![
                // Courses 6" apart, each with broken lines of uneven length.
                pl(0.0, (0.0, 0.0), (5.5, 6.0), &[15.0, -2.0, 5.0, -1.0]),
                pl(0.0, (1.33, 2.0), (-3.0, 6.0), &[3.0, -0.33, 6.0, -0.75]),
                pl(0.0, (0.5, 4.0), (5.2, 6.0), &[8.0, -1.4, 4.0, -1.0]),
            ],
        },
    ];
    v.extend(iso_patterns());
    v
}

/// Equilateral triangles of side `a`, pointing up, in rows `a·√3` apart, each row shifted by `a`.
fn triangles(a: f64) -> Vec<PatternLine> {
    let h = a * 3f64.sqrt();
    vec![pl(0.0, (0.0, 0.0), (a, h), &[a, -a]), pl(60.0, (0.0, 0.0), (-a, h), &[a, -a]), pl(120.0, (a, 0.0), (a, h), &[a, -a])]
}

/// Herringbone of bricks `w` by `2w`, turned 45°. Along each joint line a run of `3w` (a long
/// side and a short one) alternates with a gap of `w`; each line's run starts `w` further along.
fn herringbone(w: f64) -> Vec<PatternLine> {
    let (c, s) = (45f64.to_radians().cos(), 45f64.to_radians().sin());
    // The unturned horizontal family starts at (-w, 0); turned by 45° that is:
    let o = (-w * c, -w * s);
    vec![pl(45.0, o, (w, w), &[3.0 * w, -w]), pl(135.0, (0.0, 0.0), (-w, w), &[3.0 * w, -w])]
}

/// Basket-weave parquet: `square`-sized squares of strips `strip` wide, the strips running up
/// and down in one square and across in its neighbours.
fn parquet(square: f64, strip: f64) -> Vec<PatternLine> {
    let n = (square / strip).round() as i32;
    let mut v = Vec::new();
    for k in 0..=n {
        let at = strip * f64::from(k);
        v.push(pl(90.0, (at, 0.0), (square, square), &[square, -square]));
        v.push(pl(0.0, (square, at), (square, square), &[square, -square]));
    }
    v
}

/// The ISO 128 line patterns as hatches: horizontal lines 5 mm apart, dashed as the ISO line
/// type of the same number for a 1 mm pen (dash 12, long dash 24, short dash 6, gap 3, dot 0).
fn iso_patterns() -> Vec<HatchPattern> {
    const DASH: f64 = 12.0;
    const LONG: f64 = 24.0;
    const SHORT: f64 = 6.0;
    const GAP: f64 = -3.0;
    const DOT: f64 = 0.0;
    let table: [(&'static str, &'static str, &[f64]); 14] = [
        ("ACAD_ISO02W100", "ISO dashed line", &[DASH, GAP]),
        ("ACAD_ISO03W100", "ISO dashed line with long spaces", &[DASH, -18.0]),
        ("ACAD_ISO04W100", "ISO long dash dot", &[LONG, GAP, DOT, GAP]),
        ("ACAD_ISO05W100", "ISO long dash double dot", &[LONG, GAP, DOT, GAP, DOT, GAP]),
        ("ACAD_ISO06W100", "ISO long dash triple dot", &[LONG, GAP, DOT, GAP, DOT, GAP, DOT, GAP]),
        ("ACAD_ISO07W100", "ISO dotted line", &[DOT, GAP]),
        ("ACAD_ISO08W100", "ISO long dash short dash", &[LONG, GAP, SHORT, GAP]),
        ("ACAD_ISO09W100", "ISO long dash double short dash", &[LONG, GAP, SHORT, GAP, SHORT, GAP]),
        ("ACAD_ISO10W100", "ISO dash dot", &[DASH, GAP, DOT, GAP]),
        ("ACAD_ISO11W100", "ISO double dash dot", &[DASH, GAP, DASH, GAP, DOT, GAP]),
        ("ACAD_ISO12W100", "ISO dash double dot", &[DASH, GAP, DOT, GAP, DOT, GAP]),
        ("ACAD_ISO13W100", "ISO double dash double dot", &[DASH, GAP, DASH, GAP, DOT, GAP, DOT, GAP]),
        ("ACAD_ISO14W100", "ISO dash triple dot", &[DASH, GAP, DOT, GAP, DOT, GAP, DOT, GAP]),
        ("ACAD_ISO15W100", "ISO double dash triple dot", &[DASH, GAP, DASH, GAP, DOT, GAP, DOT, GAP, DOT, GAP]),
    ];
    table
        .into_iter()
        .map(|(name, description, dashes)| {
            let dashes: Vec<f64> = dashes.iter().map(|d| d * MM).collect();
            HatchPattern { name, description, lines: vec![pl(0.0, (0.0, 0.0), (0.0, 5.0 * MM), &dashes)] }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_new_and_every_line_is_sound() {
        let ours = patterns();
        let all = super::super::standard_patterns();
        for p in &ours {
            assert_eq!(all.iter().filter(|q| q.name == p.name).count(), 1, "{} is listed once", p.name);
            assert!(!p.lines.is_empty(), "{}", p.name);
            for l in &p.lines {
                assert!(l.delta.1.abs() > 1e-9, "{}: lines must be apart", p.name);
                assert!(l.dashes.iter().all(|d| d.is_finite()), "{}", p.name);
                assert!(l.dashes.is_empty() || l.dashes.iter().any(|d| *d < 0.0), "{}: a dashed line needs a gap", p.name);
            }
        }
        assert_eq!(ours.iter().filter(|p| p.name.starts_with("ACAD_ISO")).count(), 14);
        assert_eq!(parquet(12.0, 2.0).len(), 14);
    }
}
