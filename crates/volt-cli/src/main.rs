#![forbid(unsafe_code)]

use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;
use volt_core::dxf_sld::compile_sld_dxf;
use volt_core::json::{serialize_study_report, StudyOverrides};
use volt_core::loadflow::solve_load_flow;
use volt_core::model::MotorStartMethod;
use volt_core::motor_harmonics::solve_motor_starting;
use volt_core::presets::{list_preset_ids, load_preset};
use volt_core::short_circuit::{inject_fault, solve_short_circuit_all, FaultType};
use volt_core::tcc::{evaluate_selectivity_matrix, simulate_fault_clearing};
use volt_core::{run_full_study, StudyReport, KERNEL_VERSION};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        return;
    }
    let res = match args[1].as_str() {
        "study" => cmd_study(&args[2..]),
        "fault" => cmd_fault(&args[2..]),
        "bench" => cmd_bench(),
        "verify-invariants" => cmd_verify_invariants(),
        "presets" => {
            for p in list_preset_ids() {
                println!("{}", p);
            }
            Ok(())
        }
        _ => {
            print_usage();
            Ok(())
        }
    };
    if let Err(e) = res {
        eprintln!("ERROR: {}", e);
        std::process::exit(1);
    }
}

fn print_usage() {
    println!("volt-kernel v{} — Zero-Dependency Industrial Power Systems Engine", KERNEL_VERSION);
    println!("Usage:");
    println!("  volt-kernel study [--preset <id> | --network <file.json>] [--out <dir>] [--ats UTILITY|GENSET] [--fault-bus <id>]");
    println!("  volt-kernel fault [--preset <id> | --network <file.json>] --bus <bus_id> [--type 3PH|LL|SLG] [--rf <ohm>]");
    println!("  volt-kernel bench");
    println!("  volt-kernel verify-invariants");
    println!("  volt-kernel presets");
}

fn flag_val(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

fn load_network_from_args(args: &[String]) -> Result<(volt_core::model::PowerNetwork, String), String> {
    if let Some(path) = flag_val(args, "--network") {
        let src = fs::read_to_string(&path).map_err(|e| format!("Failed reading {}: {}", path, e))?;
        let net = volt_core::custom_json::parse_network_json(&src)?;
        let id = net.id.clone();
        Ok((net, id))
    } else {
        let preset_id = flag_val(args, "--preset").unwrap_or_else(|| "industrial-plant-1600".into());
        Ok((load_preset(&preset_id), preset_id))
    }
}

fn cmd_study(args: &[String]) -> Result<(), String> {
    let (net, preset_id) = load_network_from_args(args)?;
    let out_dir = PathBuf::from(flag_val(args, "--out").unwrap_or_else(|| "out".into()));
    let ats = flag_val(args, "--ats");
    let fault_bus = flag_val(args, "--fault-bus");

    let ov = StudyOverrides {
        preset_id: Some(preset_id.clone()),
        ats_mode: ats,
        fault_bus_id: fault_bus,
        fault_type: Some(FaultType::ThreePhase),
        fault_rf_ohm: Some(0.0),
        ..Default::default()
    };

    let t0 = Instant::now();
    let report = run_full_study(net, &ov)?;
    let elapsed_us = t0.elapsed().as_micros();

    fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let json = serialize_study_report(&report);
    let dxf = compile_sld_dxf(
        &report.network,
        &report.load_flow,
        &report.short_circuit,
        &report.selectivity,
    );
    let dossier = render_markdown_dossier(&report, elapsed_us);

    fs::write(out_dir.join("study_report.json"), &json).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("sld_shop_drawing.dxf"), &dxf).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("ENGINEERING_DOSSIER.md"), &dossier).map_err(|e| e.to_string())?;

    println!(
        "STUDY OK [{}] in {} us | NR {} iters (err {:.2e}) | Load {:.1} kW | Loss {:.2} kW | PF {:.3}",
        preset_id,
        elapsed_us,
        report.load_flow.iterations,
        report.load_flow.max_mismatch_pu,
        report.load_flow.total_load_kw,
        report.load_flow.total_loss_kw,
        report.load_flow.plant_pf
    );
    println!("  Wrote: {}", out_dir.join("study_report.json").display());
    println!("  Wrote: {}", out_dir.join("sld_shop_drawing.dxf").display());
    println!("  Wrote: {}", out_dir.join("ENGINEERING_DOSSIER.md").display());
    Ok(())
}

