use crate::complex::Complex64;
use crate::linalg::{ComplexMatrix, RealMatrix};
use crate::model::{BusKind, PowerNetwork};
use crate::puil::compute_cable_params;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone)]
pub struct BusFlowResult {
    pub bus_id: String,
    pub bus_name: String,
    pub nominal_kv: f64,
    pub v_pu: f64,
    pub v_kv: f64,
    pub angle_deg: f64,
    pub v_drop_pct: f64,
    pub p_load_kw: f64,
    pub q_load_kvar: f64,
    pub q_cap_kvar: f64,
    pub energized: bool,
    pub v_drop_compliant: bool,
}

#[derive(Debug, Clone)]
pub struct BranchFlowResult {
    pub branch_id: String,
    pub name: String,
    pub kind: String,
    pub from_bus: String,
    pub to_bus: String,
    pub p_from_kw: f64,
    pub q_from_kvar: f64,
    pub s_kva: f64,
    pub current_a: f64,
    pub rated_a: f64,
    pub loading_pct: f64,
    pub p_loss_kw: f64,
    pub q_loss_kvar: f64,
    pub v_drop_branch_pct: f64,
    pub cable_compliant: bool,
    pub min_pe_mm2: f64,
}

#[derive(Debug, Clone)]
pub struct LoadFlowResult {
    pub converged: bool,
    pub iterations: usize,
    pub max_mismatch_pu: f64,
    pub mismatch_history: Vec<f64>,
    pub active_slack_bus: String,
    pub buses: Vec<BusFlowResult>,
    pub branches: Vec<BranchFlowResult>,
    pub total_gen_kw: f64,
    pub total_gen_kvar: f64,
    pub total_load_kw: f64,
    pub total_load_kvar: f64,
    pub total_cap_kvar: f64,
    pub total_loss_kw: f64,
    pub total_loss_kvar: f64,
    pub plant_pf: f64,
    pub kvar_needed_for_pf95: f64,
}

/// Optional extra shunt admittance injected at a bus (used for locked-rotor motor starting).
#[derive(Debug, Clone)]
pub struct ExtraShunt {
    pub bus_id: String,
    pub y_pu: Complex64,
}

/// Check if a branch is closed (online and its controlling breaker, if any, is closed).
pub fn is_branch_closed(net: &PowerNetwork, branch_id: &str, branch_online: bool) -> bool {
    if !branch_online {
        return false;
    }
    for brk in &net.breakers {
        if brk.branch_id == branch_id && !brk.closed {
            return false;
        }
    }
    true
}

/// Determine energized buses via BFS from online sources (utilities and online generators).
pub fn find_energized_buses(net: &PowerNetwork) -> (HashSet<usize>, Option<usize>) {
    let n = net.buses.len();
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for tx in &net.transformers {
        if is_branch_closed(net, &tx.id, tx.online) {
            if let (Some(u), Some(v)) = (net.bus_index(&tx.from_bus), net.bus_index(&tx.to_bus)) {
                adj[u].push(v);
                adj[v].push(u);
            }
        }
    }
    for c in &net.cables {
        if is_branch_closed(net, &c.id, c.online) {
            if let (Some(u), Some(v)) = (net.bus_index(&c.from_bus), net.bus_index(&c.to_bus)) {
                adj[u].push(v);
                adj[v].push(u);
            }
        }
    }

    let mut seeds = Vec::new();
    let mut primary_slack: Option<usize> = None;
    for u in &net.utilities {
        if u.online {
            if let Some(idx) = net.bus_index(&u.bus_id) {
                seeds.push(idx);
                if primary_slack.is_none() {
                    primary_slack = Some(idx);
                }
            }
        }
    }
    for g in &net.generators {
        if g.online {
            if let Some(idx) = net.bus_index(&g.bus_id) {
                seeds.push(idx);
                if primary_slack.is_none() {
                    primary_slack = Some(idx);
                }
            }
        }
    }
    if primary_slack.is_none() {
        primary_slack = net.buses.iter().position(|b| b.kind == BusKind::Slack);
        if let Some(s) = primary_slack {
            seeds.push(s);
        }
    }

    let mut visited = HashSet::new();
    let mut q = VecDeque::new();
    for s in seeds {
        if visited.insert(s) {
            q.push_back(s);
        }
    }
    while let Some(cur) = q.pop_front() {
        for &nxt in &adj[cur] {
            if visited.insert(nxt) {
                q.push_back(nxt);
            }
        }
    }
    (visited, primary_slack)
}

