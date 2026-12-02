use crate::model::{Breaker, DeviceKind, PowerNetwork};
use crate::puil::compute_cable_params;
use crate::short_circuit::{BusShortCircuit, FaultInjectionResult};

#[derive(Debug, Clone)]
pub struct TccPoint {
    pub current_a: f64,
    pub t_min_s: f64,
    pub t_max_s: f64,
}

#[derive(Debug, Clone)]
pub struct TccDeviceCurve {
    pub breaker_id: String,
    pub name: String,
    pub bus_id: String,
    pub downstream_bus_id: String,
    pub kind: String,
    pub rated_a: f64,
    pub icu_ka: f64,
    pub points: Vec<TccPoint>,
}

#[derive(Debug, Clone)]
pub struct CableDamageCurve {
    pub cable_id: String,
    pub name: String,
    pub i2t_a2s: f64,
    pub points: Vec<(f64, f64)>,
}

#[derive(Debug, Clone)]
pub struct SelectivityPairResult {
    pub downstream_breaker_id: String,
    pub downstream_name: String,
    pub upstream_breaker_id: String,
    pub upstream_name: String,
    pub fault_bus_id: String,
    pub ik3_max_ka: f64,
    pub downstream_clear_ms: f64,
    pub upstream_pickup_ms: f64,
    pub grading_margin_ms: f64,
    pub selectivity_limit_ka: f64,
    /// PASS_TOTAL | WARN_PARTIAL | FAIL_MISCOORDINATED | FAIL_ICU_EXCEEDED
    pub status: String,
    pub note: String,
}

#[derive(Debug, Clone)]
pub struct BreakerAuditResult {
    pub breaker_id: String,
    pub name: String,
    pub bus_id: String,
    pub ik3_max_ka: f64,
    pub icu_ka: f64,
    pub icu_pass: bool,
    pub cable_id: Option<String>,
    pub breaker_i2t_a2s: f64,
    pub cable_i2t_a2s: f64,
    pub thermal_pass: bool,
}

#[derive(Debug, Clone)]
pub struct FaultTripEvent {
    pub step_order: usize,
    pub breaker_id: String,
    pub breaker_name: String,
    pub bus_id: String,
    pub current_ka: f64,
    pub trip_time_ms: f64,
    pub role: String,
}