fn cmd_fault(args: &[String]) -> Result<(), String> {
    let (net, preset_id) = load_network_from_args(args)?;
    let bus_id = flag_val(args, "--bus").unwrap_or_else(|| "BUS_MCC_CHILLER".into());
    let ftype = FaultType::from_str_loose(&flag_val(args, "--type").unwrap_or_else(|| "3PH".into()));
    let rf = flag_val(args, "--rf")
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);

    let fi = inject_fault(&net, &bus_id, ftype, rf)?;
    let trips = simulate_fault_clearing(&net, &fi);

    println!(
        "FAULT SIMULATION [{} @ {} | {} | Rf={:.3} Ohm]",
        preset_id, bus_id, ftype.as_str(), rf
    );
    println!(
        "  If = {:.3} kA | ip = {:.3} kA | R/X = {:.3}",
        fi.i_fault_ka, fi.i_peak_ka, fi.r_over_x
    );
    println!("  Bus Voltage Collapse:");
    for bv in &fi.bus_voltages {
        println!(
            "    {:18} V_fault = {:.3} p.u. (sag -{:.1}%)",
            bv.bus_id, bv.v_fault_pu, bv.v_sag_pct
        );
    }
    println!("  Protection Clearing Sequence:");
    for ev in &trips {
        println!(
            "    #{} [{:13}] {:24} @ {:6.2} kA -> {:7.1} ms",
            ev.step_order, ev.role, ev.breaker_name, ev.current_ka, ev.trip_time_ms
        );
    }
    Ok(())
}

fn cmd_bench() -> Result<(), String> {
    let net = load_preset("industrial-plant-1600");
    let n_runs = 2000usize;

    let t0 = Instant::now();
    let mut checksum = 0.0f64;
    for _ in 0..n_runs {
        let lf = solve_load_flow(&net)?;
        checksum += lf.total_loss_kw;
    }
    let dt_lf = t0.elapsed().as_secs_f64();

    let t1 = Instant::now();
    for _ in 0..n_runs {
        let sc = solve_short_circuit_all(&net)?;
        checksum += sc[1].ik3_max_ka;
    }
    let dt_sc = t1.elapsed().as_secs_f64();

    let sc_once = solve_short_circuit_all(&net)?;
    let t2 = Instant::now();
    for _ in 0..n_runs {
        let sel = evaluate_selectivity_matrix(&net, &sc_once);
        checksum += sel.len() as f64;
    }
    let dt_sel = t2.elapsed().as_secs_f64();

    let t3 = Instant::now();
    let n_full = 500usize;
    let ov = StudyOverrides::default();
    for _ in 0..n_full {
        let r = run_full_study(net.clone(), &ov)?;
        checksum += r.load_flow.plant_pf;
    }
    let dt_full = t3.elapsed().as_secs_f64();

    println!("=== VOLTKERNEL NATIVE BENCHMARK (v{}) ===", KERNEL_VERSION);
    println!(
        "  Newton-Raphson AC Load Flow : {:8.0} solves/s ({:6.2} us/solve)",
        n_runs as f64 / dt_lf,
        (dt_lf / n_runs as f64) * 1e6
    );
    println!(
        "  IEC 60909 Sequence Z_bus    : {:8.0} solves/s ({:6.2} us/solve)",
        n_runs as f64 / dt_sc,
        (dt_sc / n_runs as f64) * 1e6
    );
    println!(
        "  TCC Selectivity Matrix      : {:8.0} sweeps/s ({:6.2} us/sweep)",
        n_runs as f64 / dt_sel,
        (dt_sel / n_runs as f64) * 1e6
    );
    println!(
        "  Full 7-Study Suite          : {:8.0} suites/s ({:6.2} us/suite)",
        n_full as f64 / dt_full,
        (dt_full / n_full as f64) * 1e6
    );
    println!("  Checksum (anti-DCE)         : {:.4}", checksum);
    Ok(())
}

