use crate::arcflash::BusArcFlashResult;
use crate::dxf_sld::SwitchroomClashCheck;
use crate::loadflow::LoadFlowResult;
use crate::model::{MotorStartMethod, PowerNetwork};
use crate::motor_harmonics::{HarmonicBusResult, MotorStartResult};
use crate::short_circuit::{BusShortCircuit, FaultInjectionResult, FaultType};
use crate::tcc::{
    BreakerAuditResult, CableDamageCurve, FaultTripEvent, SelectivityPairResult, TccDeviceCurve,
};
use crate::StudyReport;
use std::fmt::Write as _;

pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 4);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn fmt_num(v: f64) -> String {
    if v.is_finite() {
        if v == 0.0 {
            "0.0".to_string()
        } else if v.abs() < 1e-4 || v.abs() >= 1e9 {
            format!("{:.8e}", v)
        } else {
            format!("{:.9}", v)
        }
    } else {
        "0.0".to_string()
    }
}

/// Interactive parameter overrides sent from Studio UI or CLI JSON.
#[derive(Debug, Clone, Default)]
pub struct StudyOverrides {
    pub preset_id: Option<String>,
    /// "UTILITY" or "GENSET"
    pub ats_mode: Option<String>,
    pub cap_steps_active: Option<u32>,
    pub cap_detuning_pct: Option<f64>,
    pub load_scale: Option<f64>,
    pub tx_tap_pu: Option<f64>,
    pub motor_load_id: Option<String>,
    pub motor_start_method: Option<MotorStartMethod>,
    /// Optional single breaker live dial override
    pub breaker_id: Option<String>,
    pub ir_mult: Option<f64>,
    pub tr_s: Option<f64>,
    pub isd_mult: Option<f64>,
    pub tsd_s: Option<f64>,
    pub ii_mult: Option<f64>,
    pub tms: Option<f64>,
    pub i2t_on: Option<bool>,
    /// Optional open breaker id list (comma-separated)
    pub open_breakers: Vec<String>,
    /// Optional active fault injection
    pub fault_bus_id: Option<String>,
    pub fault_type: Option<FaultType>,
    pub fault_rf_ohm: Option<f64>,
}

/// Minimal, zero-dependency flat JSON object parser for StudyOverrides.
pub fn parse_overrides_json(src: &str) -> StudyOverrides {
    let mut ov = StudyOverrides::default();
    if let Some(s) = extract_str(src, "preset_id") {
        ov.preset_id = Some(s);
    }
    if let Some(s) = extract_str(src, "ats_mode") {
        ov.ats_mode = Some(s);
    }
    if let Some(n) = extract_num(src, "cap_steps_active") {
        ov.cap_steps_active = Some(n.max(0.0).round() as u32);
    }
    if let Some(n) = extract_num(src, "cap_detuning_pct") {
        ov.cap_detuning_pct = Some(n.clamp(0.0, 14.0));
    }
    if let Some(n) = extract_num(src, "load_scale") {
        ov.load_scale = Some(n.clamp(0.1, 2.0));
    }
    if let Some(n) = extract_num(src, "tx_tap_pu") {
        ov.tx_tap_pu = Some(n.clamp(0.90, 1.10));
    }
    if let Some(s) = extract_str(src, "motor_load_id") {
        ov.motor_load_id = Some(s);
    }
    if let Some(s) = extract_str(src, "motor_start_method") {
        ov.motor_start_method = Some(MotorStartMethod::from_str_loose(&s));
    }
    if let Some(s) = extract_str(src, "breaker_id") {
        ov.breaker_id = Some(s);
    }
    if let Some(n) = extract_num(src, "ir_mult") {
        ov.ir_mult = Some(n.clamp(0.4, 1.0));
    }
    if let Some(n) = extract_num(src, "tr_s") {
        ov.tr_s = Some(n.clamp(0.5, 24.0));
    }
    if let Some(n) = extract_num(src, "isd_mult") {
        ov.isd_mult = Some(n.clamp(1.5, 10.0));
    }
    if let Some(n) = extract_num(src, "tsd_s") {
        ov.tsd_s = Some(n.clamp(0.03, 0.80));
    }
    if let Some(n) = extract_num(src, "ii_mult") {
        ov.ii_mult = Some(n.clamp(0.0, 20.0));
    }
    if let Some(n) = extract_num(src, "tms") {
        ov.tms = Some(n.clamp(0.05, 1.5));
    }
    if let Some(b) = extract_bool(src, "i2t_on") {
        ov.i2t_on = Some(b);
    }
    if let Some(s) = extract_str(src, "open_breakers") {
        ov.open_breakers = s
            .split(',')
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect();
    }
    if let Some(s) = extract_str(src, "fault_bus_id") {
        if !s.is_empty() {
            ov.fault_bus_id = Some(s);
        }
    }
    if let Some(s) = extract_str(src, "fault_type") {
        ov.fault_type = Some(FaultType::from_str_loose(&s));
    }
    if let Some(n) = extract_num(src, "fault_rf_ohm") {
        ov.fault_rf_ohm = Some(n.clamp(0.0, 2.0));
    }
    ov
}