/// Evaluate protective device operating band (t_min_s, t_max_s) in seconds at a given current (A).
/// Returns None if current is below pickup (will not trip).
pub fn eval_breaker_time(brk: &Breaker, current_a: f64) -> Option<(f64, f64)> {
    if current_a <= 0.0 || !brk.closed {
        return None;
    }
    let s = &brk.settings;
    let ir = brk.rated_a * s.ir_mult.clamp(0.4, 1.0);

    match brk.kind {
        DeviceKind::McbB | DeviceKind::McbC | DeviceKind::McbD => {
            let (mag_lo, mag_hi) = match brk.kind {
                DeviceKind::McbB => (3.0, 5.0),
                DeviceKind::McbC => (5.0, 10.0),
                DeviceKind::McbD => (10.0, 20.0),
                _ => (5.0, 10.0),
            };
            let m = current_a / brk.rated_a;
            if m <= 1.13 {
                return None;
            }
            // Thermal inverse curve per IEC 60898-1 (1.13 In > 1h, 1.45 In < 1h)
            let denom = (m * m - 1.13 * 1.13).max(0.02);
            let t_th_max = (45.0 / denom).clamp(0.02, 3600.0);
            let t_th_min = (18.0 / denom).clamp(0.01, 2000.0);

            if m >= mag_hi {
                // Guaranteed magnetic instantaneous trip (5 ms .. 15 ms)
                Some((0.005, 0.015))
            } else if m >= mag_lo {
                // Inside magnetic tolerance band: could trip magnetically (5 ms) or thermally
                Some((0.005, t_th_max))
            } else {
                Some((t_th_min, t_th_max))
            }
        }
        DeviceKind::MccbLsig | DeviceKind::AcbLsig => {
            let is_acb = brk.kind == DeviceKind::AcbLsig;
            let t_inst_min = if is_acb { 0.025 } else { 0.012 };
            let t_inst_max = if is_acb { 0.045 } else { 0.025 };

            // 1. Instantaneous zone (if ii_mult > 0)
            let ii_a = if s.ii_mult > 0.0 {
                brk.rated_a * s.ii_mult
            } else {
                f64::INFINITY
            };
            if current_a >= ii_a * 1.1 {
                return Some((t_inst_min, t_inst_max));
            }

            // 2. Short-Time zone (Isd, tsd)
            let isd_a = ir * s.isd_mult.max(1.5);
            let mut t_min = f64::INFINITY;
            let mut t_max = f64::INFINITY;

            if current_a >= ii_a * 0.9 {
                t_min = t_min.min(t_inst_min);
            }

            if current_a >= isd_a * 0.92 {
                let tsd = s.tsd_s.max(0.03);
                let (st_min, st_max) = if s.i2t_on {
                    // I²t ramp anchored at 8 * Ir
                    let ref_i = 8.0 * ir;
                    let ramp_t = if current_a < ref_i {
                        tsd * (ref_i / current_a).powi(2)
                    } else {
                        tsd
                    };
                    ((ramp_t * 0.85).max(t_inst_min), (ramp_t * 1.18 + 0.02))
                } else {
                    ((tsd * 0.85).max(t_inst_min), (tsd * 1.15 + 0.025))
                };
                if current_a >= isd_a * 1.08 {
                    t_min = t_min.min(st_min);
                    t_max = t_max.min(st_max);
                } else {
                    t_min = t_min.min(st_min);
                }
            }

            // 3. Long-Time thermal memory zone: t = tr * (6 / (I/Ir))^2 per IEC 60947-2
            if current_a > ir * 1.05 {
                let ratio = current_a / ir;
                let t_lt_nom = s.tr_s.max(0.5) * (36.0 / (ratio * ratio - 1.0).max(0.05));
                let lt_min = (t_lt_nom * 0.80).clamp(0.05, 3600.0);
                let lt_max = (t_lt_nom * 1.20).clamp(0.08, 3600.0);
                t_min = t_min.min(lt_min);
                t_max = t_max.min(lt_max);
            }

            if t_max.is_finite() {
                Some((t_min.min(t_max), t_max))
            } else {
                None
            }
        }
        DeviceKind::IdmtSi | DeviceKind::IdmtVi | DeviceKind::IdmtEi => {
            // IEC 60255-151: t = TMS * k / ((I/Is)^alpha - 1)
            let is_a = ir;
            let m = current_a / is_a;
            if m <= 1.05 {
                return None;
            }
            if s.ii_mult > 0.0 && current_a >= brk.rated_a * s.ii_mult {
                return Some((0.035, 0.065)); // Relay + MV VCB total clearing time 35..65ms
            }
            let (k, alpha) = match brk.kind {
                DeviceKind::IdmtSi => (0.14, 0.02),
                DeviceKind::IdmtVi => (13.5, 1.0),
                DeviceKind::IdmtEi => (80.0, 2.0),
                _ => (0.14, 0.02),
            };
            let t_relay = s.tms.max(0.05) * k / (m.powf(alpha) - 1.0).max(1e-4);
            let t_cb_open = 0.045; // 45 ms VCB mechanical clearing time
            let t_nom = (t_relay + t_cb_open).clamp(0.045, 3600.0);
            Some((t_nom * 0.95, t_nom * 1.05))
        }
    }
}