fn cmd_verify_invariants() -> Result<(), String> {
    let mut seed: u64 = 0x564F_4C54_2026_1202;
    let mut next_f64 = || -> f64 {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((seed >> 11) as f64) / ((1u64 << 53) as f64)
    };

    let presets = list_preset_ids();
    let trials = 1000usize;
    let mut max_p_err_kw = 0.0f64;
    let mut max_nr_mismatch = 0.0f64;
    let mut max_ik2_ratio_err = 0.0f64;

    for t in 0..trials {
        let pid = presets[t % presets.len()];
        let load_scale = 0.35 + next_f64() * 1.15;
        let tap = 0.95 + next_f64() * 0.10;
        let cap_steps = (next_f64() * 7.0) as u32;
        let det = [0.0, 7.0, 14.0][(t / 3) % 3];
        let ats = if t % 7 == 0 { "GENSET" } else { "UTILITY" };

        let ov = StudyOverrides {
            preset_id: Some(pid.into()),
            ats_mode: Some(ats.into()),
            load_scale: Some(load_scale),
            tx_tap_pu: Some(tap),
            cap_steps_active: Some(cap_steps),
            cap_detuning_pct: Some(det),
            ..Default::default()
        };
        let rep = run_full_study(load_preset(pid), &ov)?;
        if !rep.load_flow.converged {
            return Err(format!("Trial {} ({}, ats={}) failed NR convergence", t, pid, ats));
        }
        max_nr_mismatch = max_nr_mismatch.max(rep.load_flow.max_mismatch_pu);

        let p_err = (rep.load_flow.total_gen_kw
            - (rep.load_flow.total_load_kw + rep.load_flow.total_loss_kw))
            .abs();
        max_p_err_kw = max_p_err_kw.max(p_err);
        if p_err > 1e-2 {
            return Err(format!("Trial {} P conservation error {:.6} kW", t, p_err));
        }

        if ats == "UTILITY" {
            for sc in &rep.short_circuit {
                if sc.energized {
                    let err = (sc.ik2_ka / sc.ik3_max_ka - 3.0f64.sqrt() / 2.0).abs();
                    max_ik2_ratio_err = max_ik2_ratio_err.max(err);
                    if err > 1e-5 {
                        return Err(format!("Trial {} Ik2/Ik3 mismatch {}", t, err));
                    }
                }
            }
        }
    }

    // Monotonicity check: Rf increases => fault current strictly decreases
    let net = load_preset("industrial-plant-1600");
    let f0 = inject_fault(&net, "BUS_MCC_CHILLER", FaultType::ThreePhase, 0.0)?;
    let f1 = inject_fault(&net, "BUS_MCC_CHILLER", FaultType::ThreePhase, 0.05)?;
    let f2 = inject_fault(&net, "BUS_MCC_CHILLER", FaultType::ThreePhase, 0.25)?;
    if !(f0.i_fault_ka > f1.i_fault_ka && f1.i_fault_ka > f2.i_fault_ka) {
        return Err("Fault impedance monotonicity violated".into());
    }

    // Monotonicity check: Motor start voltage dip DOL > SoftStarter > StarDelta > VFD
    let m_dol = solve_motor_starting(&net, "LD_CHILLER", Some(MotorStartMethod::Dol))?;
    let m_soft = solve_motor_starting(&net, "LD_CHILLER", Some(MotorStartMethod::SoftStarter))?;
    let m_yd = solve_motor_starting(&net, "LD_CHILLER", Some(MotorStartMethod::StarDelta))?;
    let m_vfd = solve_motor_starting(&net, "LD_CHILLER", Some(MotorStartMethod::Vfd))?;
    if !(m_dol.v_dip_terminal_pct > m_soft.v_dip_terminal_pct
        && m_soft.v_dip_terminal_pct > m_yd.v_dip_terminal_pct
        && m_yd.v_dip_terminal_pct > m_vfd.v_dip_terminal_pct)
    {
        return Err(format!(
            "Motor start dip ordering violated: DOL={:.2}% SOFT={:.2}% YD={:.2}% VFD={:.2}%",
            m_dol.v_dip_terminal_pct,
            m_soft.v_dip_terminal_pct,
            m_yd.v_dip_terminal_pct,
            m_vfd.v_dip_terminal_pct
        ));
    }

    println!("INVARIANT VERIFICATION: {}/{} TRIALS PASS", trials, trials);
    println!("  Max NR Mismatch     : {:.3e} p.u. (< 1e-10)", max_nr_mismatch);
    println!("  Max P Balance Error : {:.3e} kW", max_p_err_kw);
    println!("  Max Ik2/Ik3 Error   : {:.3e}", max_ik2_ratio_err);
    println!(
        "  Fault Rf Monotonic  : {:.2} kA (0R) > {:.2} kA (0.05R) > {:.2} kA (0.25R) PASS",
        f0.i_fault_ka, f1.i_fault_ka, f2.i_fault_ka
    );
    println!(
        "  Motor Dip Monotonic : DOL {:.2}% > SOFT {:.2}% > Y-D {:.2}% > VFD {:.2}% PASS",
        m_dol.v_dip_terminal_pct,
        m_soft.v_dip_terminal_pct,
        m_yd.v_dip_terminal_pct,
        m_vfd.v_dip_terminal_pct
    );
    Ok(())
}