fn find_key_value_slice<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{}\"", key);
    let idx = src.find(&needle)?;
    let rest = &src[idx + needle.len()..];
    let colon = rest.find(':')?;
    Some(rest[colon + 1..].trim_start())
}

fn extract_str(src: &str, key: &str) -> Option<String> {
    let rest = find_key_value_slice(src, key)?;
    if !rest.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut chars = rest[1..].chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(n) = chars.next() {
                out.push(n);
            }
        } else if c == '"' {
            return Some(out);
        } else {
            out.push(c);
        }
    }
    None
}

fn extract_num(src: &str, key: &str) -> Option<f64> {
    let rest = find_key_value_slice(src, key)?;
    let end = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E'))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    rest[..end].parse::<f64>().ok()
}

fn extract_bool(src: &str, key: &str) -> Option<bool> {
    let rest = find_key_value_slice(src, key)?;
    if rest.starts_with("true") {
        Some(true)
    } else if rest.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

pub fn apply_overrides(net: &mut PowerNetwork, ov: &StudyOverrides) {
    if let Some(mode) = &ov.ats_mode {
        let is_gen = mode.eq_ignore_ascii_case("GENSET");
        for u in &mut net.utilities {
            u.online = !is_gen;
        }
        for tx in &mut net.transformers {
            tx.online = !is_gen;
        }
        for g in &mut net.generators {
            g.online = is_gen;
        }
    }
    if let Some(steps) = ov.cap_steps_active {
        if let Some(cap) = net.capacitors.first_mut() {
            cap.steps_active = steps.min(cap.steps_total);
        }
    }
    if let Some(det) = ov.cap_detuning_pct {
        if let Some(cap) = net.capacitors.first_mut() {
            cap.detuning_pct = det;
        }
    }
    if let Some(scale) = ov.load_scale {
        for ld in &mut net.loads {
            ld.p_kw *= scale;
        }
    }
    if let Some(tap) = ov.tx_tap_pu {
        if let Some(tx) = net.transformers.first_mut() {
            tx.tap_pu = tap;
        }
    }
    if let Some(brk_id) = &ov.breaker_id {
        if let Some(brk) = net.breakers.iter_mut().find(|b| &b.id == brk_id) {
            if let Some(v) = ov.ir_mult {
                brk.settings.ir_mult = v;
            }
            if let Some(v) = ov.tr_s {
                brk.settings.tr_s = v;
            }
            if let Some(v) = ov.isd_mult {
                brk.settings.isd_mult = v;
            }
            if let Some(v) = ov.tsd_s {
                brk.settings.tsd_s = v;
            }
            if let Some(v) = ov.ii_mult {
                brk.settings.ii_mult = v;
            }
            if let Some(v) = ov.tms {
                brk.settings.tms = v;
            }
            if let Some(v) = ov.i2t_on {
                brk.settings.i2t_on = v;
            }
        }
    }
    for ob in &ov.open_breakers {
        if let Some(brk) = net.breakers.iter_mut().find(|b| &b.id == ob) {
            brk.closed = false;
        }
    }
}

pub fn serialize_study_report(report: &StudyReport) -> String {
    let mut s = String::with_capacity(48 * 1024);
    s.push('{');
    let _ = write!(
        s,
        "\"kernel_version\":\"{}\",\"preset_id\":\"{}\",\"title\":\"{}\",\"standard\":\"{}\",\"frequency_hz\":{},",
        esc(&report.kernel_version),
        esc(&report.network.id),
        esc(&report.network.title),
        esc(&report.network.standard),
        fmt_num(report.network.frequency_hz)
    );

    // Network geometry & metadata for SLD + 3D Switchroom
    s.push_str("\"network\":{");
    write_network_json(&mut s, &report.network);
    s.push_str("},");

    // Load flow
    s.push_str("\"load_flow\":{");
    write_loadflow_json(&mut s, &report.load_flow);
    s.push_str("},");

    // Short circuit
    s.push_str("\"short_circuit\":[");
    write_sc_json(&mut s, &report.short_circuit);
    s.push_str("],");

    // Selectivity
    s.push_str("\"selectivity\":[");
    write_selectivity_json(&mut s, &report.selectivity);
    s.push_str("],");

    // Breaker audits
    s.push_str("\"breaker_audits\":[");
    write_breaker_audits_json(&mut s, &report.breaker_audits);
    s.push_str("],");

    // TCC curves
    s.push_str("\"tcc_curves\":[");
    write_tcc_curves_json(&mut s, &report.tcc_curves);
    s.push_str("],");

    // Cable damage curves
    s.push_str("\"cable_damage_curves\":[");
    write_cable_damage_json(&mut s, &report.cable_damage_curves);
    s.push_str("],");

    // Arc flash
    s.push_str("\"arc_flash\":[");
    write_arcflash_json(&mut s, &report.arc_flash);
    s.push_str("],");

    // Motor starts
    s.push_str("\"motor_starts\":[");
    write_motor_starts_json(&mut s, &report.motor_starts);
    s.push_str("],");

    // Harmonics
    s.push_str("\"harmonics\":[");
    write_harmonics_json(&mut s, &report.harmonics);
    s.push_str("],");

    // Switchroom checks
    s.push_str("\"switchroom_checks\":[");
    write_switchroom_checks_json(&mut s, &report.switchroom_checks);
    s.push_str("],");

    // Fault simulation (optional)
    if let Some((fi, events)) = &report.active_fault {
        s.push_str("\"active_fault\":{");
        write_fault_sim_json(&mut s, fi, events);
        s.push('}');
    } else {
        s.push_str("\"active_fault\":null");
    }

    s.push('}');
    s
}

fn write_network_json(s: &mut String, net: &PowerNetwork) {
    let _ = write!(
        s,
        "\"id\":\"{}\",\"title\":\"{}\",\"standard\":\"{}\",\"frequency_hz\":{},\"s_base_mva\":{},\"lv_c_max\":{},",
        esc(&net.id),
        esc(&net.title),
        esc(&net.standard),
        fmt_num(net.frequency_hz),
        fmt_num(net.s_base_mva),
        fmt_num(net.lv_c_max)
    );
    let _ = write!(
        s,
        "\"switchroom\":{{\"name\":\"{}\",\"length_mm\":{},\"width_mm\":{},\"height_mm\":{},\"min_aisle_mm\":{},\"min_tray_z_sep_mm\":{},\"control_tray_z_mm\":{}}},",
        esc(&net.switchroom.name),
        fmt_num(net.switchroom.length_mm),
        fmt_num(net.switchroom.width_mm),
        fmt_num(net.switchroom.height_mm),
        fmt_num(net.switchroom.min_aisle_mm),
        fmt_num(net.switchroom.min_tray_z_sep_mm),
        fmt_num(net.switchroom.control_tray_z_mm)
    );
    s.push_str("\"buses\":[");
    for (i, b) in net.buses.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"nominal_kv\":{},\"kind\":\"{}\",\"zone\":\"{}\",\"sld_x\":{},\"sld_y\":{},\"room_x_mm\":{},\"room_y_mm\":{},\"room_z_mm\":{},\"width_mm\":{},\"depth_mm\":{},\"height_mm\":{},\"enclosure\":\"{}\",\"gap_mm\":{},\"working_distance_mm\":{},\"box_height_mm\":{},\"box_width_mm\":{},\"box_depth_mm\":{},\"max_vdrop_pct\":{}}}",
            esc(&b.id), esc(&b.name), fmt_num(b.nominal_kv), b.kind.as_str(), esc(&b.zone),
            fmt_num(b.sld_x), fmt_num(b.sld_y), fmt_num(b.room_x_mm), fmt_num(b.room_y_mm),
            fmt_num(b.room_z_mm), fmt_num(b.width_mm), fmt_num(b.depth_mm), fmt_num(b.height_mm),
            b.enclosure.as_str(), fmt_num(b.gap_mm), fmt_num(b.working_distance_mm),
            fmt_num(b.box_height_mm), fmt_num(b.box_width_mm), fmt_num(b.box_depth_mm),
            fmt_num(b.max_vdrop_pct)
        );
    }
    s.push_str("],\"utilities\":[");
    for (i, u) in net.utilities.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"bus_id\":\"{}\",\"sc_mva_max\":{},\"sc_mva_min\":{},\"xr_ratio\":{},\"x0_x1_ratio\":{},\"r0_x0_ratio\":{},\"voltage_pu\":{},\"online\":{}}}",
            esc(&u.id), esc(&u.name), esc(&u.bus_id), fmt_num(u.sc_mva_max), fmt_num(u.sc_mva_min),
            fmt_num(u.xr_ratio), fmt_num(u.x0_x1_ratio), fmt_num(u.r0_x0_ratio), fmt_num(u.voltage_pu), u.online
        );
    }
    s.push_str("],\"generators\":[");
    for (i, g) in net.generators.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"bus_id\":\"{}\",\"rated_kva\":{},\"rated_kv\":{},\"pf\":{},\"xd_subtransient_pu\":{},\"x2_pu\":{},\"x0_pu\":{},\"ra_pu\":{},\"online\":{}}}",
            esc(&g.id), esc(&g.name), esc(&g.bus_id), fmt_num(g.rated_kva), fmt_num(g.rated_kv),
            fmt_num(g.pf), fmt_num(g.xd_subtransient_pu), fmt_num(g.x2_pu), fmt_num(g.x0_pu),
            fmt_num(g.ra_pu), g.online
        );
    }
    s.push_str("],\"transformers\":[");
    for (i, tx) in net.transformers.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"from_bus\":\"{}\",\"to_bus\":\"{}\",\"rated_kva\":{},\"hv_kv\":{},\"lv_kv\":{},\"uk_pct\":{},\"p_cu_kw\":{},\"vector_group\":\"{}\",\"tap_pu\":{},\"neutral_grounding_ohm\":{},\"online\":{}}}",
            esc(&tx.id), esc(&tx.name), esc(&tx.from_bus), esc(&tx.to_bus),
            fmt_num(tx.rated_kva), fmt_num(tx.hv_kv), fmt_num(tx.lv_kv),
            fmt_num(tx.uk_pct), fmt_num(tx.p_cu_kw), tx.vector_group.as_str(),
            fmt_num(tx.tap_pu), fmt_num(tx.neutral_grounding_ohm), tx.online
        );
    }
    s.push_str("],\"cables\":[");
    for (i, c) in net.cables.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"from_bus\":\"{}\",\"to_bus\":\"{}\",\"material\":\"{}\",\"insulation\":\"{}\",\"method\":\"{}\",\"area_mm2\":{},\"parallel_runs\":{},\"length_m\":{},\"ambient_c\":{},\"grouping_factor\":{},\"soil_factor\":{},\"tray_z_mm\":{},\"is_control_tray\":{},\"online\":{}}}",
            esc(&c.id), esc(&c.name), esc(&c.from_bus), esc(&c.to_bus),
            c.material.as_str(), c.insulation.as_str(), c.method.as_str(),
            fmt_num(c.area_mm2), c.parallel_runs, fmt_num(c.length_m), fmt_num(c.ambient_c),
            fmt_num(c.grouping_factor), fmt_num(c.soil_factor), fmt_num(c.tray_z_mm),
            c.is_control_tray, c.online
        );
    }
    s.push_str("],\"loads\":[");
    for (i, l) in net.loads.iter().enumerate() {
        if i > 0 { s.push(','); }
        let m_method = l.motor.as_ref().map(|m| m.start_method.as_str()).unwrap_or("");
        let m_eff = l.motor.as_ref().map(|m| m.efficiency).unwrap_or(0.94);
        let m_lrc = l.motor.as_ref().map(|m| m.dol_lrc_mult).unwrap_or(6.5);
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"bus_id\":\"{}\",\"kind\":\"{}\",\"p_kw\":{},\"pf\":{},\"demand_factor\":{},\"harmonic_profile\":\"{}\",\"is_motor\":{},\"start_method\":\"{}\",\"efficiency\":{},\"dol_lrc_mult\":{}}}",
            esc(&l.id), esc(&l.name), esc(&l.bus_id), l.kind.as_str(),
            fmt_num(l.p_kw), fmt_num(l.pf), fmt_num(l.demand_factor), l.harmonic_profile.as_str(),
            l.motor.is_some(), m_method, fmt_num(m_eff), fmt_num(m_lrc)
        );
    }
    s.push_str("],\"capacitors\":[");
    for (i, c) in net.capacitors.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"bus_id\":\"{}\",\"rated_kvar\":{},\"steps_total\":{},\"steps_active\":{},\"active_kvar\":{},\"detuning_pct\":{}}}",
            esc(&c.id), esc(&c.name), esc(&c.bus_id), fmt_num(c.rated_kvar),
            c.steps_total, c.steps_active, fmt_num(c.active_kvar()), fmt_num(c.detuning_pct)
        );
    }
    s.push_str("],\"breakers\":[");
    for (i, b) in net.breakers.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"id\":\"{}\",\"name\":\"{}\",\"branch_id\":\"{}\",\"bus_id\":\"{}\",\"downstream_bus_id\":\"{}\",\"kind\":\"{}\",\"rated_a\":{},\"icu_ka\":{},\"closed\":{},\"settings\":{{\"ir_mult\":{},\"tr_s\":{},\"isd_mult\":{},\"tsd_s\":{},\"i2t_on\":{},\"ii_mult\":{},\"tms\":{}}}}}",
            esc(&b.id), esc(&b.name), esc(&b.branch_id), esc(&b.bus_id), esc(&b.downstream_bus_id),
            b.kind.as_str(), fmt_num(b.rated_a), fmt_num(b.icu_ka), b.closed,
            fmt_num(b.settings.ir_mult), fmt_num(b.settings.tr_s), fmt_num(b.settings.isd_mult),
            fmt_num(b.settings.tsd_s), b.settings.i2t_on, fmt_num(b.settings.ii_mult), fmt_num(b.settings.tms)
        );
    }
    s.push(']');
}