/// Generate log-spaced TCC curve points for plotting across 10 A .. 100 kA.
pub fn sample_tcc_curve(brk: &Breaker, ref_kv: f64, target_kv: f64) -> TccDeviceCurve {
    // Refer current to target voltage level (e.g. 400V LV side for MV relay comparison)
    let ratio = ref_kv / target_kv.max(0.001);
    let mut points = Vec::with_capacity(96);
    let log_min = 1.0f64; // 10 A
    let log_max = 5.0f64; // 100,000 A
    let steps = 96;
    for k in 0..=steps {
        let log_i = log_min + (log_max - log_min) * (k as f64 / steps as f64);
        let i_target_a = 10.0f64.powf(log_i);
        let i_local_a = i_target_a / ratio;
        if let Some((tmin, tmax)) = eval_breaker_time(brk, i_local_a) {
            if tmin <= 1000.0 {
                points.push(TccPoint {
                    current_a: i_target_a,
                    t_min_s: tmin.clamp(0.004, 1000.0),
                    t_max_s: tmax.clamp(0.005, 1000.0),
                });
            }
        }
    }
    TccDeviceCurve {
        breaker_id: brk.id.clone(),
        name: brk.name.clone(),
        bus_id: brk.bus_id.clone(),
        downstream_bus_id: brk.downstream_bus_id.clone(),
        kind: brk.kind.as_str().to_string(),
        rated_a: brk.rated_a * ratio,
        icu_ka: brk.icu_ka * ratio,
        points,
    }
}

/// Generate cable adiabatic thermal withstand curves t(I) = (n * k * S / I)².
pub fn sample_cable_damage_curves(net: &PowerNetwork) -> Vec<CableDamageCurve> {
    let mut out = Vec::new();
    for c in &net.cables {
        let p = compute_cable_params(c, net.frequency_hz);
        let mut pts = Vec::new();
        for k in 0..=40 {
            let log_i = 2.0 + 3.0 * (k as f64 / 40.0); // 100 A .. 100 kA
            let i_a = 10.0f64.powf(log_i);
            let t_s = p.i2t_withstand_a2s / (i_a * i_a);
            if (0.005..=1000.0).contains(&t_s) {
                pts.push((i_a, t_s));
            }
        }
        out.push(CableDamageCurve {
            cable_id: c.id.clone(),
            name: c.name.clone(),
            i2t_a2s: p.i2t_withstand_a2s,
            points: pts,
        });
    }
    out
}

/// Audit every breaker's Icu breaking capacity and protected cable I²t thermal withstand.
pub fn audit_breakers(net: &PowerNetwork, sc_list: &[BusShortCircuit]) -> Vec<BreakerAuditResult> {
    let mut out = Vec::new();
    for brk in &net.breakers {
        let ik3 = sc_list
            .iter()
            .find(|s| s.bus_id == brk.bus_id)
            .map(|s| s.ik3_max_ka)
            .unwrap_or(0.0);
        let icu_pass = ik3 <= brk.icu_ka + 1e-6;

        let cable_opt = net.cables.iter().find(|c| c.id == brk.branch_id);
        let (cable_id, cable_i2t, brk_i2t, thermal_pass) = if let Some(cable) = cable_opt {
            let cp = compute_cable_params(cable, net.frequency_hz);
            let i_fault_a = ik3 * 1000.0;
            let t_clear = eval_breaker_time(brk, i_fault_a)
                .map(|(_, tmax)| tmax)
                .unwrap_or(1.0);
            // Current-limiting factor for MCB/MCCB under high fault current (~0.45 energy reduction)
            let limit_factor = match brk.kind {
                DeviceKind::McbB | DeviceKind::McbC | DeviceKind::McbD => 0.35,
                DeviceKind::MccbLsig => 0.55,
                _ => 1.0,
            };
            let let_through = i_fault_a * i_fault_a * t_clear * limit_factor;
            (
                Some(cable.id.clone()),
                cp.i2t_withstand_a2s,
                let_through,
                let_through <= cp.i2t_withstand_a2s,
            )
        } else {
            (None, 0.0, 0.0, true)
        };

        out.push(BreakerAuditResult {
            breaker_id: brk.id.clone(),
            name: brk.name.clone(),
            bus_id: brk.bus_id.clone(),
            ik3_max_ka: ik3,
            icu_ka: brk.icu_ka,
            icu_pass,
            cable_id,
            breaker_i2t_a2s: brk_i2t,
            cable_i2t_a2s: cable_i2t,
            thermal_pass,
        });
    }
    out
}

