use crate::complex::Complex64;
use crate::loadflow::{solve_load_flow, solve_load_flow_with_shunts, ExtraShunt};
use crate::model::{HarmonicProfile, MotorStartMethod, PowerNetwork};
use crate::short_circuit::BusShortCircuit;

#[derive(Debug, Clone)]
pub struct MotorStartResult {
    pub load_id: String,
    pub motor_name: String,
    pub bus_id: String,
    pub bus_name: String,
    pub rated_kw: f64,
    pub start_method: String,
    pub rated_current_a: f64,
    pub locked_rotor_current_a: f64,
    pub v_pre_pu: f64,
    pub v_start_terminal_pu: f64,
    pub v_dip_terminal_pct: f64,
    pub v_dip_main_bus_pct: f64,
    pub torque_ratio_pct: f64,
    /// Compliant if terminal dip <= 15% and main shared bus dip <= 10% (IEEE 399 / IEC 60364)
    pub compliant: bool,
    pub recommendation: String,
}

#[derive(Debug, Clone)]
pub struct HarmonicOrderResult {
    pub order: u32,
    pub freq_hz: f64,
    pub i_h_a: f64,
    pub z_h_ohm: f64,
    pub v_h_pct: f64,
}

#[derive(Debug, Clone)]
pub struct HarmonicBusResult {
    pub bus_id: String,
    pub bus_name: String,
    pub sk3_mva: f64,
    pub active_cap_kvar: f64,
    pub detuning_pct: f64,
    pub parallel_resonance_order: f64,
    pub parallel_resonance_hz: f64,
    pub resonance_danger: bool,
    pub thd_v_pct: f64,
    pub tdd_i_pct: f64,
    pub ieee519_limit_thdv_pct: f64,
    pub compliant: bool,
    pub note: String,
    pub spectrum: Vec<HarmonicOrderResult>,
}

/// Evaluate Motor Starting Voltage Dip by injecting the exact locked-rotor admittance
/// into the full Polar Newton-Raphson Load Flow solver.
pub fn solve_motor_starting(
    net: &PowerNetwork,
    load_id: &str,
    method_override: Option<MotorStartMethod>,
) -> Result<MotorStartResult, String> {
    let base_lf = solve_load_flow(net)?;
    let ld = net
        .loads
        .iter()
        .find(|l| l.id == load_id)
        .ok_or_else(|| format!("Unknown motor load_id: {}", load_id))?;
    let mp = ld
        .motor
        .as_ref()
        .ok_or_else(|| format!("Load {} has no motor parameters", load_id))?;
    let bus = net
        .bus(&ld.bus_id)
        .ok_or_else(|| format!("Unknown bus {}", ld.bus_id))?;

    let method = method_override.unwrap_or(mp.start_method);
    let i_rated_a = mp.rated_kw / (3.0f64.sqrt() * bus.nominal_kv * ld.pf.max(0.5) * mp.efficiency.max(0.5));
    let lrc_mult = method.lrc_factor(mp.dol_lrc_mult);
    let i_lrc_a = i_rated_a * lrc_mult;
    let pf_start = method.start_pf();
    let sin_start = (1.0 - pf_start * pf_start).max(0.0).sqrt();

    // Locked-rotor constant-impedance shunt admittance in p.u. on system base:
    // S_lrc = sqrt(3) * V_n * I_lrc (kVA) => Y_lrc_pu = (S_lrc_mva / S_base_mva) * (pf - j*sin_phi)
    let s_lrc_mva = (3.0f64.sqrt() * bus.nominal_kv * i_lrc_a) / 1000.0;
    let y_mag_pu = s_lrc_mva / net.s_base_mva;
    let y_lrc_pu = Complex64::new(y_mag_pu * pf_start, -y_mag_pu * sin_start);

    let start_lf = solve_load_flow_with_shunts(
        net,
        &[ExtraShunt {
            bus_id: ld.bus_id.clone(),
            y_pu: y_lrc_pu,
        }],
        Some(load_id),
    )?;

    let v_pre_pu = base_lf
        .buses
        .iter()
        .find(|b| b.bus_id == ld.bus_id)
        .map(|b| b.v_pu)
        .unwrap_or(1.0);
    let v_start_pu = start_lf
        .buses
        .iter()
        .find(|b| b.bus_id == ld.bus_id)
        .map(|b| b.v_pu)
        .unwrap_or(1.0);
    let v_dip_terminal_pct = ((v_pre_pu - v_start_pu) / v_pre_pu.max(0.1) * 100.0).max(0.0);

    // Find worst dip on main LV distribution bus (highest nominal_kv <= 1.0 kV)
    let mut main_dip = 0.0f64;
    for b_base in &base_lf.buses {
        if b_base.nominal_kv <= 1.0 && b_base.bus_id != ld.bus_id && b_base.energized {
            if let Some(b_st) = start_lf.buses.iter().find(|x| x.bus_id == b_base.bus_id) {
                let dip = ((b_base.v_pu - b_st.v_pu) / b_base.v_pu.max(0.1) * 100.0).max(0.0);
                if dip > main_dip {
                    main_dip = dip;
                }
            }
        }
    }

    // Motor starting torque drops with V^2 (except VFD which controls flux/frequency)
    let torque_ratio_pct = match method {
        MotorStartMethod::Vfd => 100.0,
        MotorStartMethod::StarDelta => (v_start_pu * v_start_pu) * 33.3,
        _ => (v_start_pu * v_start_pu) * 100.0,
    };

    let compliant = v_dip_terminal_pct <= 15.0 && main_dip <= 10.0;
    let recommendation = if compliant {
        format!(
            "{} start compliant: terminal dip {:.2}% (<=15%), shared bus dip {:.2}% (<=10%).",
            method.as_str(),
            v_dip_terminal_pct,
            main_dip
        )
    } else {
        format!(
            "{} exceeds IEEE 399 voltage dip limit ({:.2}% terminal / {:.2}% main bus). Switch to STAR_DELTA, SOFT_STARTER, or VFD.",
            method.as_str(),
            v_dip_terminal_pct,
            main_dip
        )
    };

    Ok(MotorStartResult {
        load_id: ld.id.clone(),
        motor_name: ld.name.clone(),
        bus_id: ld.bus_id.clone(),
        bus_name: bus.name.clone(),
        rated_kw: mp.rated_kw,
        start_method: method.as_str().to_string(),
        rated_current_a: i_rated_a,
        locked_rotor_current_a: i_lrc_a * v_start_pu,
        v_pre_pu,
        v_start_terminal_pu: v_start_pu,
        v_dip_terminal_pct,
        v_dip_main_bus_pct: main_dip,
        torque_ratio_pct,
        compliant,
        recommendation,
    })
}

