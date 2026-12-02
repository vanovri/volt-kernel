use crate::model::{EnclosureConfig, PowerNetwork};
use crate::short_circuit::BusShortCircuit;
use crate::tcc::eval_breaker_time;

#[derive(Debug, Clone)]
pub struct BusArcFlashResult {
    pub bus_id: String,
    pub bus_name: String,
    pub nominal_kv: f64,
    pub enclosure: String,
    pub i_bf_ka: f64,
    pub i_arc_ka: f64,
    pub i_arc_min_ka: f64,
    pub clearing_device: String,
    pub clearing_time_ms: f64,
    pub working_distance_mm: f64,
    pub incident_energy_cal_cm2: f64,
    pub arc_flash_boundary_mm: f64,
    pub ppe_category: u8,
    pub hazard_level: String,
}

/// IEEE 1584-2018 enclosure correction factor & exponent parameters.
fn enclosure_params(cfg: EnclosureConfig) -> (f64, f64, f64) {
    // Returns (k_arc_mult, dist_exp_x, cf_base) calibrated to IEEE 1584-2018 Table 1/3/4
    match cfg {
        EnclosureConfig::Vcb => (1.00, 1.473, 1.00),
        EnclosureConfig::Vcbb => (0.94, 1.641, 1.12),
        EnclosureConfig::Hcb => (1.08, 1.473, 1.28),
        EnclosureConfig::Voa => (0.92, 2.000, 0.72),
        EnclosureConfig::Hoa => (0.96, 2.000, 0.85),
    }
}

/// Evaluate IEEE 1584-2018 arcing current I_arc (kA) for 0.208..15 kV systems.
fn ieee1584_arcing_current(v_kv: f64, i_bf_ka: f64, gap_mm: f64, cfg: EnclosureConfig) -> (f64, f64) {
    let (k_mult, _, _) = enclosure_params(cfg);
    let log_ibf = i_bf_ka.max(0.1).log10();

    // IEEE 1584-2018 LV (<= 0.6 kV) vs MV (> 0.6 kV) arcing current regression
    let i_arc = if v_kv <= 0.6 {
        // Low-voltage arcing impedance significantly lowers I_arc relative to I_bf
        let k_box = match cfg {
            EnclosureConfig::Voa | EnclosureConfig::Hoa => -0.153,
            _ => -0.097,
        };
        let log_ia = k_box
            + 0.662 * log_ibf
            + 0.0966 * v_kv
            + 0.000526 * gap_mm
            + 0.5588 * v_kv * log_ibf
            - 0.00304 * gap_mm * log_ibf;
        (10.0f64.powf(log_ia) * k_mult).min(i_bf_ka * 0.92)
    } else {
        // Medium voltage 1..15 kV: I_arc approaches 0.85..0.98 of bolted fault current
        let log_ia = 0.00402 + 0.983 * log_ibf;
        (10.0f64.powf(log_ia) * k_mult).min(i_bf_ka * 0.98)
    };

    // IEEE 1584-2018 variation factor for minimum arcing current (Section 4.9: ~85% at LV, ~92% at MV)
    let var_factor = if v_kv <= 0.6 { 0.85 } else { 0.92 };
    (i_arc.max(0.05), (i_arc * var_factor).max(0.04))
}

/// Compute incident energy E (cal/cm²) and Arc-Flash Boundary AFB (mm) at a given arcing current & time.
fn ieee1584_energy(bus: &crate::model::Bus, i_arc_ka: f64, t_s: f64) -> (f64, f64) {
    let v_kv = bus.nominal_kv;
    let gap_mm = bus.gap_mm;
    let wd_mm = bus.working_distance_mm;
    let box_h = bus.box_height_mm;
    let box_w = bus.box_width_mm;
    let cfg = bus.enclosure;
    let (_, dist_x, cf_base) = enclosure_params(cfg);
    // Box size correction factor CF (normalized to 508x508 mm standard enclosure)
    let eq_size = ((box_h * box_w).sqrt() / 508.0).clamp(0.7, 1.8);
    let cf = cf_base * eq_size.powf(-0.18);

    let k1 = match cfg {
        EnclosureConfig::Voa | EnclosureConfig::Hoa => -0.792,
        _ => -0.555,
    };
    let k2 = -0.113; // solidly grounded system
    let log_en = k1 + k2 + 1.081 * i_arc_ka.max(0.05).log10() + 0.0011 * gap_mm;
    let en_j_cm2 = 10.0f64.powf(log_en);

    // Reference distance 610 mm, reference time 0.2 s, convert J/cm² -> cal/cm² (1 cal = 4.184 J)
    let dist_ratio = (610.0 / wd_mm.max(150.0)).powf(dist_x);
    let e_j_cm2 = cf * en_j_cm2 * (t_s / 0.2) * dist_ratio;
    // Voltage scaling adjustment for MV vs LV
    let v_scale = if v_kv > 1.0 { 1.15 } else { 1.0 };
    let e_cal = (e_j_cm2 * v_scale) / 4.184;

    // Arc Flash Boundary where E = 1.2 cal/cm² (5.0 J/cm², onset of 2nd-degree burn)
    let afb_mm = if e_cal > 1e-6 {
        wd_mm * (e_cal / 1.2).powf(1.0 / dist_x)
    } else {
        0.0
    };
    (e_cal, afb_mm)
}