fn write_loadflow_json(s: &mut String, lf: &LoadFlowResult) {
    let _ = write!(
        s,
        "\"converged\":{},\"iterations\":{},\"max_mismatch_pu\":{},\"active_slack_bus\":\"{}\",\"total_gen_kw\":{},\"total_gen_kvar\":{},\"total_load_kw\":{},\"total_load_kvar\":{},\"total_cap_kvar\":{},\"total_loss_kw\":{},\"total_loss_kvar\":{},\"plant_pf\":{},\"kvar_needed_for_pf95\":{},\"mismatch_history\":[",
        lf.converged, lf.iterations, fmt_num(lf.max_mismatch_pu), esc(&lf.active_slack_bus),
        fmt_num(lf.total_gen_kw), fmt_num(lf.total_gen_kvar), fmt_num(lf.total_load_kw),
        fmt_num(lf.total_load_kvar), fmt_num(lf.total_cap_kvar), fmt_num(lf.total_loss_kw),
        fmt_num(lf.total_loss_kvar), fmt_num(lf.plant_pf), fmt_num(lf.kvar_needed_for_pf95)
    );
    for (i, &m) in lf.mismatch_history.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&fmt_num(m));
    }
    s.push_str("],\"buses\":[");
    for (i, b) in lf.buses.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"bus_id\":\"{}\",\"bus_name\":\"{}\",\"nominal_kv\":{},\"v_pu\":{},\"v_kv\":{},\"angle_deg\":{},\"v_drop_pct\":{},\"p_load_kw\":{},\"q_load_kvar\":{},\"q_cap_kvar\":{},\"energized\":{},\"v_drop_compliant\":{}}}",
            esc(&b.bus_id), esc(&b.bus_name), fmt_num(b.nominal_kv), fmt_num(b.v_pu), fmt_num(b.v_kv),
            fmt_num(b.angle_deg), fmt_num(b.v_drop_pct), fmt_num(b.p_load_kw), fmt_num(b.q_load_kvar),
            fmt_num(b.q_cap_kvar), b.energized, b.v_drop_compliant
        );
    }
    s.push_str("],\"branches\":[");
    for (i, br) in lf.branches.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"branch_id\":\"{}\",\"name\":\"{}\",\"kind\":\"{}\",\"from_bus\":\"{}\",\"to_bus\":\"{}\",\"p_from_kw\":{},\"q_from_kvar\":{},\"s_kva\":{},\"current_a\":{},\"rated_a\":{},\"loading_pct\":{},\"p_loss_kw\":{},\"q_loss_kvar\":{},\"v_drop_branch_pct\":{},\"cable_compliant\":{},\"min_pe_mm2\":{}}}",
            esc(&br.branch_id), esc(&br.name), esc(&br.kind), esc(&br.from_bus), esc(&br.to_bus),
            fmt_num(br.p_from_kw), fmt_num(br.q_from_kvar), fmt_num(br.s_kva), fmt_num(br.current_a),
            fmt_num(br.rated_a), fmt_num(br.loading_pct), fmt_num(br.p_loss_kw), fmt_num(br.q_loss_kvar),
            fmt_num(br.v_drop_branch_pct), br.cable_compliant, fmt_num(br.min_pe_mm2)
        );
    }
    s.push(']');
}

