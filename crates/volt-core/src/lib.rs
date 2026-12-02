#![forbid(unsafe_code)]

pub mod arcflash;
pub mod complex;
pub mod custom_json;
pub mod dxf_sld;
pub mod json;
pub mod linalg;
pub mod loadflow;
pub mod model;
pub mod motor_harmonics;
pub mod presets;
pub mod puil;
pub mod short_circuit;
pub mod tcc;

use arcflash::{solve_arc_flash_all, BusArcFlashResult};
use dxf_sld::{compile_sld_dxf, validate_switchroom_layout, SwitchroomClashCheck};
use json::{apply_overrides, parse_overrides_json, serialize_study_report, StudyOverrides};
use loadflow::{solve_load_flow, LoadFlowResult};
use model::PowerNetwork;
use motor_harmonics::{solve_harmonics_all, solve_motor_starting, HarmonicBusResult, MotorStartResult};
use presets::load_preset;
use short_circuit::{inject_fault, solve_short_circuit_all, BusShortCircuit, FaultInjectionResult, FaultType};
use tcc::{
    audit_breakers, evaluate_selectivity_matrix, sample_cable_damage_curves, sample_tcc_curve,
    simulate_fault_clearing, BreakerAuditResult, CableDamageCurve, FaultTripEvent,
    SelectivityPairResult, TccDeviceCurve,
};

pub const KERNEL_VERSION: &str = "0.1.0";

#[derive(Debug, Clone)]
pub struct StudyReport {
    pub kernel_version: String,
    pub network: PowerNetwork,
    pub load_flow: LoadFlowResult,
    pub short_circuit: Vec<BusShortCircuit>,
    pub selectivity: Vec<SelectivityPairResult>,
    pub breaker_audits: Vec<BreakerAuditResult>,
    pub tcc_curves: Vec<TccDeviceCurve>,
    pub cable_damage_curves: Vec<CableDamageCurve>,
    pub arc_flash: Vec<BusArcFlashResult>,
    pub motor_starts: Vec<MotorStartResult>,
    pub harmonics: Vec<HarmonicBusResult>,
    pub switchroom_checks: Vec<SwitchroomClashCheck>,
    pub active_fault: Option<(FaultInjectionResult, Vec<FaultTripEvent>)>,
}

/// Run the full integrated power systems study suite on a network with optional overrides.
pub fn run_full_study(net: PowerNetwork, ov: &StudyOverrides) -> Result<StudyReport, String> {
    let mut net = net;
    apply_overrides(&mut net, ov);

    let load_flow = solve_load_flow(&net)?;
    let short_circuit = solve_short_circuit_all(&net)?;
    let selectivity = evaluate_selectivity_matrix(&net, &short_circuit);
    let breaker_audits = audit_breakers(&net, &short_circuit);

    // Sample all TCC curves referred to 0.4 kV LV base so MV & LV curves overlay directly!
    let target_kv = 0.4;
    let tcc_curves: Vec<TccDeviceCurve> = net
        .breakers
        .iter()
        .map(|b| {
            let b_kv = net.bus(&b.bus_id).map(|x| x.nominal_kv).unwrap_or(0.4);
            sample_tcc_curve(b, b_kv, target_kv)
        })
        .collect();
    let cable_damage_curves = sample_cable_damage_curves(&net);
    let arc_flash = solve_arc_flash_all(&net, &short_circuit);

    let mut motor_starts = Vec::new();
    for ld in &net.loads {
        if ld.motor.is_some() {
            let m_ov = if ov.motor_load_id.as_deref() == Some(ld.id.as_str()) {
                ov.motor_start_method
            } else {
                None
            };
            if let Ok(ms) = solve_motor_starting(&net, &ld.id, m_ov) {
                motor_starts.push(ms);
            }
        }
    }

    let harmonics = solve_harmonics_all(&net, &short_circuit);
    let switchroom_checks = validate_switchroom_layout(&net);

    let active_fault = if let Some(bus_id) = &ov.fault_bus_id {
        let ftype = ov.fault_type.unwrap_or(FaultType::ThreePhase);
        let rf = ov.fault_rf_ohm.unwrap_or(0.0);
        let fi = inject_fault(&net, bus_id, ftype, rf)?;
        let trips = simulate_fault_clearing(&net, &fi);
        Some((fi, trips))
    } else {
        None
    };

    Ok(StudyReport {
        kernel_version: KERNEL_VERSION.to_string(),
        network: net,
        load_flow,
        short_circuit,
        selectivity,
        breaker_audits,
        tcc_curves,
        cable_damage_curves,
        arc_flash,
        motor_starts,
        harmonics,
        switchroom_checks,
        active_fault,
    })
}

