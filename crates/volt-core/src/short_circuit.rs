use crate::complex::Complex64;
use crate::linalg::ComplexMatrix;
use crate::loadflow::{find_energized_buses, is_branch_closed};
use crate::model::{PowerNetwork, VectorGroup};
use crate::puil::{cable_z_at_20c, compute_cable_params};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FaultType {
    ThreePhase,
    LineToLine,
    SingleLineToGround,
}

impl FaultType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ThreePhase => "3PH",
            Self::LineToLine => "LL",
            Self::SingleLineToGround => "SLG",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "LL" | "2PH" | "L-L" => Self::LineToLine,
            "SLG" | "1PH" | "L-G" | "LG" => Self::SingleLineToGround,
            _ => Self::ThreePhase,
        }
    }
}

#[derive(Debug, Clone)]
pub struct BusShortCircuit {
    pub bus_id: String,
    pub bus_name: String,
    pub nominal_kv: f64,
    pub c_max: f64,
    pub z1_ohm: Complex64,
    pub z0_ohm: Complex64,
    /// Max 3-phase symmetrical initial short-circuit current I''k3 (kA)
    pub ik3_max_ka: f64,
    /// Min 3-phase short-circuit current I''k3_min (kA) at hot cable + c_min=0.95
    pub ik3_min_ka: f64,
    /// Line-to-line short-circuit current I''k2 (kA)
    pub ik2_ka: f64,
    /// Single-line-to-ground short-circuit current I''k1 (kA)
    pub ik1_ka: f64,
    /// Short-circuit apparent power S''k3 (MVA)
    pub sk3_mva: f64,
    /// R/X ratio at fault point
    pub r_over_x: f64,
    /// IEC 60909 peak factor kappa
    pub kappa: f64,
    /// Peak asymmetrical short-circuit current ip (kA)
    pub ip_ka: f64,
    /// DC decay time constant tau = L/R (ms)
    pub dc_tau_ms: f64,
    /// Thermal equivalent short-circuit current Ith for 1s (kA)
    pub ith_1s_ka: f64,
    pub energized: bool,
}

#[derive(Debug, Clone)]
pub struct FaultBusVoltage {
    pub bus_id: String,
    pub v_pre_pu: f64,
    pub v_fault_pu: f64,
    pub v_sag_pct: f64,
}

#[derive(Debug, Clone)]
pub struct FaultBranchCurrent {
    pub branch_id: String,
    pub from_bus: String,
    pub to_bus: String,
    pub i_fault_ka: f64,
    pub direction_from_to: bool,
}

#[derive(Debug, Clone)]
pub struct FaultInjectionResult {
    pub fault_bus_id: String,
    pub fault_type: FaultType,
    pub fault_impedance_ohm: f64,
    pub i_fault_ka: f64,
    pub i_peak_ka: f64,
    pub r_over_x: f64,
    pub bus_voltages: Vec<FaultBusVoltage>,
    pub branch_currents: Vec<FaultBranchCurrent>,
}

/// Voltage factor c_max per IEC 60909-0 Table 1.
pub fn iec60909_c_max(nominal_kv: f64, lv_c_max: f64) -> f64 {
    if nominal_kv <= 1.0 {
        lv_c_max.clamp(1.05, 1.10)
    } else {
        1.10
    }
}

/// IEC 60909-0 Eq. (12): Transformer impedance correction factor KT = 0.95 * c_max / (1 + 0.6 * x_T).
pub fn transformer_kt(c_max: f64, x_t_pu_own: f64) -> f64 {
    (0.95 * c_max) / (1.0 + 0.6 * x_t_pu_own)
}

/// IEC 60909-0 Eq. (55): Peak factor kappa = 1.02 + 0.98 * exp(-3 * R/X).
pub fn iec60909_kappa(r_over_x: f64) -> f64 {
    let rx = r_over_x.max(0.0);
    (1.02 + 0.98 * (-3.0 * rx).exp()).clamp(1.02, 2.0)
}