fn write_sc_json(s: &mut String, list: &[BusShortCircuit]) {
    for (i, sc) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"bus_id\":\"{}\",\"bus_name\":\"{}\",\"nominal_kv\":{},\"c_max\":{},\"z1_r_ohm\":{},\"z1_x_ohm\":{},\"z0_r_ohm\":{},\"z0_x_ohm\":{},\"ik3_max_ka\":{},\"ik3_min_ka\":{},\"ik2_ka\":{},\"ik1_ka\":{},\"sk3_mva\":{},\"r_over_x\":{},\"kappa\":{},\"ip_ka\":{},\"dc_tau_ms\":{},\"ith_1s_ka\":{},\"energized\":{}}}",
            esc(&sc.bus_id), esc(&sc.bus_name), fmt_num(sc.nominal_kv), fmt_num(sc.c_max),
            fmt_num(sc.z1_ohm.re), fmt_num(sc.z1_ohm.im), fmt_num(sc.z0_ohm.re), fmt_num(sc.z0_ohm.im),
            fmt_num(sc.ik3_max_ka), fmt_num(sc.ik3_min_ka), fmt_num(sc.ik2_ka), fmt_num(sc.ik1_ka),
            fmt_num(sc.sk3_mva), fmt_num(sc.r_over_x), fmt_num(sc.kappa), fmt_num(sc.ip_ka),
            fmt_num(sc.dc_tau_ms), fmt_num(sc.ith_1s_ka), sc.energized
        );
    }
}

