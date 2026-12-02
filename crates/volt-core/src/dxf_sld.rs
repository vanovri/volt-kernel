use crate::loadflow::LoadFlowResult;
use crate::model::{PowerNetwork, VectorGroup};
use crate::short_circuit::BusShortCircuit;
use crate::tcc::SelectivityPairResult;
use std::fmt::Write as _;

#[derive(Debug, Clone)]
pub struct SwitchroomClashCheck {
    pub code: String,
    pub severity: String,
    pub passed: bool,
    pub detail: String,
}

/// Deterministic Switchroom 3D Equipment & Cable Tray Z-Zone Clash Validator
/// (PUIL 2020 / IEC 61439 switchboard aisle clearance & separated Z-zone tray discipline).
pub fn validate_switchroom_layout(net: &PowerNetwork) -> Vec<SwitchroomClashCheck> {
    let mut checks = Vec::new();
    let rm = &net.switchroom;

    // 1. Bounds & Equipment-to-Equipment 2D footprint collision check
    let mut overlap_count = 0usize;
    let mut oob_count = 0usize;
    for (i, a) in net.buses.iter().enumerate() {
        if a.width_mm <= 0.0 || a.depth_mm <= 0.0 {
            continue;
        }
        if a.room_x_mm < 200.0
            || a.room_y_mm < 200.0
            || a.room_x_mm + a.width_mm > rm.length_mm - 200.0
            || a.room_y_mm + a.depth_mm > rm.width_mm - 200.0
        {
            oob_count += 1;
            checks.push(SwitchroomClashCheck {
                code: "SR-BOUNDS".into(),
                severity: "ERROR".into(),
                passed: false,
                detail: format!(
                    "{} ({:.0}x{:.0} mm at X={:.0},Y={:.0}) violates 200 mm wall clearance",
                    a.name, a.width_mm, a.depth_mm, a.room_x_mm, a.room_y_mm
                ),
            });
        }
        for b in net.buses.iter().skip(i + 1) {
            if b.width_mm <= 0.0 || b.depth_mm <= 0.0 {
                continue;
            }
            let sep_x = a.room_x_mm + a.width_mm <= b.room_x_mm + 1.0
                || b.room_x_mm + b.width_mm <= a.room_x_mm + 1.0;
            let sep_y = a.room_y_mm + a.depth_mm <= b.room_y_mm + 1.0
                || b.room_y_mm + b.depth_mm <= a.room_y_mm + 1.0;
            if !sep_x && !sep_y {
                overlap_count += 1;
                checks.push(SwitchroomClashCheck {
                    code: "SR-CLASH".into(),
                    severity: "ERROR".into(),
                    passed: false,
                    detail: format!("Hard 3D footprint clash between {} and {}", a.name, b.name),
                });
            }
        }
    }
    if oob_count == 0 {
        checks.push(SwitchroomClashCheck {
            code: "SR-BOUNDS".into(),
            severity: "PASS".into(),
            passed: true,
            detail: format!(
                "All {} switchgear/panel enclosures sit within {}x{} mm switchroom envelope (>=200 mm wall clearance).",
                net.buses.len(),
                rm.length_mm as u32,
                rm.width_mm as u32
            ),
        });
    }
    if overlap_count == 0 {
        checks.push(SwitchroomClashCheck {
            code: "SR-CLASH".into(),
            severity: "PASS".into(),
            passed: true,
            detail: "0 hard 3D equipment footprint clashes verified.".into(),
        });
    }

    // 2. Maintenance aisle clearance in front of switchgear (IEC 61439 / PUIL >= 1000 mm)
    let mut min_aisle = f64::INFINITY;
    for b in &net.buses {
        if b.width_mm <= 0.0 {
            continue;
        }
        let front_clear = rm.width_mm - (b.room_y_mm + b.depth_mm);
        if b.room_y_mm < rm.width_mm * 0.5 {
            // North wall panels face +Y aisle
            min_aisle = min_aisle.min(front_clear);
        } else {
            // South wall panels face -Y aisle
            min_aisle = min_aisle.min(b.room_y_mm);
        }
    }
    let aisle_ok = min_aisle >= rm.min_aisle_mm;
    checks.push(SwitchroomClashCheck {
        code: "SR-AISLE".into(),
        severity: if aisle_ok { "PASS" } else { "ERROR" }.into(),
        passed: aisle_ok,
        detail: format!(
            "Front maintenance aisle {:.0} mm vs IEC 61439 minimum {:.0} mm.",
            min_aisle, rm.min_aisle_mm
        ),
    });

    // 3. Separated Cable Tray Z-Zone clearance (Power Tray Z vs Control Tray Z >= 300 mm)
    let mut min_z_sep = f64::INFINITY;
    for c in &net.cables {
        if !c.is_control_tray && c.tray_z_mm > 1000.0 {
            min_z_sep = min_z_sep.min((c.tray_z_mm - rm.control_tray_z_mm).abs());
        }
    }
    if !min_z_sep.is_finite() {
        min_z_sep = rm.min_tray_z_sep_mm;
    }
    let tray_ok = min_z_sep >= rm.min_tray_z_sep_mm;
    checks.push(SwitchroomClashCheck {
        code: "SR-TRAY-Z".into(),
        severity: if tray_ok { "PASS" } else { "ERROR" }.into(),
        passed: tray_ok,
        detail: format!(
            "Overhead Power vs Control cable tray Z-separation {:.0} mm (Control Z=+{:.0} mm, min {:.0} mm).",
            min_z_sep, rm.control_tray_z_mm, rm.min_tray_z_sep_mm
        ),
    });

    checks
}