/// Build nodal admittance matrix Y_bus for the energized subnetwork.
pub fn build_ybus_sub(
    net: &PowerNetwork,
    active_indices: &[usize],
    extra_shunts: &[ExtraShunt],
) -> (ComplexMatrix, HashMap<usize, usize>) {
    let m = active_indices.len();
    let mut global_to_local = HashMap::with_capacity(m);
    for (local, &global) in active_indices.iter().enumerate() {
        global_to_local.insert(global, local);
    }
    let mut ybus = ComplexMatrix::zeros(m);
    let s_base_kva = net.s_base_mva * 1000.0;

    // Transformers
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
        let z_mag_tx = tx.uk_pct / 100.0;
        let r_tx = (tx.p_cu_kw / tx.rated_kva).min(z_mag_tx * 0.9);
        let x_tx = (z_mag_tx * z_mag_tx - r_tx * r_tx).max(1e-10).sqrt();
        let scale = s_base_kva / tx.rated_kva;
        let z_pu = Complex64::new(r_tx * scale, x_tx * scale);
        let y = z_pu.inv();
        let a = tx.tap_pu.max(0.8);
        ybus.add_assign(i, i, y.scale(1.0 / (a * a)));
        ybus.add_assign(j, j, y);
        ybus.add_assign(i, j, -y.scale(1.0 / a));
        ybus.add_assign(j, i, -y.scale(1.0 / a));
    }

    // Cables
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
        let params = compute_cable_params(c, net.frequency_hz);
        let v_kv = net.buses[gj].nominal_kv;
        let z_base = (v_kv * v_kv) / net.s_base_mva;
        let z_pu = params.z1_ohm.scale(1.0 / z_base);
        let y = z_pu.inv();
        ybus.add_assign(i, i, y);
        ybus.add_assign(j, j, y);
        ybus.add_assign(i, j, -y);
        ybus.add_assign(j, i, -y);
    }

    // Active Capacitor Banks (+j B_c shunt on diagonal)
    for cap in &net.capacitors {
        let kvar = cap.active_kvar();
        if kvar <= 0.0 {
            continue;
        }
        if let Some(gi) = net.bus_index(&cap.bus_id) {
            if let Some(&i) = global_to_local.get(&gi) {
                let b_pu = (kvar / 1000.0) / net.s_base_mva;
                // Account for detuning reactor impedance shift: effective fundamental Q_eff = Q_c / (1 - p)
                let p_frac = (cap.detuning_pct / 100.0).clamp(0.0, 0.25);
                let b_eff = b_pu / (1.0 - p_frac);
                ybus.add_assign(i, i, Complex64::new(0.0, b_eff));
            }
        }
    }

    // Extra shunt admittances (e.g., locked-rotor motor starting)
    for sh in extra_shunts {
        if let Some(gi) = net.bus_index(&sh.bus_id) {
            if let Some(&i) = global_to_local.get(&gi) {
                ybus.add_assign(i, i, sh.y_pu);
            }
        }
    }

    (ybus, global_to_local)
}

/// Solve full AC Power Flow via Polar Newton-Raphson with analytical Jacobian.
pub fn solve_load_flow(net: &PowerNetwork) -> Result<LoadFlowResult, String> {
    solve_load_flow_with_shunts(net, &[], None)
}