fn write_selectivity_json(s: &mut String, list: &[SelectivityPairResult]) {
    for (i, p) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"downstream_breaker_id\":\"{}\",\"downstream_name\":\"{}\",\"upstream_breaker_id\":\"{}\",\"upstream_name\":\"{}\",\"fault_bus_id\":\"{}\",\"ik3_max_ka\":{},\"downstream_clear_ms\":{},\"upstream_pickup_ms\":{},\"grading_margin_ms\":{},\"selectivity_limit_ka\":{},\"status\":\"{}\",\"note\":\"{}\"}}",
            esc(&p.downstream_breaker_id), esc(&p.downstream_name), esc(&p.upstream_breaker_id),
            esc(&p.upstream_name), esc(&p.fault_bus_id), fmt_num(p.ik3_max_ka),
            fmt_num(p.downstream_clear_ms), fmt_num(p.upstream_pickup_ms), fmt_num(p.grading_margin_ms),
            fmt_num(p.selectivity_limit_ka), esc(&p.status), esc(&p.note)
        );
    }
}

fn write_breaker_audits_json(s: &mut String, list: &[BreakerAuditResult]) {
    for (i, a) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let cid = a.cable_id.as_deref().unwrap_or("");
        let _ = write!(
            s,
            "{{\"breaker_id\":\"{}\",\"name\":\"{}\",\"bus_id\":\"{}\",\"ik3_max_ka\":{},\"icu_ka\":{},\"icu_pass\":{},\"cable_id\":\"{}\",\"breaker_i2t_a2s\":{},\"cable_i2t_a2s\":{},\"thermal_pass\":{}}}",
            esc(&a.breaker_id), esc(&a.name), esc(&a.bus_id), fmt_num(a.ik3_max_ka),
            fmt_num(a.icu_ka), a.icu_pass, esc(cid), fmt_num(a.breaker_i2t_a2s),
            fmt_num(a.cable_i2t_a2s), a.thermal_pass
        );
    }
}