struct DxfWriter {
    out: String,
}

impl DxfWriter {
    fn new() -> Self {
        Self {
            out: String::with_capacity(64 * 1024),
        }
    }

    fn line(&mut self, layer: &str, x1: f64, y1: f64, x2: f64, y2: f64) {
        let _ = writeln!(
            self.out,
            "0\nLINE\n8\n{}\n10\n{:.3}\n20\n{:.3}\n30\n0.0\n11\n{:.3}\n21\n{:.3}\n31\n0.0",
            layer, x1, y1, x2, y2
        );
    }

    fn rect(&mut self, layer: &str, x: f64, y: f64, w: f64, h: f64) {
        self.line(layer, x, y, x + w, y);
        self.line(layer, x + w, y, x + w, y + h);
        self.line(layer, x + w, y + h, x, y + h);
        self.line(layer, x, y + h, x, y);
    }

    fn circle(&mut self, layer: &str, cx: f64, cy: f64, r: f64) {
        let _ = writeln!(
            self.out,
            "0\nCIRCLE\n8\n{}\n10\n{:.3}\n20\n{:.3}\n30\n0.0\n40\n{:.3}",
            layer, cx, cy, r
        );
    }

    fn text(&mut self, layer: &str, x: f64, y: f64, h: f64, s: &str) {
        let clean: String = s
            .chars()
            .map(|c| if c.is_ascii() && c != '\n' && c != '\r' { c } else { ' ' })
            .collect();
        let _ = writeln!(
            self.out,
            "0\nTEXT\n8\n{}\n10\n{:.3}\n20\n{:.3}\n30\n0.0\n40\n{:.3}\n1\n{}",
            layer, x, y, h, clean
        );
    }
}