pub fn solve_load_flow_with_shunts(
    net: &PowerNetwork,
    extra_shunts: &[ExtraShunt],
    exclude_load_id: Option<&str>,
) -> Result<LoadFlowResult, String> {
    net.validate()?;
    let (energized_set, slack_global_opt) = find_energized_buses(net);
    let slack_global = slack_global_opt.ok_or_else(|| "No active energized slack source".to_string())?;

    let mut active_indices: Vec<usize> = energized_set.iter().copied().collect();
    active_indices.sort_unstable();
    let m = active_indices.len();
    let (ybus, global_to_local) = build_ybus_sub(net, &active_indices, extra_shunts);
    let slack_local = *global_to_local
        .get(&slack_global)
        .ok_or_else(|| "Slack bus not in energized set".to_string())?;

    let s_base_kw = net.s_base_mva * 1000.0;

    // Aggregate P_spec and Q_spec (net injection = P_gen - P_load) on each active bus
    let mut p_load_bus = vec![0.0; net.buses.len()];
    let mut q_load_bus = vec![0.0; net.buses.len()];
    let mut q_cap_bus = vec![0.0; net.buses.len()];

    for ld in &net.loads {
        if Some(ld.id.as_str()) == exclude_load_id {
            continue;
        }
        if let Some(gi) = net.bus_index(&ld.bus_id) {
            let p_eff = ld.p_kw * ld.demand_factor;
            let pf_clamped = ld.pf.clamp(0.1, 1.0);
            let tan_phi = (1.0 / (pf_clamped * pf_clamped) - 1.0).max(0.0).sqrt();
            p_load_bus[gi] += p_eff;
            q_load_bus[gi] += p_eff * tan_phi;
        }
    }
    for cap in &net.capacitors {
        if let Some(gi) = net.bus_index(&cap.bus_id) {
            q_cap_bus[gi] += cap.active_kvar();
        }
    }

    let mut p_spec = vec![0.0; m];
    let mut q_spec = vec![0.0; m];
    for (local, &gi) in active_indices.iter().enumerate() {
        p_spec[local] = -p_load_bus[gi] / s_base_kw;
        q_spec[local] = -q_load_bus[gi] / s_base_kw;
    }

    // Slack voltage magnitude from active utility or 1.00 p.u. for genset
    let slack_v = net
        .utilities
        .iter()
        .find(|u| u.online && net.bus_index(&u.bus_id) == Some(slack_global))
        .map(|u| u.voltage_pu)
        .unwrap_or(1.0);

    let mut v_mag: Vec<f64> = vec![1.0; m];
    let mut delta: Vec<f64> = vec![0.0; m];
    v_mag[slack_local] = slack_v;
    delta[slack_local] = 0.0;

    // All non-slack buses in radial/industrial systems are PQ (or PV if parallel gen online)
    let non_slack: Vec<usize> = (0..m).filter(|&i| i != slack_local).collect();
    let pq_buses: Vec<usize> = non_slack.clone();
    let n_ang = non_slack.len();
    let n_mag = pq_buses.len();
    let dim = n_ang + n_mag;

    let mut converged = false;
    let mut iterations = 0usize;
    let mut max_mismatch = f64::INFINITY;
    let mut mismatch_history = Vec::new();

    for iter in 0..30 {
        // Compute P_calc and Q_calc
        let mut p_calc = vec![0.0; m];
        let mut q_calc = vec![0.0; m];
        for i in 0..m {
            let mut ps = 0.0;
            let mut qs = 0.0;
            for k in 0..m {
                let yik = ybus.get(i, k);
                let g = yik.re;
                let b = yik.im;
                let ang = delta[i] - delta[k];
                let c = ang.cos();
                let s = ang.sin();
                ps += v_mag[i] * v_mag[k] * (g * c + b * s);
                qs += v_mag[i] * v_mag[k] * (g * s - b * c);
            }
            p_calc[i] = ps;
            q_calc[i] = qs;
        }

        if dim == 0 {
            converged = true;
            max_mismatch = 0.0;
            iterations = iter;
            mismatch_history.push(0.0);
            break;
        }

        // Build mismatch vector [dP; dQ]
        let mut mis = vec![0.0; dim];
        let mut max_m = 0.0f64;
        for (idx, &i) in non_slack.iter().enumerate() {
            let dp = p_spec[i] - p_calc[i];
            mis[idx] = dp;
            max_m = max_m.max(dp.abs());
        }
        for (idx, &i) in pq_buses.iter().enumerate() {
            let dq = q_spec[i] - q_calc[i];
            mis[n_ang + idx] = dq;
            max_m = max_m.max(dq.abs());
        }
        mismatch_history.push(max_m);
        max_mismatch = max_m;
        iterations = iter;

        if max_m < 1e-10 {
            converged = true;
            break;
        }

        // Build exact analytical Jacobian J = [J1 J2; J3 J4]
        let mut jac = RealMatrix::zeros(dim);

        // J1: dP_i / ddelta_k
        for (r, &i) in non_slack.iter().enumerate() {
            for (c, &k) in non_slack.iter().enumerate() {
                if i == k {
                    let bii = ybus.get(i, i).im;
                    jac.set(r, c, -q_calc[i] - v_mag[i] * v_mag[i] * bii);
                } else {
                    let yik = ybus.get(i, k);
                    let ang = delta[i] - delta[k];
                    jac.set(r, c, v_mag[i] * v_mag[k] * (yik.re * ang.sin() - yik.im * ang.cos()));
                }
            }
        }
        // J2: dP_i / d|V_k|
        for (r, &i) in non_slack.iter().enumerate() {
            for (c, &k) in pq_buses.iter().enumerate() {
                if i == k {
                    let gii = ybus.get(i, i).re;
                    jac.set(r, n_ang + c, p_calc[i] / v_mag[i] + v_mag[i] * gii);
                } else {
                    let yik = ybus.get(i, k);
                    let ang = delta[i] - delta[k];
                    jac.set(r, n_ang + c, v_mag[i] * (yik.re * ang.cos() + yik.im * ang.sin()));
                }
            }
        }
        // J3: dQ_i / ddelta_k
        for (r, &i) in pq_buses.iter().enumerate() {
            for (c, &k) in non_slack.iter().enumerate() {
                if i == k {
                    let gii = ybus.get(i, i).re;
                    jac.set(n_ang + r, c, p_calc[i] - v_mag[i] * v_mag[i] * gii);
                } else {
                    let yik = ybus.get(i, k);
                    let ang = delta[i] - delta[k];
                    jac.set(n_ang + r, c, -v_mag[i] * v_mag[k] * (yik.re * ang.cos() + yik.im * ang.sin()));
                }
            }
        }
        // J4: dQ_i / d|V_k|
        for (r, &i) in pq_buses.iter().enumerate() {
            for (c, &k) in pq_buses.iter().enumerate() {
                if i == k {
                    let bii = ybus.get(i, i).im;
                    jac.set(n_ang + r, n_ang + c, q_calc[i] / v_mag[i] - v_mag[i] * bii);
                } else {
                    let yik = ybus.get(i, k);
                    let ang = delta[i] - delta[k];
                    jac.set(n_ang + r, n_ang + c, v_mag[i] * (yik.re * ang.sin() - yik.im * ang.cos()));
                }
            }
        }

        let dx = jac.solve(&mis)?;
        for (idx, &i) in non_slack.iter().enumerate() {
            delta[i] += dx[idx].clamp(-0.5, 0.5);
        }
        for (idx, &i) in pq_buses.iter().enumerate() {
            v_mag[i] = (v_mag[i] + dx[n_ang + idx].clamp(-0.25, 0.25)).clamp(0.25, 1.30);
        }
    }

    // Build complex voltage array for all global buses
    let mut v_complex = vec![Complex64::ZERO; net.buses.len()];
    for (local, &gi) in active_indices.iter().enumerate() {
        v_complex[gi] = Complex64::from_polar(v_mag[local], delta[local]);
    }

    // Slack bus generated power S_slack = V_s * conj(sum_k Y_sk * V_k)
    let mut i_slack = Complex64::ZERO;
    for k in 0..m {
        let vk = Complex64::from_polar(v_mag[k], delta[k]);
        i_slack += ybus.get(slack_local, k) * vk;
    }
    let s_slack_pu = v_complex[slack_global] * i_slack.conj();
    let total_gen_kw = s_slack_pu.re * s_base_kw + p_load_bus[slack_global];
    let total_gen_kvar = s_slack_pu.im * s_base_kw + q_load_bus[slack_global];

    // Bus results
    let mut bus_results = Vec::with_capacity(net.buses.len());
    let mut total_load_kw = 0.0;
    let mut total_load_kvar = 0.0;
    let mut total_cap_kvar = 0.0;
    for (gi, bus) in net.buses.iter().enumerate() {
        let energized = energized_set.contains(&gi);
        let (vp, ang) = if energized {
            (v_complex[gi].abs(), v_complex[gi].arg_deg())
        } else {
            (0.0, 0.0)
        };
        let v_drop_pct = if energized {
            ((slack_v - vp) / slack_v * 100.0).max(0.0)
        } else {
            100.0
        };
        if energized {
            total_load_kw += p_load_bus[gi];
            total_load_kvar += q_load_bus[gi];
            total_cap_kvar += q_cap_bus[gi] * vp * vp;
        }
        bus_results.push(BusFlowResult {
            bus_id: bus.id.clone(),
            bus_name: bus.name.clone(),
            nominal_kv: bus.nominal_kv,
            v_pu: vp,
            v_kv: vp * bus.nominal_kv,
            angle_deg: ang,
            v_drop_pct,
            p_load_kw: p_load_bus[gi],
            q_load_kvar: q_load_bus[gi],
            q_cap_kvar: if energized { q_cap_bus[gi] * vp * vp } else { 0.0 },
            energized,
            v_drop_compliant: energized && v_drop_pct <= bus.max_vdrop_pct + 1e-6,
        });
    }

    // Branch results (Transformers + Cables)
    let mut branches = Vec::new();
    let mut total_loss_kw = 0.0;
    let mut total_loss_kvar = 0.0;

    for tx in &net.transformers {
        let closed = is_branch_closed(net, &tx.id, tx.online);
        let (Some(gi), Some(gj)) = (net.bus_index(&tx.from_bus), net.bus_index(&tx.to_bus)) else {
            continue;
        };
        if !closed || !energized_set.contains(&gi) || !energized_set.contains(&gj) {
            branches.push(BranchFlowResult {
                branch_id: tx.id.clone(),
                name: tx.name.clone(),
                kind: "TRANSFORMER".into(),
                from_bus: tx.from_bus.clone(),
                to_bus: tx.to_bus.clone(),
                p_from_kw: 0.0,
                q_from_kvar: 0.0,
                s_kva: 0.0,
                current_a: 0.0,
                rated_a: tx.rated_kva / (3.0f64.sqrt() * tx.lv_kv),
                loading_pct: 0.0,
                p_loss_kw: 0.0,
                q_loss_kvar: 0.0,
                v_drop_branch_pct: 0.0,
                cable_compliant: true,
                min_pe_mm2: 0.0,
            });
            continue;
        }
        let z_mag_tx = tx.uk_pct / 100.0;
        let r_tx = (tx.p_cu_kw / tx.rated_kva).min(z_mag_tx * 0.9);
        let x_tx = (z_mag_tx * z_mag_tx - r_tx * r_tx).max(1e-10).sqrt();
        let scale = s_base_kw / tx.rated_kva;
        let z_pu = Complex64::new(r_tx * scale, x_tx * scale);
        let y = z_pu.inv();
        let a = tx.tap_pu.max(0.8);
        let vi = v_complex[gi];
        let vj = v_complex[gj];
        let i_ij = y.scale(1.0 / (a * a)) * vi - y.scale(1.0 / a) * vj;
        let i_ji = y * vj - y.scale(1.0 / a) * vi;
        let s_ij = vi * i_ij.conj();
        let s_ji = vj * i_ji.conj();
        let loss = s_ij + s_ji;
        let p_from_kw = s_ij.re * s_base_kw;
        let q_from_kvar = s_ij.im * s_base_kw;
        let s_kva = s_ij.abs() * s_base_kw;
        let i_base_lv_a = s_base_kw / (3.0f64.sqrt() * tx.lv_kv);
        let current_lv_a = i_ji.abs() * i_base_lv_a;
        let rated_lv_a = tx.rated_kva / (3.0f64.sqrt() * tx.lv_kv);
        let loading_pct = (s_kva / tx.rated_kva) * 100.0;
        let p_loss_kw = loss.re * s_base_kw;
        let q_loss_kvar = loss.im * s_base_kw;
        total_loss_kw += p_loss_kw;
        total_loss_kvar += q_loss_kvar;

        branches.push(BranchFlowResult {
            branch_id: tx.id.clone(),
            name: tx.name.clone(),
            kind: "TRANSFORMER".into(),
            from_bus: tx.from_bus.clone(),
            to_bus: tx.to_bus.clone(),
            p_from_kw,
            q_from_kvar,
            s_kva,
            current_a: current_lv_a,
            rated_a: rated_lv_a,
            loading_pct,
            p_loss_kw,
            q_loss_kvar,
            v_drop_branch_pct: (vi.abs() - vj.abs()) * 100.0,
            cable_compliant: loading_pct <= 100.0,
            min_pe_mm2: 0.0,
        });
    }

    for c in &net.cables {
        let params = compute_cable_params(c, net.frequency_hz);
        let closed = is_branch_closed(net, &c.id, c.online);
        let (Some(gi), Some(gj)) = (net.bus_index(&c.from_bus), net.bus_index(&c.to_bus)) else {
            continue;
        };
        if !closed || !energized_set.contains(&gi) || !energized_set.contains(&gj) {
            branches.push(BranchFlowResult {
                branch_id: c.id.clone(),
                name: c.name.clone(),
                kind: "CABLE".into(),
                from_bus: c.from_bus.clone(),
                to_bus: c.to_bus.clone(),
                p_from_kw: 0.0,
                q_from_kvar: 0.0,
                s_kva: 0.0,
                current_a: 0.0,
                rated_a: params.derated_ampacity_a,
                loading_pct: 0.0,
                p_loss_kw: 0.0,
                q_loss_kvar: 0.0,
                v_drop_branch_pct: 0.0,
                cable_compliant: true,
                min_pe_mm2: params.min_pe_mm2,
            });
            continue;
        }
        let v_kv = net.buses[gj].nominal_kv;
        let z_base = (v_kv * v_kv) / net.s_base_mva;
        let z_pu = params.z1_ohm.scale(1.0 / z_base);
        let y = z_pu.inv();
        let vi = v_complex[gi];
        let vj = v_complex[gj];
        let i_ij = (vi - vj) * y;
        let s_ij = vi * i_ij.conj();
        let loss = (vi - vj) * i_ij.conj();
        let i_base_a = s_base_kw / (3.0f64.sqrt() * v_kv);
        let current_a = i_ij.abs() * i_base_a;
        let loading_pct = (current_a / params.derated_ampacity_a.max(1e-6)) * 100.0;
        let p_loss_kw = loss.re * s_base_kw;
        let q_loss_kvar = loss.im * s_base_kw;
        total_loss_kw += p_loss_kw;
        total_loss_kvar += q_loss_kvar;

        branches.push(BranchFlowResult {
            branch_id: c.id.clone(),
            name: c.name.clone(),
            kind: "CABLE".into(),
            from_bus: c.from_bus.clone(),
            to_bus: c.to_bus.clone(),
            p_from_kw: s_ij.re * s_base_kw,
            q_from_kvar: s_ij.im * s_base_kw,
            s_kva: s_ij.abs() * s_base_kw,
            current_a,
            rated_a: params.derated_ampacity_a,
            loading_pct,
            p_loss_kw,
            q_loss_kvar,
            v_drop_branch_pct: (vi.abs() - vj.abs()) * 100.0,
            cable_compliant: current_a <= params.derated_ampacity_a,
            min_pe_mm2: params.min_pe_mm2,
        });
    }

    let s_gen_kva = total_gen_kw.hypot(total_gen_kvar);
    let plant_pf = if s_gen_kva > 1e-6 {
        (total_gen_kw / s_gen_kva).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let target_tan = (1.0f64 / (0.95 * 0.95) - 1.0).sqrt();
    let kvar_needed_for_pf95 = (total_gen_kvar - total_gen_kw * target_tan).max(0.0);

    Ok(LoadFlowResult {
        converged,
        iterations,
        max_mismatch_pu: max_mismatch,
        mismatch_history,
        active_slack_bus: net.buses[slack_global].id.clone(),
        buses: bus_results,
        branches,
        total_gen_kw,
        total_gen_kvar,
        total_load_kw,
        total_load_kvar,
        total_cap_kvar,
        total_loss_kw,
        total_loss_kvar,
        plant_pf,
        kvar_needed_for_pf95,
    })
}