fn render_markdown_dossier(r: &StudyReport, elapsed_us: u128) -> String {
    let mut md = String::with_capacity(8192);
    let _ = writeln!(md, "# VoltKernel Engineering Study Dossier — {}", r.network.title);
    let _ = writeln!(
        md,
        "\n- **Kernel**: `volt-core v{}` (`#![forbid(unsafe_code)]`, 0 external deps, solved in `{} us`)",
        r.kernel_version, elapsed_us
    );
    let _ = writeln!(md, "- **Standards**: `{}` | **Frequency**: `{:.0} Hz`", r.network.standard, r.network.frequency_hz);
    let _ = writeln!(
        md,
        "- **Newton-Raphson Load Flow**: `{} iterations`, max mismatch `{:.3e} p.u.`, Total Load `{:.2} kW`, Losses `{:.2} kW`, Plant PF `{:.4}`",
        r.load_flow.iterations,
        r.load_flow.max_mismatch_pu,
        r.load_flow.total_load_kw,
        r.load_flow.total_loss_kw,
        r.load_flow.plant_pf
    );

    let _ = writeln!(md, "\n## 1. Bus Voltage & IEC 60909 Short-Circuit Summary\n");
    let _ = writeln!(md, "| Bus | Vnom (kV) | V (p.u.) | Drop (%) | Ik3 max (kA) | Ik2 (kA) | Ik1 (kA) | ip (kA) | R/X | PPE Cat | E (cal/cm²) |");
    let _ = writeln!(md, "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|");
    for b in &r.load_flow.buses {
        let sc = r.short_circuit.iter().find(|s| s.bus_id == b.bus_id);
        let af = r.arc_flash.iter().find(|a| a.bus_id == b.bus_id);
        let _ = writeln!(
            md,
            "| {} | {:.2} | {:.4} | {:.2}% | {:.2} | {:.2} | {:.2} | {:.2} | {:.3} | CAT {} | {:.2} |",
            b.bus_name,
            b.nominal_kv,
            b.v_pu,
            b.v_drop_pct,
            sc.map(|x| x.ik3_max_ka).unwrap_or(0.0),
            sc.map(|x| x.ik2_ka).unwrap_or(0.0),
            sc.map(|x| x.ik1_ka).unwrap_or(0.0),
            sc.map(|x| x.ip_ka).unwrap_or(0.0),
            sc.map(|x| x.r_over_x).unwrap_or(0.0),
            af.map(|x| x.ppe_category).unwrap_or(0),
            af.map(|x| x.incident_energy_cal_cm2).unwrap_or(0.0),
        );
    }

    let _ = writeln!(md, "\n## 2. PUIL 2020 Feeder Loading & Losses\n");
    let _ = writeln!(md, "| Branch | Type | P (kW) | I (A) | Iz / Ir (A) | Loading (%) | Loss (kW) | Min PE (mm²) | Status |");
    let _ = writeln!(md, "|---|---|---:|---:|---:|---:|---:|---:|---|");
    for br in &r.load_flow.branches {
        let _ = writeln!(
            md,
            "| {} | {} | {:.1} | {:.1} | {:.1} | {:.1}% | {:.2} | {:.0} | {} |",
            br.name,
            br.kind,
            br.p_from_kw,
            br.current_a,
            br.rated_a,
            br.loading_pct,
            br.p_loss_kw,
            br.min_pe_mm2,
            if br.cable_compliant { "PASS" } else { "OVERLOAD" }
        );
    }

    let _ = writeln!(md, "\n## 3. Protection Coordination (TCC Selectivity Matrix)\n");
    let _ = writeln!(md, "| Downstream | Upstream | Ik3 (kA) | Margin (ms) | Status | Detail |");
    let _ = writeln!(md, "|---|---|---:|---:|---|---|");
    for s in &r.selectivity {
        let _ = writeln!(
            md,
            "| {} | {} | {:.2} | {:+.0} | `{}` | {} |",
            s.downstream_name, s.upstream_name, s.ik3_max_ka, s.grading_margin_ms, s.status, s.note
        );
    }

    let _ = writeln!(md, "\n## 4. Motor Starting Voltage Dip & IEEE 519 Harmonics\n");
    for m in &r.motor_starts {
        let _ = writeln!(
            md,
            "- **{}** (`{}`): Terminal Dip `{:.2}%` (`V_start={:.3} p.u.`), Main Bus Dip `{:.2}%`, Starting Torque `{:.1}%` -> `{}`",
            m.motor_name,
            m.start_method,
            m.v_dip_terminal_pct,
            m.v_start_terminal_pu,
            m.v_dip_main_bus_pct,
            m.torque_ratio_pct,
            if m.compliant { "PASS" } else { "FAIL" }
        );
    }
    for h in &r.harmonics {
        let _ = writeln!(
            md,
            "- **Harmonics @ {}**: `THD_V = {:.2}%` (limit `{:.1}%`), `TDD_I = {:.2}%`, `h_r = {:.2}` (`{:.0} Hz`, `p={:.0}%`) -> {}",
            h.bus_name, h.thd_v_pct, h.ieee519_limit_thdv_pct, h.tdd_i_pct, h.parallel_resonance_order, h.parallel_resonance_hz, h.detuning_pct, h.note
        );
    }

    let _ = writeln!(md, "\n## 5. Switchroom 3D Equipment & Cable Tray Z-Zone Checks\n");
    for c in &r.switchroom_checks {
        let _ = writeln!(md, "- `[{}]` **{}**: {}", if c.passed { "PASS" } else { "FAIL" }, c.code, c.detail);
    }

    md
}