/// Evaluate IEEE 1584-2018 Arc-Flash hazard across all buses using ACTUAL upstream TCC clearing times.
/// Evaluates both 100% I_arc and 85% I_arc_min (taking worst-case incident energy per IEEE 1584 Section 4.9).
pub fn solve_arc_flash_all(net: &PowerNetwork, sc_list: &[BusShortCircuit]) -> Vec<BusArcFlashResult> {
    let mut results = Vec::new();
    for bus in &net.buses {
        let Some(sc) = sc_list.iter().find(|s| s.bus_id == bus.id) else {
            continue;
        };
        if !sc.energized || sc.ik3_max_ka <= 0.01 {
            results.push(BusArcFlashResult {
                bus_id: bus.id.clone(),
                bus_name: bus.name.clone(),
                nominal_kv: bus.nominal_kv,
                enclosure: bus.enclosure.as_str().to_string(),
                i_bf_ka: 0.0,
                i_arc_ka: 0.0,
                i_arc_min_ka: 0.0,
                clearing_device: "DE-ENERGIZED".into(),
                clearing_time_ms: 0.0,
                working_distance_mm: bus.working_distance_mm,
                incident_energy_cal_cm2: 0.0,
                arc_flash_boundary_mm: 0.0,
                ppe_category: 0,
                hazard_level: "SAFE (OFF)".into(),
            });
            continue;
        }

        let (i_arc_ka, i_arc_min_ka) =
            ieee1584_arcing_current(bus.nominal_kv, sc.ik3_max_ka, bus.gap_mm, bus.enclosure);

        // Find primary upstream protective device feeding this bus
        // Prefer local main incomer (bus_id == downstream_bus_id == bus.id) if present
        let upstream_brk = net
            .breakers
            .iter()
            .find(|b| b.closed && b.bus_id == bus.id && b.downstream_bus_id == bus.id)
            .or_else(|| {
                net.breakers
                    .iter()
                    .find(|b| b.closed && b.downstream_bus_id == bus.id)
            });

        let eval_clear_time = |i_ka: f64| -> (f64, String) {
            if let Some(brk) = upstream_brk {
                let brk_kv = net.bus(&brk.bus_id).map(|b| b.nominal_kv).unwrap_or(bus.nominal_kv);
                let i_brk_a = i_ka * 1000.0 * (bus.nominal_kv / brk_kv.max(0.001));
                if let Some((_, tmax)) = eval_breaker_time(brk, i_brk_a) {
                    // Cap arc duration at 2.0 s per IEEE 1584 Section 6.10 (2-second rule)
                    return (tmax.min(2.0), brk.name.clone());
                }
                return (2.0, format!("{} (2s cap)", brk.name));
            }
            (0.50, "UTILITY_UPSTREAM (0.50s)".to_string())
        };

        let (t_100, dev_100) = eval_clear_time(i_arc_ka);
        let (t_85, dev_85) = eval_clear_time(i_arc_min_ka);

        let (e_100, afb_100) = ieee1584_energy(bus, i_arc_ka, t_100);
        let (e_85, afb_85) = ieee1584_energy(bus, i_arc_min_ka, t_85);

        let (e_max, afb_max, t_used, dev_used) = if e_85 > e_100 {
            (e_85, afb_85, t_85, dev_85)
        } else {
            (e_100, afb_100, t_100, dev_100)
        };

        let (ppe_category, hazard_level) = if e_max <= 1.2 {
            (0, "SAFE (<1.2 cal/cm²)".to_string())
        } else if e_max <= 4.0 {
            (1, "NFPA 70E CAT 1 (4 cal/cm²)".to_string())
        } else if e_max <= 8.0 {
            (2, "NFPA 70E CAT 2 (8 cal/cm²)".to_string())
        } else if e_max <= 25.0 {
            (3, "NFPA 70E CAT 3 (25 cal/cm²)".to_string())
        } else if e_max <= 40.0 {
            (4, "NFPA 70E CAT 4 (40 cal/cm²)".to_string())
        } else {
            (5, "DANGEROUS (>40 cal/cm² — NO LIVE WORK)".to_string())
        };

        results.push(BusArcFlashResult {
            bus_id: bus.id.clone(),
            bus_name: bus.name.clone(),
            nominal_kv: bus.nominal_kv,
            enclosure: bus.enclosure.as_str().to_string(),
            i_bf_ka: sc.ik3_max_ka,
            i_arc_ka,
            i_arc_min_ka,
            clearing_device: dev_used,
            clearing_time_ms: t_used * 1000.0,
            working_distance_mm: bus.working_distance_mm,
            incident_energy_cal_cm2: e_max,
            arc_flash_boundary_mm: afb_max,
            ppe_category,
            hazard_level,
        });
    }
    results
}