fn write_tcc_curves_json(s: &mut String, list: &[TccDeviceCurve]) {
    for (i, c) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"breaker_id\":\"{}\",\"name\":\"{}\",\"bus_id\":\"{}\",\"downstream_bus_id\":\"{}\",\"kind\":\"{}\",\"rated_a\":{},\"icu_ka\":{},\"points\":[",
            esc(&c.breaker_id), esc(&c.name), esc(&c.bus_id), esc(&c.downstream_bus_id),
            esc(&c.kind), fmt_num(c.rated_a), fmt_num(c.icu_ka)
        );
        for (j, pt) in c.points.iter().enumerate() {
            if j > 0 { s.push(','); }
            let _ = write!(
                s,
                "[{:.2},{:.4},{:.4}]",
                pt.current_a, pt.t_min_s, pt.t_max_s
            );
        }
        s.push_str("]}");
    }
}

fn write_cable_damage_json(s: &mut String, list: &[CableDamageCurve]) {
    for (i, c) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"cable_id\":\"{}\",\"name\":\"{}\",\"i2t_a2s\":{},\"points\":[",
            esc(&c.cable_id), esc(&c.name), fmt_num(c.i2t_a2s)
        );
        for (j, &(ia, ts)) in c.points.iter().enumerate() {
            if j > 0 { s.push(','); }
            let _ = write!(s, "[{:.2},{:.4}]", ia, ts);
        }
        s.push_str("]}");
    }
}