struct SequenceMatrices {
    active_indices: Vec<usize>,
    global_to_local: HashMap<usize, usize>,
    z1: ComplexMatrix,
    z2: ComplexMatrix,
    z0: ComplexMatrix,
    tx_z1_pu: HashMap<String, Complex64>,
    cable_z1_pu: HashMap<String, Complex64>,
}

fn build_sequence_matrices(net: &PowerNetwork, is_max: bool) -> Result<SequenceMatrices, String> {
    let (energized_set, _) = find_energized_buses(net);
    let mut active_indices: Vec<usize> = energized_set.iter().copied().collect();
    active_indices.sort_unstable();
    let m = active_indices.len();
    let mut global_to_local = HashMap::with_capacity(m);
    for (local, &gi) in active_indices.iter().enumerate() {
        global_to_local.insert(gi, local);
    }

    let mut y1 = ComplexMatrix::zeros(m);
    let mut y2 = ComplexMatrix::zeros(m);
    let mut y0 = ComplexMatrix::zeros(m);
    let s_base_kva = net.s_base_mva * 1000.0;

    // 1. Utility sources
    for u in &net.utilities {
        if !u.online {
            continue;
        }
        if let Some(gi) = net.bus_index(&u.bus_id) {
            if let Some(&i) = global_to_local.get(&gi) {
                let c_u = if is_max {
                    iec60909_c_max(net.buses[gi].nominal_kv, net.lv_c_max)
                } else {
                    0.95
                };
                let sc_mva = if is_max { u.sc_mva_max } else { u.sc_mva_min };
                let z_mag = c_u * (net.s_base_mva / sc_mva.max(0.1));
                let rx = 1.0 / u.xr_ratio.max(0.1);
                let x1 = z_mag / (1.0 + rx * rx).sqrt();
                let r1 = x1 * rx;
                let zq1 = Complex64::new(r1, x1);
                let yq1 = zq1.inv();
                y1.add_assign(i, i, yq1);
                y2.add_assign(i, i, yq1);

                let x0 = x1 * u.x0_x1_ratio;
                let r0 = x0 * u.r0_x0_ratio;
                let zq0 = Complex64::new(r0, x0);
                y0.add_assign(i, i, zq0.inv());
            }
        }
    }

    // 2. Synchronous Generators (with IEC 60909 KG correction factor)
    for g in &net.generators {
        if !g.online {
            continue;
        }
        if let Some(gi) = net.bus_index(&g.bus_id) {
            if let Some(&i) = global_to_local.get(&gi) {
                let c_g = if is_max {
                    iec60909_c_max(net.buses[gi].nominal_kv, net.lv_c_max)
                } else {
                    0.95
                };
                let sin_phi = (1.0 - g.pf * g.pf).max(0.0).sqrt();
                let kg = (net.buses[gi].nominal_kv / g.rated_kv)
                    * (c_g / (1.0 + g.xd_subtransient_pu * sin_phi));
                let scale = s_base_kva / g.rated_kva;
                let zg1 = Complex64::new(g.ra_pu * scale, g.xd_subtransient_pu * scale).scale(kg);
                let zg2 = Complex64::new(g.ra_pu * scale, g.x2_pu * scale).scale(kg);
                let zg0 = Complex64::new(g.ra_pu * scale, g.x0_pu * scale).scale(kg);
                y1.add_assign(i, i, zg1.inv());
                y2.add_assign(i, i, zg2.inv());
                y0.add_assign(i, i, zg0.inv());
            }
        }
    }

    // 3. Transformers (with IEC 60909 KT correction & exact Dyn11 zero-sequence isolation)
    let mut tx_z1_pu = HashMap::new();
    for tx in &net.transformers {
        if !is_branch_closed(net, &tx.id, tx.online) {
            continue;
        }
        let (Some(gi), Some(gj)) = (net.bus_index(&tx.from_bus), net.bus_index(&tx.to_bus)) else {
            continue;
        };
        let (Some(&i), Some(&j)) = (global_to_local.get(&gi), global_to_local.get(&gj)) else {
            continue;
        };
        let z_mag_own = tx.uk_pct / 100.0;
        let r_own = (tx.p_cu_kw / tx.rated_kva).min(z_mag_own * 0.9);
        let x_own = (z_mag_own * z_mag_own - r_own * r_own).max(1e-10).sqrt();
        let c_lv = iec60909_c_max(tx.lv_kv, net.lv_c_max);
        let kt = transformer_kt(c_lv, x_own);
        let scale = s_base_kva / tx.rated_kva;
        let zt1 = Complex64::new(r_own * scale, x_own * scale).scale(kt);
        let yt1 = zt1.inv();
        tx_z1_pu.insert(tx.id.clone(), zt1);

        y1.add_assign(i, i, yt1);
        y1.add_assign(j, j, yt1);
        y1.add_assign(i, j, -yt1);
        y1.add_assign(j, i, -yt1);

        y2.add_assign(i, i, yt1);
        y2.add_assign(j, j, yt1);
        y2.add_assign(i, j, -yt1);
        y2.add_assign(j, i, -yt1);

        // Zero-sequence model by Vector Group
        let z_base_lv = (tx.lv_kv * tx.lv_kv) / net.s_base_mva;
        let z_n_pu = Complex64::new(3.0 * tx.neutral_grounding_ohm / z_base_lv, 0.0);
        // Typical Dyn11 core-type zero-sequence impedance ~ 0.95 * Zt1
        let zt0 = zt1.scale(0.95) + z_n_pu;
        let yt0 = zt0.inv();
        match tx.vector_group {
            VectorGroup::Dyn11 => {
                // HV Delta blocks HV zero-sequence; LV grounded Star provides local ground return
                y0.add_assign(j, j, yt0);
            }
            VectorGroup::Ynyn0 => {
                y0.add_assign(i, i, yt0);
                y0.add_assign(j, j, yt0);
                y0.add_assign(i, j, -yt0);
                y0.add_assign(j, i, -yt0);
            }
            VectorGroup::Dd0 => {
                // Both sides ungrounded in zero sequence
            }
        }
    }

    // 4. Cables (20°C for I''k_max, operating temp 70/90°C for I''k_min per IEC 60909)
    let mut cable_z1_pu = HashMap::new();
    for c in &net.cables {
        if !is_branch_closed(net, &c.id, c.online) {
            continue;
        }
        let (Some(gi), Some(gj)) = (net.bus_index(&c.from_bus), net.bus_index(&c.to_bus)) else {
            continue;
        };
        let (Some(&i), Some(&j)) = (global_to_local.get(&gi), global_to_local.get(&gj)) else {
            continue;
        };
        let (z1_ohm, z0_ohm) = if is_max {
            cable_z_at_20c(c, net.frequency_hz)
        } else {
            let p = compute_cable_params(c, net.frequency_hz);
            (p.z1_ohm, p.z0_ohm)
        };
        let v_kv = net.buses[gj].nominal_kv;
        let z_base = (v_kv * v_kv) / net.s_base_mva;
        let z1_pu = z1_ohm.scale(1.0 / z_base);
        let z0_pu = z0_ohm.scale(1.0 / z_base);
        cable_z1_pu.insert(c.id.clone(), z1_pu);

        let y_c1 = z1_pu.inv();
        y1.add_assign(i, i, y_c1);
        y1.add_assign(j, j, y_c1);
        y1.add_assign(i, j, -y_c1);
        y1.add_assign(j, i, -y_c1);

        y2.add_assign(i, i, y_c1);
        y2.add_assign(j, j, y_c1);
        y2.add_assign(i, j, -y_c1);
        y2.add_assign(j, i, -y_c1);

        let y_c0 = z0_pu.inv();
        y0.add_assign(i, i, y_c0);
        y0.add_assign(j, j, y_c0);
        y0.add_assign(i, j, -y_c0);
        y0.add_assign(j, i, -y_c0);
    }

    // Add tiny leak conductance (1e-9 p.u.) to isolated zero-sequence nodes so Y0 is non-singular
    for i in 0..m {
        if y0.get(i, i).abs() < 1e-12 {
            y0.add_assign(i, i, Complex64::new(1e-9, 0.0));
        }
    }

    let z1 = y1.invert()?;
    let z2 = y2.invert()?;
    let z0 = y0.invert()?;

    Ok(SequenceMatrices {
        active_indices,
        global_to_local,
        z1,
        z2,
        z0,
        tx_z1_pu,
        cable_z1_pu,
    })
}