/// Top-level JSON API entry point (shared identically by CLI and WASM).
pub fn run_study_json(request_json: &str) -> Result<String, String> {
    let ov = parse_overrides_json(request_json);
    let preset_id = ov
        .preset_id
        .as_deref()
        .unwrap_or("industrial-plant-1600");
    let net = load_preset(preset_id);
    let report = run_full_study(net, &ov)?;
    Ok(serialize_study_report(&report))
}

/// Top-level DXF export entry point (shared identically by CLI and WASM).
pub fn export_sld_dxf_json(request_json: &str) -> Result<String, String> {
    let ov = parse_overrides_json(request_json);
    let preset_id = ov
        .preset_id
        .as_deref()
        .unwrap_or("industrial-plant-1600");
    let net = load_preset(preset_id);
    let report = run_full_study(net, &ov)?;
    Ok(compile_sld_dxf(
        &report.network,
        &report.load_flow,
        &report.short_circuit,
        &report.selectivity,
    ))
}

/// Execute full study directly on an arbitrary custom topology JSON + overrides JSON.
pub fn run_custom_study_json(network_json: &str, overrides_json: &str) -> Result<String, String> {
    let net = custom_json::parse_network_json(network_json)?;
    let ov = parse_overrides_json(overrides_json);
    let report = run_full_study(net, &ov)?;
    Ok(serialize_study_report(&report))
}