/// Evaluate upstream/downstream protection selectivity across all series-connected breaker pairs.
pub fn evaluate_selectivity_matrix(
    net: &PowerNetwork,
    sc_list: &[BusShortCircuit],
) -> Vec<SelectivityPairResult> {
    let mut results = Vec::new();
    for ds in &net.breakers {
        if !ds.closed {
            continue;
        }
        // Find immediate upstream breaker(s) feeding ds.bus_id
        let has_local_incomer = net.breakers.iter().any(|u| {
            u.closed && u.id != ds.id && u.bus_id == ds.bus_id && u.downstream_bus_id == ds.bus_id
        });
        for us in &net.breakers {
            if !us.closed || us.id == ds.id {
                continue;
            }
            if us.downstream_bus_id != ds.bus_id {
                continue;
            }
            let ds_is_incomer = ds.bus_id == ds.downstream_bus_id;
            let us_is_incomer = us.bus_id == us.downstream_bus_id;
            // If ds is an outgoing feeder and a local main incomer exists on ds.bus_id,
            // pair ds with the local main incomer (not skipping directly to MV relay).
            if !ds_is_incomer && has_local_incomer && !us_is_incomer {
                continue;
            }
            // If ds is the local main incomer, pair only with true upstream (not itself)
            if ds_is_incomer && us_is_incomer {
                continue;
            }
            let ds_kv = net.bus(&ds.bus_id).map(|b| b.nominal_kv).unwrap_or(0.4);
            let us_kv = net.bus(&us.bus_id).map(|b| b.nominal_kv).unwrap_or(0.4);
            let kv_ratio = ds_kv / us_kv.max(0.001);

            let ik3_ka = sc_list
                .iter()
                .find(|s| s.bus_id == ds.downstream_bus_id)
                .map(|s| s.ik3_max_ka)
                .unwrap_or(0.0);
            let ik3_bus_ka = sc_list
                .iter()
                .find(|s| s.bus_id == ds.bus_id)
                .map(|s| s.ik3_max_ka)
                .unwrap_or(ik3_ka);

            if ik3_ka <= 1e-6 {
                continue;
            }

            // Sweep 40 currents from 2 * ds.rated_a up to ik3_ka * 1000 A to find min grading margin & selectivity limit
            let i_start = (ds.rated_a * 2.0).max(50.0);
            let i_end = (ik3_ka * 1000.0).max(i_start * 1.1);
            let mut min_margin_s = f64::INFINITY;
            let mut selectivity_limit_a = i_end;
            let mut worst_ds_max = 0.0f64;
            let mut worst_us_min = f64::INFINITY;

            for step in 0..=40 {
                let frac = step as f64 / 40.0;
                let i_ds = i_start * (i_end / i_start).powf(frac);
                let i_us = i_ds * kv_ratio;
                let ds_t = eval_breaker_time(ds, i_ds);
                let us_t = eval_breaker_time(us, i_us);

                if let (Some((_, ds_max)), Some((us_min, _))) = (ds_t, us_t) {
                    let margin = us_min - ds_max;
                    if margin < min_margin_s {
                        min_margin_s = margin;
                        worst_ds_max = ds_max;
                        worst_us_min = us_min;
                    }
                    if margin < 0.05 && selectivity_limit_a == i_end {
                        selectivity_limit_a = i_ds;
                    }
                }
            }

            // At max downstream fault current
            let ds_at_max = eval_breaker_time(ds, i_end).map(|(_, tmax)| tmax).unwrap_or(999.0);
            let us_at_max = eval_breaker_time(us, i_end * kv_ratio)
                .map(|(tmin, _)| tmin)
                .unwrap_or(999.0);

            if !min_margin_s.is_finite() {
                min_margin_s = (us_at_max - ds_at_max).min(10.0);
                worst_ds_max = ds_at_max;
                worst_us_min = us_at_max;
            }

            let margin_ms = min_margin_s * 1000.0;
            let (status, note) = if ik3_bus_ka > ds.icu_ka + 1e-6 {
                (
                    "FAIL_ICU_EXCEEDED".to_string(),
                    format!("Bus Ik3 {:.2} kA exceeds {} Icu {:.1} kA", ik3_bus_ka, ds.name, ds.icu_ka),
                )
            } else if margin_ms < 0.0 {
                (
                    "FAIL_MISCOORDINATED".to_string(),
                    format!("Curve overlap: {} trips before {} (margin {:.0} ms)", us.name, ds.name, margin_ms),
                )
            } else if margin_ms < 120.0 {
                (
                    "WARN_PARTIAL".to_string(),
                    format!("Tight grading margin {:.0} ms (recommend >= 150 ms; selective to {:.2} kA)", margin_ms, selectivity_limit_a / 1000.0),
                )
            } else {
                (
                    "PASS_TOTAL".to_string(),
                    format!("Full selectivity up to {:.2} kA (min margin +{:.0} ms)", ik3_ka, margin_ms),
                )
            };

            results.push(SelectivityPairResult {
                downstream_breaker_id: ds.id.clone(),
                downstream_name: ds.name.clone(),
                upstream_breaker_id: us.id.clone(),
                upstream_name: us.name.clone(),
                fault_bus_id: ds.downstream_bus_id.clone(),
                ik3_max_ka: ik3_ka,
                downstream_clear_ms: worst_ds_max * 1000.0,
                upstream_pickup_ms: worst_us_min.min(99.9) * 1000.0,
                grading_margin_ms: margin_ms,
                selectivity_limit_ka: selectivity_limit_a / 1000.0,
                status,
                note,
            });
        }
    }
    results
}