/// Run full IEC 60909-0 short-circuit calculation across all buses in the network.
pub fn solve_short_circuit_all(net: &PowerNetwork) -> Result<Vec<BusShortCircuit>, String> {
    let seq_max = build_sequence_matrices(net, true)?;
    let seq_min = build_sequence_matrices(net, false)?;

    let mut out = Vec::with_capacity(net.buses.len());
    for (gi, bus) in net.buses.iter().enumerate() {
        let c_max = iec60909_c_max(bus.nominal_kv, net.lv_c_max);
        let z_base = (bus.nominal_kv * bus.nominal_kv) / net.s_base_mva;
        let i_base_ka = net.s_base_mva / (3.0f64.sqrt() * bus.nominal_kv);

        let Some(&li) = seq_max.global_to_local.get(&gi) else {
            out.push(BusShortCircuit {
                bus_id: bus.id.clone(),
                bus_name: bus.name.clone(),
                nominal_kv: bus.nominal_kv,
                c_max,
                z1_ohm: Complex64::ZERO,
                z0_ohm: Complex64::ZERO,
                ik3_max_ka: 0.0,
                ik3_min_ka: 0.0,
                ik2_ka: 0.0,
                ik1_ka: 0.0,
                sk3_mva: 0.0,
                r_over_x: 0.0,
                kappa: 1.02,
                ip_ka: 0.0,
                dc_tau_ms: 0.0,
                ith_1s_ka: 0.0,
                energized: false,
            });
            continue;
        };

        let z1_pu = seq_max.z1.get(li, li);
        let z2_pu = seq_max.z2.get(li, li);
        let z0_pu = seq_max.z0.get(li, li);
        let z1_min_pu = seq_min.z1.get(li, li);

        let z1_ohm = z1_pu.scale(z_base);
        let z0_ohm = z0_pu.scale(z_base);

        let ik3_max_ka = (c_max / z1_pu.abs().max(1e-12)) * i_base_ka;
        let ik3_min_ka = (0.95 / z1_min_pu.abs().max(1e-12)) * i_base_ka;
        let ik2_ka = (3.0f64.sqrt() * c_max / (z1_pu + z2_pu).abs().max(1e-12)) * i_base_ka;
        let ik1_ka = (3.0 * c_max / (z1_pu + z2_pu + z0_pu).abs().max(1e-12)) * i_base_ka;
        let sk3_mva = 3.0f64.sqrt() * bus.nominal_kv * ik3_max_ka;

        let r_over_x = if z1_ohm.im.abs() > 1e-12 {
            (z1_ohm.re / z1_ohm.im).max(0.0)
        } else {
            10.0
        };
        let kappa = iec60909_kappa(r_over_x);
        let ip_ka = kappa * 2.0f64.sqrt() * ik3_max_ka;
        let omega = 2.0 * std::f64::consts::PI * net.frequency_hz;
        let dc_tau_ms = if z1_ohm.re > 1e-12 {
            (z1_ohm.im / (omega * z1_ohm.re)) * 1000.0
        } else {
            0.0
        };
        // Thermal equivalent Ith for tk=1.0s: sqrt(m + n) * I''k3 (simplified conservative IEC 60909 Fig. 21)
        let m_factor = (0.015 * (dc_tau_ms / 10.0)).clamp(0.0, 0.25);
        let ith_1s_ka = ik3_max_ka * (1.0 + m_factor).sqrt();

        out.push(BusShortCircuit {
            bus_id: bus.id.clone(),
            bus_name: bus.name.clone(),
            nominal_kv: bus.nominal_kv,
            c_max,
            z1_ohm,
            z0_ohm,
            ik3_max_ka,
            ik3_min_ka,
            ik2_ka,
            ik1_ka,
            sk3_mva,
            r_over_x,
            kappa,
            ip_ka,
            dc_tau_ms,
            ith_1s_ka,
            energized: true,
        });
    }
    Ok(out)
}

