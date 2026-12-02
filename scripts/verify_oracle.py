"""
Independent Python Numerical Verification Oracle for VoltKernel.
Cross-verifies VoltKernel's Rust outputs against first-principles IEC 60909-0:2016,
PUIL 2020 / IEC 60364, IEC 60255-151, IEEE 519, and independent KCL/KVL AC nodal
power-flow residuals using pure Python stdlib (cmath/math).
"""

import cmath
import json
import math
import sys
from pathlib import Path


def assert_close(name: str, got: float, expected: float, rel_tol: float = 1e-3, abs_tol: float = 1e-4):
    err = abs(got - expected)
    denom = max(abs(expected), 1e-12)
    rel = err / denom
    ok = (err <= abs_tol) or (rel <= rel_tol)
    status = "PASS" if ok else "FAIL"
    print(f"  [{status}] {name:42s} got={got:12.6f}  oracle={expected:12.6f}  rel={rel:.2e}")
    if not ok:
        raise AssertionError(f"Oracle mismatch on {name}: got={got}, expected={expected}, rel={rel}")


def verify_study_report(report_path: Path):
    data = json.loads(report_path.read_text(encoding="utf-8"))
    net = data["network"]
    lf = data["load_flow"]
    sc_map = {s["bus_id"]: s for s in data["short_circuit"]}
    lf_bus_map = {b["bus_id"]: b for b in lf["buses"]}

    print(f"=== INDEPENDENT PYTHON ORACLE AUDIT: {data['preset_id']} ===")

    # 1. Verify Newton-Raphson convergence & global active power conservation
    assert lf["converged"] is True, "Load flow must converge"
    assert lf["max_mismatch_pu"] < 1e-10, f"Mismatch too high: {lf['max_mismatch_pu']}"
    p_balance = abs(lf["total_gen_kw"] - (lf["total_load_kw"] + lf["total_loss_kw"]))
    assert_close("Active Power Conservation (kW)", lf["total_gen_kw"], lf["total_load_kw"] + lf["total_loss_kw"], rel_tol=1e-5, abs_tol=1e-3)

    # 2. Independent IEC 60909-0 calculation for MV Bus & Main LV Bus (1600 kVA Dyn11)
    if data["preset_id"] == "industrial-plant-1600":
        s_base = 10.0  # MVA
        # Utility 20kV, 250 MVA, X/R = 8.0, c_max_mv = 1.10
        c_mv = 1.10
        z_q_mag = c_mv * (s_base / 250.0)
        rx_q = 1.0 / 8.0
        x_q = z_q_mag / math.sqrt(1.0 + rx_q * rx_q)
        r_q = x_q * rx_q
        z_q_pu = complex(r_q, x_q)
        i_base_mv = s_base / (math.sqrt(3.0) * 20.0)
        ik3_mv_oracle = (c_mv / abs(z_q_pu)) * i_base_mv
        assert_close("IEC 60909 MV Bus Ik3_max (kA)", sc_map["BUS_MV"]["ik3_max_ka"], ik3_mv_oracle, rel_tol=1e-5)

        # Transformer 1600 kVA, 20/0.4kV, uk=6.0%, Pcu=14.5 kW, Dyn11, c_max_lv = 1.05
        c_lv = 1.05
        z_tx_own = 0.06
        r_tx_own = 14.5 / 1600.0
        x_tx_own = math.sqrt(z_tx_own**2 - r_tx_own**2)
        kt = 0.95 * c_lv / (1.0 + 0.6 * x_tx_own)
        scale = (s_base * 1000.0) / 1600.0
        z_tx_pu = complex(r_tx_own * scale, x_tx_own * scale) * kt

        z1_lv_pu = z_q_pu + z_tx_pu
        i_base_lv = s_base / (math.sqrt(3.0) * 0.4)
        ik3_lv_oracle = (c_lv / abs(z1_lv_pu)) * i_base_lv
        ik2_lv_oracle = (math.sqrt(3.0) / 2.0) * ik3_lv_oracle

        # Zero sequence at LV side of Dyn11: isolated from HV, grounded star Z0 = 0.95 * Z_tx_pu
        z0_lv_pu = z_tx_pu * 0.95
        ik1_lv_oracle = (3.0 * c_lv / abs(2.0 * z1_lv_pu + z0_lv_pu)) * i_base_lv

        rx_lv = z1_lv_pu.real / z1_lv_pu.imag
        kappa_lv = 1.02 + 0.98 * math.exp(-3.0 * rx_lv)
        ip_lv_oracle = kappa_lv * math.sqrt(2.0) * ik3_lv_oracle

        assert_close("IEC 60909 LVMDP Ik3_max (kA)", sc_map["BUS_LVMDP"]["ik3_max_ka"], ik3_lv_oracle, rel_tol=1e-5)
        assert_close("IEC 60909 LVMDP Ik2 (kA)", sc_map["BUS_LVMDP"]["ik2_ka"], ik2_lv_oracle, rel_tol=1e-5)
        assert_close("IEC 60909 LVMDP Ik1 SLG Dyn11 (kA)", sc_map["BUS_LVMDP"]["ik1_ka"], ik1_lv_oracle, rel_tol=1e-5)
        assert_close("IEC 60909 LVMDP kappa", sc_map["BUS_LVMDP"]["kappa"], kappa_lv, rel_tol=1e-5)
        assert_close("IEC 60909 LVMDP ip peak (kA)", sc_map["BUS_LVMDP"]["ip_ka"], ip_lv_oracle, rel_tol=1e-5)

        # 3. Independent KCL/KVL AC Nodal Power Residual Check on EVERY LV bus
        # Recompute branch flows directly from V_i, V_j phasors and verify S_calc matches P_load, Q_load!
        bus_ids = [b["id"] for b in net["buses"]]
        idx = {bid: i for i, bid in enumerate(bus_ids)}
        n = len(bus_ids)
        Y = [[0j for _ in range(n)] for _ in range(n)]

        # Stamp transformer (no KT in load flow!)
        z_tx_lf = complex(r_tx_own * scale, x_tx_own * scale)
        y_tx = 1.0 / z_tx_lf
        i0, j0 = idx["BUS_MV"], idx["BUS_LVMDP"]
        Y[i0][i0] += y_tx
        Y[j0][j0] += y_tx
        Y[i0][j0] -= y_tx
        Y[j0][i0] -= y_tx

        # Stamp cables at operating temperature
        for c in net["cables"]:
            rho = 18.1 if c["material"] == "Cu" else 29.4
            alpha = 0.00393 if c["material"] == "Cu" else 0.00403
            t_op = 90.0 if "XLPE" in c["insulation"] else 70.0
            area = c["area_mm2"]
            skin = 1.02 if area >= 150.0 else 1.00
            r1 = (rho / area) * (1.0 + alpha * (t_op - 20.0)) * skin
            x1 = 0.100 if area <= 16.0 else (0.088 if area <= 50.0 else (0.082 if area <= 150.0 else 0.078))
            km = c["length_m"] / 1000.0
            runs = c["parallel_runs"]
            z_ohm = complex(r1 * km / runs, x1 * km / runs)
            z_base = (0.4 * 0.4) / s_base
            y_c = 1.0 / (z_ohm / z_base)
            u, v = idx[c["from_bus"]], idx[c["to_bus"]]
            Y[u][u] += y_c
            Y[v][v] += y_c
            Y[u][v] -= y_c
            Y[v][u] -= y_c

        # Stamp capacitor bank (+j B_eff)
        cap = net["capacitors"][0]
        b_pu = (cap["active_kvar"] / 1000.0) / s_base
        b_eff = b_pu / (1.0 - cap["detuning_pct"] / 100.0)
        ic = idx[cap["bus_id"]]
        Y[ic][ic] += complex(0.0, b_eff)

        V = [
            cmath.rect(lf_bus_map[bid]["v_pu"], math.radians(lf_bus_map[bid]["angle_deg"]))
            for bid in bus_ids
        ]
        max_p_res = 0.0
        max_q_res = 0.0
        for bid in bus_ids:
            if bid == "BUS_MV":
                continue
            bi = idx[bid]
            i_inj = sum(Y[bi][k] * V[k] for k in range(n))
            s_inj_kw = (V[bi] * i_inj.conjugate()) * (s_base * 1000.0)
            p_exp = -lf_bus_map[bid]["p_load_kw"]
            q_exp = -lf_bus_map[bid]["q_load_kvar"]
            max_p_res = max(max_p_res, abs(s_inj_kw.real - p_exp))
            max_q_res = max(max_q_res, abs(s_inj_kw.imag - q_exp))

        assert_close("Independent KCL/KVL Max P Residual (kW)", max_p_res, 0.0, rel_tol=1e-4, abs_tol=1e-3)
        assert_close("Independent KCL/KVL Max Q Residual (kVAR)", max_q_res, 0.0, rel_tol=1e-4, abs_tol=1e-3)

        # 4. Independent Cable Adiabatic I²t Check (CBL_MCC1: 2x185mm² Cu XLPE k=143)
        cbl_mcc1 = next(c for c in data["cable_damage_curves"] if c["cable_id"] == "CBL_MCC1")
        i2t_oracle = (2.0 * 143.0 * 185.0) ** 2
        assert_close("IEC 60364-4-43 Cable I2t (A2s)", cbl_mcc1["i2t_a2s"], i2t_oracle, rel_tol=1e-5)

        # 5. Independent IEEE 519 Capacitor Resonance Order h_r Check
        harm = data["harmonics"][0]
        x1_ohm = sc_map["BUS_LVMDP"]["z1_x_ohm"]
        qc_mvar = harm["active_cap_kvar"] / 1000.0
        p_det = harm["detuning_pct"] / 100.0
        xc_fund = (0.4 * 0.4) / qc_mvar
        hr_oracle = math.sqrt(xc_fund / (x1_ohm + p_det * xc_fund))
        assert_close("IEEE 519 Parallel Resonance Order h_r", harm["parallel_resonance_order"], hr_oracle, rel_tol=1e-5)

    # 6. Check all Switchroom 3D Clash checks passed
    for chk in data["switchroom_checks"]:
        assert chk["passed"] is True, f"Switchroom check failed: {chk}"
    print(f"  [PASS] Switchroom 3D & Z-Zone Checks: {len(data['switchroom_checks'])}/{len(data['switchroom_checks'])} PASS")
    print("ORACLE AUDIT COMPLETE: ALL INDEPENDENT CHECKS PASSED.\n")


if __name__ == "__main__":
    if len(sys.argv) < 2:
        print("Usage: python verify_oracle.py <study_report.json>")
        sys.exit(2)
    verify_study_report(Path(sys.argv[1]))