/// Event-driven fault-clearing sequencer: ranks every closed breaker seeing fault current by trip time.
pub fn simulate_fault_clearing(
    net: &PowerNetwork,
    fault: &FaultInjectionResult,
) -> Vec<FaultTripEvent> {
    let mut events = Vec::new();
    for brk in &net.breakers {
        if !brk.closed {
            continue;
        }
        let br_curr_ka = fault
            .branch_currents
            .iter()
            .find(|b| b.branch_id == brk.branch_id)
            .map(|b| b.i_fault_ka)
            .unwrap_or(0.0);

        if br_curr_ka <= 0.01 {
            continue;
        }

        // Convert branch LV current to breaker bus voltage level if transformer MV breaker
        let brk_kv = net.bus(&brk.bus_id).map(|b| b.nominal_kv).unwrap_or(0.4);
        let ds_kv = net
            .bus(&brk.downstream_bus_id)
            .map(|b| b.nominal_kv)
            .unwrap_or(brk_kv);
        let current_at_brk_a = br_curr_ka * 1000.0 * (ds_kv / brk_kv.max(0.001));

        if let Some((tmin, tmax)) = eval_breaker_time(brk, current_at_brk_a) {
            let t_nom_ms = ((tmin + tmax) * 0.5) * 1000.0;
            events.push(FaultTripEvent {
                step_order: 0,
                breaker_id: brk.id.clone(),
                breaker_name: brk.name.clone(),
                bus_id: brk.bus_id.clone(),
                current_ka: current_at_brk_a / 1000.0,
                trip_time_ms: t_nom_ms,
                role: String::new(),
            });
        }
    }

    events.sort_by(|a, b| a.trip_time_ms.total_cmp(&b.trip_time_ms));
    for (idx, ev) in events.iter_mut().enumerate() {
        ev.step_order = idx + 1;
        ev.role = match idx {
            0 => "PRIMARY_CLEAR".to_string(),
            1 => "BACKUP_1".to_string(),
            _ => format!("BACKUP_{}", idx),
        };
    }
    events
}