fn write_arcflash_json(s: &mut String, list: &[BusArcFlashResult]) {
    for (i, a) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"bus_id\":\"{}\",\"bus_name\":\"{}\",\"nominal_kv\":{},\"enclosure\":\"{}\",\"i_bf_ka\":{},\"i_arc_ka\":{},\"i_arc_min_ka\":{},\"clearing_device\":\"{}\",\"clearing_time_ms\":{},\"working_distance_mm\":{},\"incident_energy_cal_cm2\":{},\"arc_flash_boundary_mm\":{},\"ppe_category\":{},\"hazard_level\":\"{}\"}}",
            esc(&a.bus_id), esc(&a.bus_name), fmt_num(a.nominal_kv), esc(&a.enclosure),
            fmt_num(a.i_bf_ka), fmt_num(a.i_arc_ka), fmt_num(a.i_arc_min_ka),
            esc(&a.clearing_device), fmt_num(a.clearing_time_ms), fmt_num(a.working_distance_mm),
            fmt_num(a.incident_energy_cal_cm2), fmt_num(a.arc_flash_boundary_mm),
            a.ppe_category, esc(&a.hazard_level)
        );
    }
}

fn write_motor_starts_json(s: &mut String, list: &[MotorStartResult]) {
    for (i, m) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"load_id\":\"{}\",\"motor_name\":\"{}\",\"bus_id\":\"{}\",\"bus_name\":\"{}\",\"rated_kw\":{},\"start_method\":\"{}\",\"rated_current_a\":{},\"locked_rotor_current_a\":{},\"v_pre_pu\":{},\"v_start_terminal_pu\":{},\"v_dip_terminal_pct\":{},\"v_dip_main_bus_pct\":{},\"torque_ratio_pct\":{},\"compliant\":{},\"recommendation\":\"{}\"}}",
            esc(&m.load_id), esc(&m.motor_name), esc(&m.bus_id), esc(&m.bus_name),
            fmt_num(m.rated_kw), esc(&m.start_method), fmt_num(m.rated_current_a),
            fmt_num(m.locked_rotor_current_a), fmt_num(m.v_pre_pu), fmt_num(m.v_start_terminal_pu),
            fmt_num(m.v_dip_terminal_pct), fmt_num(m.v_dip_main_bus_pct),
            fmt_num(m.torque_ratio_pct), m.compliant, esc(&m.recommendation)
        );
    }
}