/// Evaluate IEEE 519-2022 Harmonic Distortion & Capacitor Bank Parallel Resonance on main LV buses.
pub fn solve_harmonics_all(net: &PowerNetwork, sc_list: &[BusShortCircuit]) -> Vec<HarmonicBusResult> {
    let orders: [u32; 6] = [5, 7, 11, 13, 17, 19];

    // Typical IEEE 519 harmonic current spectrum fractions (% of fundamental nonlinear load current)
    let spectrum_frac = |profile: HarmonicProfile, h: u32| -> f64 {
        match profile {
            HarmonicProfile::Linear => 0.0,
            HarmonicProfile::SixPulse => match h {
                5 => 0.225,
                7 => 0.130,
                11 => 0.072,
                13 => 0.052,
                17 => 0.032,
                19 => 0.024,
                _ => 0.0,
            },
            HarmonicProfile::TwelvePulse => match h {
                5 => 0.025,
                7 => 0.018,
                11 => 0.070,
                13 => 0.048,
                17 => 0.010,
                19 => 0.008,
                _ => 0.0,
            },
        }
    };

    // Total plant nonlinear harmonic currents reflected to LV main bus (conservative vector sum)
    let mut results = Vec::new();
    for cap in &net.capacitors {
        let Some(bus) = net.bus(&cap.bus_id) else {
            continue;
        };
        let Some(sc) = sc_list.iter().find(|s| s.bus_id == bus.id) else {
            continue;
        };
        if !sc.energized || sc.sk3_mva <= 0.01 {
            continue;
        }

        // Sum all nonlinear loads on LV side
        let mut total_lv_fund_a = 0.0;
        let mut i_harm = [0.0f64; 6];
        for ld in &net.loads {
            let p_eff = ld.p_kw * ld.demand_factor;
            let i_fund = p_eff / (3.0f64.sqrt() * bus.nominal_kv * ld.pf.max(0.5));
            total_lv_fund_a += i_fund;
            for (idx, &h) in orders.iter().enumerate() {
                i_harm[idx] += i_fund * spectrum_frac(ld.harmonic_profile, h);
            }
        }

        let qc_mvar = cap.active_kvar() / 1000.0;
        let p_detune = (cap.detuning_pct / 100.0).clamp(0.0, 0.25);

        // Fundamental system impedance at this bus: Z1_ohm = R1 + j X1
        let r1 = sc.z1_ohm.re.max(1e-5);
        let x1 = sc.z1_ohm.im.max(1e-5);

        // Parallel resonance order h_r
        let h_res = if qc_mvar > 1e-4 {
            let xc_fund = (bus.nominal_kv * bus.nominal_kv) / qc_mvar;
            let xl_reactor = p_detune * xc_fund;
            // Parallel resonance when X_s(h) + X_reactor(h) = X_c(h) => h^2 (X1 + p*Xc) = Xc
            (xc_fund / (x1 + xl_reactor)).sqrt()
        } else {
            0.0
        };
        let f_res = h_res * net.frequency_hz;

        let mut spec_out = Vec::with_capacity(orders.len());
        let mut v_sq_sum = 0.0;
        let mut i_sq_sum = 0.0;
        let v_ln_volts = (bus.nominal_kv * 1000.0) / 3.0f64.sqrt();

        for (idx, &h) in orders.iter().enumerate() {
            let hf = h as f64;
            // Skin-effect damping on system resistance at harmonic order h
            let z_sys_h = Complex64::new(r1 * hf.sqrt(), x1 * hf);
            let y_sys_h = z_sys_h.inv();

            let y_cap_h = if qc_mvar > 1e-4 {
                let xc_fund = (bus.nominal_kv * bus.nominal_kv) / qc_mvar;
                let r_reactor = 0.012 * xc_fund * p_detune.max(0.01);
                let x_branch = (p_detune * xc_fund * hf) - (xc_fund / hf);
                Complex64::new(r_reactor, x_branch).inv()
            } else {
                Complex64::ZERO
            };

            // Add modest resistive load damping (~10% of nominal plant load)
            let p_load_mw = (total_lv_fund_a * 3.0f64.sqrt() * bus.nominal_kv / 1000.0).max(0.05);
            let r_damp = (bus.nominal_kv * bus.nominal_kv) / (p_load_mw * 0.25);
            let y_tot_h = y_sys_h + y_cap_h + Complex64::new(1.0 / r_damp, 0.0);
            let z_tot_h = y_tot_h.inv();

            let ih = i_harm[idx];
            let vh_volts = ih * z_tot_h.abs();
            let vh_pct = (vh_volts / v_ln_volts.max(1.0)) * 100.0;
            v_sq_sum += vh_pct * vh_pct;
            i_sq_sum += ih * ih;

            spec_out.push(HarmonicOrderResult {
                order: h,
                freq_hz: hf * net.frequency_hz,
                i_h_a: ih,
                z_h_ohm: z_tot_h.abs(),
                v_h_pct: vh_pct,
            });
        }

        let thd_v_pct = v_sq_sum.sqrt();
        let tdd_i_pct = (i_sq_sum.sqrt() / total_lv_fund_a.max(1.0)) * 100.0;
        let limit_thdv = if bus.nominal_kv <= 1.0 { 8.0 } else { 5.0 };

        // Danger if parallel resonance lands within +-0.6 of a characteristic harmonic (5, 7, 11, 13)
        let resonance_danger = qc_mvar > 1e-4
            && [5.0, 7.0, 11.0, 13.0]
                .iter()
                .any(|&ch| (h_res - ch).abs() <= 0.65);

        let compliant = thd_v_pct <= limit_thdv && !resonance_danger;
        let note = if resonance_danger {
            format!(
                "RESONANCE ALERT: h_r={:.2} ({:.0} Hz) amplifies characteristic harmonic! Set detuning reactor to 7% (189 Hz).",
                h_res, f_res
            )
        } else if thd_v_pct > limit_thdv {
            format!(
                "THD_V {:.2}% exceeds IEEE 519 limit ({:.1}%). Add 7% detuned reactor or active harmonic filter.",
                thd_v_pct, limit_thdv
            )
        } else if qc_mvar > 1e-4 {
            format!(
                "IEEE 519 COMPLIANT: THD_V {:.2}% <= {:.1}%, resonance safe at h_r={:.2} ({:.0} Hz, p={:.0}%).",
                thd_v_pct, limit_thdv, h_res, f_res, cap.detuning_pct
            )
        } else {
            format!("IEEE 519 COMPLIANT: THD_V {:.2}% <= {:.1}% (capacitor bank OFF).", thd_v_pct, limit_thdv)
        };

        results.push(HarmonicBusResult {
            bus_id: bus.id.clone(),
            bus_name: bus.name.clone(),
            sk3_mva: sc.sk3_mva,
            active_cap_kvar: cap.active_kvar(),
            detuning_pct: cap.detuning_pct,
            parallel_resonance_order: h_res,
            parallel_resonance_hz: f_res,
            resonance_danger,
            thd_v_pct,
            tdd_i_pct,
            ieee519_limit_thdv_pct: limit_thdv,
            compliant,
            note,
            spectrum: spec_out,
        });
    }
    results
}