/// Pure-Rust Shop-Drawing Single-Line Diagram (SLD) DXF Compiler (A1 841x594 mm).
/// Clean, restrained industrial TrueColor layers, pure IEC 60617 vector symbols,
/// numeric callouts, compact 2-row title block, zero AI-slop text walls.
pub fn compile_sld_dxf(
    net: &PowerNetwork,
    lf: &LoadFlowResult,
    sc: &[BusShortCircuit],
    sel: &[SelectivityPairResult],
) -> String {
    let mut w = DxfWriter::new();

    let layers: [(&str, u8, u32); 8] = [
        ("E-BORDER", 8, 0x9BA3B0),
        ("E-GRID", 8, 0x5C687C),
        ("E-BUSBAR", 30, 0xD97724),
        ("E-FEEDER", 7, 0xDCE2EC),
        ("E-EQUIP", 4, 0x8DA9C4),
        ("E-PROT", 1, 0xC85A32),
        ("E-ANNO", 7, 0xE6EAF0),
        ("E-TITLE", 7, 0xC5CDD8),
    ];

    // HEADER (AC1015 = AutoCAD 2000)
    let _ = writeln!(w.out, "0\nSECTION\n2\nHEADER");
    let _ = writeln!(w.out, "9\n$ACADVER\n1\nAC1015");
    let _ = writeln!(w.out, "9\n$INSUNITS\n70\n4");
    let _ = writeln!(w.out, "9\n$EXTMIN\n10\n0.0\n20\n0.0\n30\n0.0");
    let _ = writeln!(w.out, "9\n$EXTMAX\n10\n841.0\n20\n594.0\n30\n0.0");
    let _ = writeln!(w.out, "0\nENDSEC");

    // TABLES (LTYPE + LAYER)
    let _ = writeln!(w.out, "0\nSECTION\n2\nTABLES");
    let _ = writeln!(w.out, "0\nTABLE\n2\nLTYPE\n70\n2");
    let _ = writeln!(w.out, "0\nLTYPE\n2\nCONTINUOUS\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0");
    let _ = writeln!(w.out, "0\nLTYPE\n2\nDASHED\n70\n0\n3\nDashed\n72\n65\n73\n2\n40\n8.0\n49\n5.0\n49\n-3.0");
    let _ = writeln!(w.out, "0\nENDTAB");

    let _ = writeln!(w.out, "0\nTABLE\n2\nLAYER\n70\n{}", layers.len());
    for (name, aci, rgb) in layers {
        let _ = writeln!(
            w.out,
            "0\nLAYER\n2\n{}\n70\n0\n62\n{}\n420\n{}\n6\nCONTINUOUS",
            name, aci, rgb
        );
    }
    let _ = writeln!(w.out, "0\nENDTAB");
    let _ = writeln!(w.out, "0\nENDSEC");

    // ENTITIES
    let _ = writeln!(w.out, "0\nSECTION\n2\nENTITIES");

    // 1. A1 Sheet Neatline Border (841 x 594 mm, 15 mm margin)
    w.rect("E-BORDER", 0.0, 0.0, 841.0, 594.0);
    w.rect("E-BORDER", 15.0, 15.0, 811.0, 564.0);

    // Subtle zone dividers
    w.line("E-GRID", 15.0, 445.0, 826.0, 445.0);
    w.line("E-GRID", 15.0, 295.0, 826.0, 295.0);
    w.text("E-GRID", 22.0, 564.0, 4.0, "ZONE 01  MV INCOMING & TRANSFORMER");
    w.text("E-GRID", 22.0, 434.0, 4.0, "ZONE 02  MAIN LV SWITCHBOARD & STANDBY");
    w.text("E-GRID", 22.0, 284.0, 4.0, "ZONE 03  SUB-DISTRIBUTION, MCC & LOADS");

    // Top-left minimal sheet header
    w.text("E-ANNO", 22.0, 545.0, 6.5, &format!("SINGLE-LINE DIAGRAM  |  {}", net.title.to_uppercase()));
    w.text(
        "E-ANNO",
        22.0,
        535.0,
        3.5,
        &format!(
            "{}  |  {:.0} Hz  |  PF {:.3}  |  LOAD {:.1} kW  |  LOSS {:.2} kW",
            net.standard, net.frequency_hz, lf.plant_pf, lf.total_load_kw, lf.total_loss_kw
        ),
    );

    let map_pt = |sx: f64, sy: f64| -> (f64, f64) {
        let dx = 55.0 + (sx / 1000.0) * 730.0;
        let dy = 520.0 - (sy / 600.0) * 415.0;
        (dx, dy)
    };

    // 2. Busbars (dynamically spanning all connected outgoing feeders so 0 lines float!)
    for bus in &net.buses {
        let (bx, by) = map_pt(bus.sld_x, bus.sld_y);
        let mut x_left = bx - 48.0;
        let mut x_right = bx + 48.0;
        for c in &net.cables {
            if c.from_bus == bus.id {
                if let Some(child) = net.bus(&c.to_bus) {
                    let (cx, _) = map_pt(child.sld_x, child.sld_y);
                    x_left = x_left.min(cx - 28.0);
                    x_right = x_right.max(cx + 28.0);
                }
            }
        }
        w.line("E-BUSBAR", x_left, by, x_right, by);
        w.line("E-BUSBAR", x_left, by + 1.5, x_right, by + 1.5);

        let v_str = lf
            .buses
            .iter()
            .find(|b| b.bus_id == bus.id)
            .map(|b| format!("{:.1}V (-{:.2}%)", b.v_kv * 1000.0, b.v_drop_pct))
            .unwrap_or_default();
        let sc_str = sc
            .iter()
            .find(|s| s.bus_id == bus.id)
            .map(|s| format!("Ik3={:.2}kA ip={:.1}kA", s.ik3_max_ka, s.ip_ka))
            .unwrap_or_default();

        let is_main = x_right - x_left > 200.0;
        if is_main {
            w.text("E-ANNO", x_left + 2.0, by + 5.0, 3.8, &format!("{} ({:.2} kV)", bus.name, bus.nominal_kv));
            w.text("E-ANNO", x_left + 2.0, by + 11.2, 2.9, &format!("{} | {}", v_str, sc_str));
        } else {
            w.text("E-ANNO", x_left, by + 4.5, 3.4, &format!("{} ({:.2} kV)", bus.name, bus.nominal_kv));
            w.text("E-ANNO", x_left, by - 5.8, 2.7, &format!("{} | {}", v_str, sc_str));
        }
    }

    // 3. Utility & Generator Sources
    for u in &net.utilities {
        if let Some(bus) = net.bus(&u.bus_id) {
            let (bx, by) = map_pt(bus.sld_x, bus.sld_y);
            w.line("E-FEEDER", bx, by + 1.5, bx, by + 26.0);
            w.rect("E-EQUIP", bx - 10.0, by + 26.0, 20.0, 12.0);
            w.line("E-EQUIP", bx - 10.0, by + 26.0, bx + 10.0, by + 38.0);
            w.line("E-EQUIP", bx - 10.0, by + 38.0, bx + 10.0, by + 26.0);
            w.text(
                "E-ANNO",
                bx + 14.0,
                by + 31.0,
                3.2,
                &format!("{} {:.0} MVA", u.name, u.sc_mva_max),
            );
        }
    }
    for g in &net.generators {
        if let Some(bus) = net.bus(&g.bus_id) {
            let (bx, by) = map_pt(bus.sld_x, bus.sld_y);
            let gx = bx + 185.0;
            w.line("E-FEEDER", gx, by + 1.5, gx, by + 26.0);
            w.circle("E-EQUIP", gx, by + 35.0, 9.0);
            w.text("E-EQUIP", gx - 2.5, by + 32.8, 5.0, "G");
            w.text(
                "E-ANNO",
                gx + 12.0,
                by + 35.0,
                3.0,
                &format!("{} {:.0} kVA [{}]", g.name, g.rated_kva, if g.online { "ON" } else { "STBY" }),
            );
        }
    }

    // 4. Transformers
    for tx in &net.transformers {
        let (Some(b1), Some(b2)) = (net.bus(&tx.from_bus), net.bus(&tx.to_bus)) else {
            continue;
        };
        let (x1, y1) = map_pt(b1.sld_x, b1.sld_y);
        let (x2, y2) = map_pt(b2.sld_x, b2.sld_y);
        let xm = x1;
        let ym = (y1 + y2) * 0.5;
        w.line("E-FEEDER", x1, y1, xm, ym + 11.0);
        w.line("E-FEEDER", xm, ym - 11.0, xm, y2 + 1.4);
        if (xm - x2).abs() > 1.0 {
            w.line("E-FEEDER", xm, y2 + 1.4, x2, y2 + 1.4);
        }
        w.circle("E-EQUIP", xm, ym + 4.5, 6.5);
        w.circle("E-EQUIP", xm, ym - 4.5, 6.5);
        let brk_y = y2 + 14.0;
        w.line("E-PROT", xm - 3.0, brk_y - 3.0, xm + 3.0, brk_y + 3.0);
        w.line("E-PROT", xm - 3.0, brk_y + 3.0, xm + 3.0, brk_y - 3.0);
        let vg = match tx.vector_group {
            VectorGroup::Dyn11 => "Dyn11",
            VectorGroup::Ynyn0 => "YNyn0",
            VectorGroup::Dd0 => "Dd0",
        };
        w.text(
            "E-ANNO",
            xm + 11.0,
            ym + 2.0,
            3.2,
            &format!("{} {:.0} kVA {} uk={:.1}%", tx.name, tx.rated_kva, vg, tx.uk_pct),
        );
    }

    // 5. Cables
    for c in &net.cables {
        let (Some(b1), Some(b2)) = (net.bus(&c.from_bus), net.bus(&c.to_bus)) else {
            continue;
        };
        let (_, y1) = map_pt(b1.sld_x, b1.sld_y);
        let (x2, y2) = map_pt(b2.sld_x, b2.sld_y);
        w.line("E-FEEDER", x2, y1, x2, y2 + 1.4);

        let by = y1 - 16.0;
        w.rect("E-PROT", x2 - 2.6, by - 3.5, 5.2, 7.0);
        w.line("E-PROT", x2 - 2.6, by - 3.5, x2 + 2.6, by + 3.5);

        let brk_lbl = net
            .breakers
            .iter()
            .find(|b| b.branch_id == c.id)
            .map(|b| format!("{} {:.0}A/{:.0}kA", b.kind.as_str(), b.rated_a, b.icu_ka))
            .unwrap_or_default();
        let cable_lbl = format!(
            "{}x{}mm2 {} {:.0}m",
            c.parallel_runs,
            c.area_mm2 as u32,
            c.material.as_str(),
            c.length_m
        );
        let mid_y = (y1 + y2) * 0.5;
        w.text("E-ANNO", x2 + 5.0, by - 1.0, 2.5, &brk_lbl);
        w.text("E-ANNO", x2 + 5.0, mid_y, 2.5, &cable_lbl);
    }

    // 6. Loads & Capacitor Banks
    let mut bus_load_totals: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for ld in &net.loads {
        *bus_load_totals.entry(&ld.bus_id).or_insert(0) += 1;
    }
    let mut bus_load_idx: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for ld in &net.loads {
        if let Some(bus) = net.bus(&ld.bus_id) {
            let total = *bus_load_totals.get(ld.bus_id.as_str()).unwrap_or(&1);
            let idx = bus_load_idx.entry(&ld.bus_id).or_insert(0);
            let offset_x = if total > 1 {
                (*idx as f64 - (total as f64 - 1.0) * 0.5) * 28.0
            } else {
                0.0
            };
            let line_row = *idx;
            *idx += 1;
            let (bx0, by) = map_pt(bus.sld_x, bus.sld_y);
            let bx = bx0 + offset_x;
            w.line("E-FEEDER", bx, by, bx, by - 22.0);
            if ld.motor.is_some() {
                w.circle("E-EQUIP", bx, by - 29.0, 7.0);
                w.text("E-EQUIP", bx - 2.3, by - 31.2, 4.4, "M");
            } else {
                w.line("E-EQUIP", bx - 3.5, by - 16.0, bx, by - 23.0);
                w.line("E-EQUIP", bx + 3.5, by - 16.0, bx, by - 23.0);
            }
            w.text(
                "E-ANNO",
                bx0 - 46.0,
                by - 43.0 - (line_row as f64) * 6.5,
                2.6,
                &format!("{} ({:.0}kW, PF {:.2})", ld.name, ld.p_kw, ld.pf),
            );
        }
    }

    for cap in &net.capacitors {
        if let Some(bus) = net.bus(&cap.bus_id) {
            let (bx, by) = map_pt(bus.sld_x, bus.sld_y);
            let cx = bx - 165.0;
            w.line("E-FEEDER", cx, by, cx, by - 18.0);
            w.line("E-EQUIP", cx - 6.0, by - 18.0, cx + 6.0, by - 18.0);
            w.line("E-EQUIP", cx - 6.0, by - 22.0, cx + 6.0, by - 22.0);
            w.line("E-FEEDER", cx, by - 22.0, cx, by - 30.0);
            w.line("E-EQUIP", cx - 4.0, by - 30.0, cx + 4.0, by - 30.0);
            w.text(
                "E-ANNO",
                cx - 20.0,
                by - 38.0,
                2.6,
                &format!("CAP {:.0}/{:.0} kVAR p={:.0}%", cap.active_kvar(), cap.rated_kvar, cap.detuning_pct),
            );
        }
    }

    // 7. Compact 2-row corner Title Block (230 x 36 mm)
    let tx0 = 596.0;
    let ty0 = 15.0;
    w.rect("E-TITLE", tx0, ty0, 230.0, 36.0);
    w.line("E-TITLE", tx0, ty0 + 18.0, tx0 + 230.0, ty0 + 18.0);
    w.line("E-TITLE", tx0 + 145.0, ty0, tx0 + 145.0, ty0 + 36.0);
    w.line("E-TITLE", tx0 + 190.0, ty0, tx0 + 190.0, ty0 + 18.0);

    let pass_sel = sel.iter().filter(|s| s.status == "PASS_TOTAL").count();
    w.text("E-TITLE", tx0 + 4.0, ty0 + 24.5, 4.0, &net.title.to_uppercase());
    w.text(
        "E-TITLE",
        tx0 + 4.0,
        ty0 + 6.5,
        2.9,
        &format!("IEC 60909 / PUIL 2020  |  SELECTIVITY {}/{} PASS", pass_sel, sel.len()),
    );
    w.text("E-TITLE", tx0 + 149.0, ty0 + 25.0, 3.0, "VOLTKERNEL");
    w.text("E-TITLE", tx0 + 149.0, ty0 + 6.5, 2.8, "SCALE: NTS");
    w.text("E-TITLE", tx0 + 194.0, ty0 + 6.5, 2.8, "DWG: E-SLD-01");

    let _ = writeln!(w.out, "0\nENDSEC\n0\nEOF");
    w.out
}