/// Compile IEC 60617 DXF directly from an arbitrary custom topology JSON + overrides JSON.
pub fn export_custom_sld_dxf_json(network_json: &str, overrides_json: &str) -> Result<String, String> {
    let net = custom_json::parse_network_json(network_json)?;
    let ov = parse_overrides_json(overrides_json);
    let report = run_full_study(net, &ov)?;
    Ok(compile_sld_dxf(
        &report.network,
        &report.load_flow,
        &report.short_circuit,
        &report.selectivity,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::complex::Complex64;
    use crate::linalg::ComplexMatrix;
    use crate::presets::list_preset_ids;

    #[test]
    fn complex_matrix_inversion_identity() {
        let mut a = ComplexMatrix::zeros(3);
        a.set(0, 0, Complex64::new(4.0, -2.0));
        a.set(0, 1, Complex64::new(-1.0, 0.5));
        a.set(1, 0, Complex64::new(-1.0, 0.5));
        a.set(1, 1, Complex64::new(3.0, -4.0));
        a.set(1, 2, Complex64::new(-1.2, 0.8));
        a.set(2, 1, Complex64::new(-1.2, 0.8));
        a.set(2, 2, Complex64::new(2.5, -1.5));

        let inv = a.invert().expect("invertible");
        let prod = a.matmul(&inv);
        for i in 0..3 {
            for j in 0..3 {
                let expected = if i == j { Complex64::ONE } else { Complex64::ZERO };
                assert!((prod.get(i, j) - expected).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn all_presets_converge_and_conserve_power() {
        for pid in list_preset_ids() {
            let net = load_preset(pid);
            let rep = run_full_study(net, &StudyOverrides::default()).expect("study ok");
            assert!(rep.load_flow.converged, "Preset {} did not converge", pid);
            assert!(
                rep.load_flow.max_mismatch_pu < 1e-10,
                "Preset {} mismatch {}",
                pid,
                rep.load_flow.max_mismatch_pu
            );
            // Active power conservation: P_gen == P_load + P_loss
            let p_bal = (rep.load_flow.total_gen_kw
                - (rep.load_flow.total_load_kw + rep.load_flow.total_loss_kw))
                .abs();
            assert!(p_bal < 1e-3, "Preset {} P balance error {:.6} kW", pid, p_bal);

            // Switchroom checks must all pass (0 hard clashes)
            for chk in &rep.switchroom_checks {
                assert!(chk.passed, "Preset {} switchroom fail: {}", pid, chk.detail);
            }

            // IEC 60909 identity: Ik2 = sqrt(3)/2 * Ik3 when Z1 == Z2 (utility mode)
            for sc in &rep.short_circuit {
                if sc.energized {
                    let ratio = sc.ik2_ka / sc.ik3_max_ka;
                    let expected = 3.0f64.sqrt() / 2.0;
                    assert!(
                        (ratio - expected).abs() < 1e-6,
                        "Preset {} bus {} Ik2/Ik3 ratio {:.6} != {:.6}",
                        pid,
                        sc.bus_id,
                        ratio,
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn ats_genset_switch_and_fault_injection_work() {
        let ov = StudyOverrides {
            preset_id: Some("industrial-plant-1600".into()),
            ats_mode: Some("GENSET".into()),
            fault_bus_id: Some("BUS_MCC_CHILLER".into()),
            fault_type: Some(FaultType::ThreePhase),
            fault_rf_ohm: Some(0.0),
            ..Default::default()
        };
        let rep = run_full_study(load_preset("industrial-plant-1600"), &ov).expect("genset ok");
        assert!(rep.load_flow.converged);
        assert_eq!(rep.load_flow.active_slack_bus, "BUS_LVMDP");
        let (fi, trips) = rep.active_fault.expect("fault result present");
        assert!(fi.i_fault_ka > 2.0 && fi.i_fault_ka < 15.0);
        assert!(!trips.is_empty(), "Expected at least one breaker to trip");
        assert_eq!(trips[0].breaker_id, "BRK_MCC1");
    }

    #[test]
    fn capacitor_resonance_detector_catches_undetuned_5th_harmonic() {
        // 1600 kVA Sk3 ~ 23.6 MVA; with Q_c = 850 kVAR undetuned, h_r = sqrt(23.6/0.85) ~ 5.27 -> DANGER!
        let mut net = load_preset("industrial-plant-1600");
        net.capacitors[0].rated_kvar = 900.0;
        net.capacitors[0].steps_active = 6;
        net.capacitors[0].detuning_pct = 0.0;
        let rep = run_full_study(net, &StudyOverrides::default()).expect("study ok");
        assert!(rep.harmonics[0].resonance_danger, "Should flag 5th harmonic resonance");
    }

    #[test]
    fn dxf_export_is_valid_ascii_and_contains_layers() {
        let dxf = export_sld_dxf_json("{\"preset_id\":\"industrial-plant-1600\"}").expect("dxf ok");
        assert!(dxf.contains("AC1015"));
        assert!(dxf.contains("E-BUSBAR"));
        assert!(dxf.contains("E-PROT"));
        assert!(dxf.contains("VOLTKERNEL"));
        assert!(dxf.trim_end().ends_with("EOF"));
    }

    #[test]
    fn custom_network_json_roundtrip_and_topology_mutation() {
        let base_json = run_study_json("{\"preset_id\":\"industrial-plant-1600\"}").expect("base ok");
        let parsed = custom_json::parse_network_json(&base_json).expect("roundtrip parse ok");
        assert_eq!(parsed.buses.len(), 6);
        assert_eq!(parsed.cables.len(), 4);
        assert_eq!(parsed.breakers.len(), 6);

        // Mutate transformer 1600 -> 2000 kVA via JSON and run custom study
        let mutated_json = base_json.replacen(
            "\"rated_kva\":1600.000000000",
            "\"rated_kva\":2000.000000000",
            1,
        );
        let custom_out = run_custom_study_json(&mutated_json, "{}").expect("custom study ok");
        let rep_base = run_full_study(load_preset("industrial-plant-1600"), &StudyOverrides::default()).unwrap();
        let net_mut = custom_json::parse_network_json(&custom_out).unwrap();
        assert!((net_mut.transformers[0].rated_kva - 2000.0).abs() < 1e-3);
        let rep_mut = run_full_study(net_mut, &StudyOverrides::default()).unwrap();
        assert!(rep_mut.load_flow.converged);
        // Bigger transformer -> higher LVMDP short-circuit current Ik3!
        assert!(
            rep_mut.short_circuit[1].ik3_max_ka > rep_base.short_circuit[1].ik3_max_ka,
            "2000 kVA TX must raise Ik3 over 1600 kVA TX"
        );
        let custom_dxf = export_custom_sld_dxf_json(&mutated_json, "{}").expect("custom dxf ok");
        assert!(custom_dxf.contains("2000 kVA"));
    }
}