fn write_harmonics_json(s: &mut String, list: &[HarmonicBusResult]) {
    for (i, h) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"bus_id\":\"{}\",\"bus_name\":\"{}\",\"sk3_mva\":{},\"active_cap_kvar\":{},\"detuning_pct\":{},\"parallel_resonance_order\":{},\"parallel_resonance_hz\":{},\"resonance_danger\":{},\"thd_v_pct\":{},\"tdd_i_pct\":{},\"ieee519_limit_thdv_pct\":{},\"compliant\":{},\"note\":\"{}\",\"spectrum\":[",
            esc(&h.bus_id), esc(&h.bus_name), fmt_num(h.sk3_mva), fmt_num(h.active_cap_kvar),
            fmt_num(h.detuning_pct), fmt_num(h.parallel_resonance_order), fmt_num(h.parallel_resonance_hz),
            h.resonance_danger, fmt_num(h.thd_v_pct), fmt_num(h.tdd_i_pct),
            fmt_num(h.ieee519_limit_thdv_pct), h.compliant, esc(&h.note)
        );
        for (j, sp) in h.spectrum.iter().enumerate() {
            if j > 0 { s.push(','); }
            let _ = write!(
                s,
                "{{\"order\":{},\"freq_hz\":{},\"i_h_a\":{},\"z_h_ohm\":{},\"v_h_pct\":{}}}",
                sp.order, fmt_num(sp.freq_hz), fmt_num(sp.i_h_a), fmt_num(sp.z_h_ohm), fmt_num(sp.v_h_pct)
            );
        }
        s.push_str("]}");
    }
}

fn write_switchroom_checks_json(s: &mut String, list: &[SwitchroomClashCheck]) {
    for (i, c) in list.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"code\":\"{}\",\"severity\":\"{}\",\"passed\":{},\"detail\":\"{}\"}}",
            esc(&c.code), esc(&c.severity), c.passed, esc(&c.detail)
        );
    }
}

fn write_fault_sim_json(s: &mut String, fi: &FaultInjectionResult, events: &[FaultTripEvent]) {
    let _ = write!(
        s,
        "\"fault_bus_id\":\"{}\",\"fault_type\":\"{}\",\"fault_impedance_ohm\":{},\"i_fault_ka\":{},\"i_peak_ka\":{},\"r_over_x\":{},\"bus_voltages\":[",
        esc(&fi.fault_bus_id), fi.fault_type.as_str(), fmt_num(fi.fault_impedance_ohm),
        fmt_num(fi.i_fault_ka), fmt_num(fi.i_peak_ka), fmt_num(fi.r_over_x)
    );
    for (i, bv) in fi.bus_voltages.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"bus_id\":\"{}\",\"v_pre_pu\":{},\"v_fault_pu\":{},\"v_sag_pct\":{}}}",
            esc(&bv.bus_id), fmt_num(bv.v_pre_pu), fmt_num(bv.v_fault_pu), fmt_num(bv.v_sag_pct)
        );
    }
    s.push_str("],\"branch_currents\":[");
    for (i, bc) in fi.branch_currents.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"branch_id\":\"{}\",\"from_bus\":\"{}\",\"to_bus\":\"{}\",\"i_fault_ka\":{},\"direction_from_to\":{}}}",
            esc(&bc.branch_id), esc(&bc.from_bus), esc(&bc.to_bus), fmt_num(bc.i_fault_ka), bc.direction_from_to
        );
    }
    s.push_str("],\"trip_sequence\":[");
    for (i, ev) in events.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(
            s,
            "{{\"step_order\":{},\"breaker_id\":\"{}\",\"breaker_name\":\"{}\",\"bus_id\":\"{}\",\"current_ka\":{},\"trip_time_ms\":{},\"role\":\"{}\"}}",
            ev.step_order, esc(&ev.breaker_id), esc(&ev.breaker_name), esc(&ev.bus_id),
            fmt_num(ev.current_ka), fmt_num(ev.trip_time_ms), esc(&ev.role)
        );
    }
    s.push(']');
}