/// Inject a live fault (3PH / LL / SLG) with optional fault resistance Rf (Ohm) at a target bus,
/// returning the exact plant-wide voltage sag profile and every branch fault current contribution.
pub fn inject_fault(
    net: &PowerNetwork,
    fault_bus_id: &str,
    fault_type: FaultType,
    rf_ohm: f64,
) -> Result<FaultInjectionResult, String> {
    let seq = build_sequence_matrices(net, true)?;
    let gf = net
        .bus_index(fault_bus_id)
        .ok_or_else(|| format!("Unknown bus_id: {}", fault_bus_id))?;
    let lf = *seq
        .global_to_local
        .get(&gf)
        .ok_or_else(|| format!("Bus {} is de-energized", fault_bus_id))?;

    let f_bus = &net.buses[gf];
    let c_max = iec60909_c_max(f_bus.nominal_kv, net.lv_c_max);
    let z_base_f = (f_bus.nominal_kv * f_bus.nominal_kv) / net.s_base_mva;
    let i_base_f_ka = net.s_base_mva / (3.0f64.sqrt() * f_bus.nominal_kv);
    let zf_pu = Complex64::new(rf_ohm.max(0.0) / z_base_f, 0.0);

    let z1_ff = seq.z1.get(lf, lf);
    let z2_ff = seq.z2.get(lf, lf);
    let z0_ff = seq.z0.get(lf, lf);
    let v_pre = Complex64::new(c_max, 0.0);

    let (i1_f, i2_f, i0_f, z_eq) = match fault_type {
        FaultType::ThreePhase => {
            let zeq = z1_ff + zf_pu;
            (v_pre / zeq, Complex64::ZERO, Complex64::ZERO, zeq)
        }
        FaultType::LineToLine => {
            let zeq = z1_ff + z2_ff + zf_pu;
            let i1 = v_pre / zeq;
            (i1, -i1, Complex64::ZERO, zeq)
        }
        FaultType::SingleLineToGround => {
            let zeq = z1_ff + z2_ff + z0_ff + zf_pu.scale(3.0);
            let i1 = v_pre / zeq;
            (i1, i1, i1, zeq)
        }
    };

    let i_fault_pu = match fault_type {
        FaultType::ThreePhase => i1_f.abs(),
        FaultType::LineToLine => 3.0f64.sqrt() * i1_f.abs(),
        FaultType::SingleLineToGround => 3.0 * i1_f.abs(),
    };
    let i_fault_ka = i_fault_pu * i_base_f_ka;
    let r_over_x = if z_eq.im.abs() > 1e-12 {
        (z_eq.re / z_eq.im).max(0.0)
    } else {
        10.0
    };
    let i_peak_ka = iec60909_kappa(r_over_x) * 2.0f64.sqrt() * i_fault_ka;

    // Post-fault bus voltages across entire network: V1_i = V_pre - Z1_if * I1_f, etc.
    let m = seq.active_indices.len();
    let mut v1_local = vec![Complex64::ZERO; m];
    let mut v2_local = vec![Complex64::ZERO; m];
    let mut v0_local = vec![Complex64::ZERO; m];
    for li in 0..m {
        v1_local[li] = v_pre - seq.z1.get(li, lf) * i1_f;
        v2_local[li] = -seq.z2.get(li, lf) * i2_f;
        v0_local[li] = -seq.z0.get(li, lf) * i0_f;
    }

    let mut bus_voltages = Vec::with_capacity(net.buses.len());
    for (gi, bus) in net.buses.iter().enumerate() {
        if let Some(&li) = seq.global_to_local.get(&gi) {
            let phases = Complex64::seq_to_phase(v0_local[li], v1_local[li], v2_local[li]);
            // Report worst-hit phase voltage magnitude in p.u.
            let v_min_pu = phases
                .iter()
                .map(|p| p.abs() / c_max)
                .fold(f64::INFINITY, f64::min)
                .clamp(0.0, 1.2);
            bus_voltages.push(FaultBusVoltage {
                bus_id: bus.id.clone(),
                v_pre_pu: 1.0,
                v_fault_pu: v_min_pu,
                v_sag_pct: ((1.0 - v_min_pu) * 100.0).max(0.0),
            });
        } else {
            bus_voltages.push(FaultBusVoltage {
                bus_id: bus.id.clone(),
                v_pre_pu: 0.0,
                v_fault_pu: 0.0,
                v_sag_pct: 100.0,
            });
        }
    }

    // Branch fault currents (Transformers + Cables)
    let mut branch_currents = Vec::new();
    for tx in &net.transformers {
        let Some(&zt1) = seq.tx_z1_pu.get(&tx.id) else {
            continue;
        };
        let (Some(gi), Some(gj)) = (net.bus_index(&tx.from_bus), net.bus_index(&tx.to_bus)) else {
            continue;
        };
        let (Some(&li), Some(&lj)) = (seq.global_to_local.get(&gi), seq.global_to_local.get(&gj)) else {
            continue;
        };
        let i1_br = (v1_local[li] - v1_local[lj]) / zt1;
        let i2_br = (v2_local[li] - v2_local[lj]) / zt1;
        let i0_br = match tx.vector_group {
            VectorGroup::Dyn11 => -v0_local[lj] / zt1.scale(0.95),
            VectorGroup::Ynyn0 => (v0_local[li] - v0_local[lj]) / zt1.scale(0.95),
            VectorGroup::Dd0 => Complex64::ZERO,
        };
        let phases = Complex64::seq_to_phase(i0_br, i1_br, i2_br);
        let max_pu = phases.iter().map(|p| p.abs()).fold(0.0f64, f64::max);
        let i_base_lv_ka = net.s_base_mva / (3.0f64.sqrt() * tx.lv_kv);
        branch_currents.push(FaultBranchCurrent {
            branch_id: tx.id.clone(),
            from_bus: tx.from_bus.clone(),
            to_bus: tx.to_bus.clone(),
            i_fault_ka: max_pu * i_base_lv_ka,
            direction_from_to: (v1_local[li].abs() >= v1_local[lj].abs()),
        });
    }

    for c in &net.cables {
        let Some(&zc1) = seq.cable_z1_pu.get(&c.id) else {
            continue;
        };
        let (Some(gi), Some(gj)) = (net.bus_index(&c.from_bus), net.bus_index(&c.to_bus)) else {
            continue;
        };
        let (Some(&li), Some(&lj)) = (seq.global_to_local.get(&gi), seq.global_to_local.get(&gj)) else {
            continue;
        };
        let i1_br = (v1_local[li] - v1_local[lj]) / zc1;
        let i2_br = (v2_local[li] - v2_local[lj]) / zc1;
        let zc0 = Complex64::new(zc1.re * 3.5, zc1.im * 3.2);
        let i0_br = (v0_local[li] - v0_local[lj]) / zc0;
        let phases = Complex64::seq_to_phase(i0_br, i1_br, i2_br);
        let max_pu = phases.iter().map(|p| p.abs()).fold(0.0f64, f64::max);
        let i_base_ka = net.s_base_mva / (3.0f64.sqrt() * net.buses[gj].nominal_kv);
        branch_currents.push(FaultBranchCurrent {
            branch_id: c.id.clone(),
            from_bus: c.from_bus.clone(),
            to_bus: c.to_bus.clone(),
            i_fault_ka: max_pu * i_base_ka,
            direction_from_to: (v1_local[li].abs() >= v1_local[lj].abs()),
        });
    }

    Ok(FaultInjectionResult {
        fault_bus_id: fault_bus_id.to_string(),
        fault_type,
        fault_impedance_ohm: rf_ohm,
        i_fault_ka,
        i_peak_ka,
        r_over_x,
        bus_voltages,
        branch_currents,
    })
}
