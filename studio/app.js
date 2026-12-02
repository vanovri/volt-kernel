import { SldCanvas } from "./sld_canvas.js";
import { TccCanvas } from "./tcc_canvas.js";
import { Switchroom3D } from "./switchroom3d.js";

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");
const STD_AREAS = [10, 16, 25, 35, 50, 70, 95, 120, 150, 185, 240, 300, 400];

class VoltWasmBridge {
  constructor() {
    this.exports = null;
    this.ready = false;
  }

  async init(wasmUrl) {
    const res = await fetch(wasmUrl);
    if (!res.ok) throw new Error(`HTTP ${res.status} fetching ${wasmUrl}`);
    const bytes = await res.arrayBuffer();
    const mod = await WebAssembly.instantiate(bytes, {});
    this.exports = mod.instance.exports;
    this.ready = true;
  }

  _writeBytes(str) {
    const bytes = encoder.encode(str);
    const ptr = this.exports.vk_alloc(bytes.length);
    new Uint8Array(this.exports.memory.buffer).set(bytes, ptr);
    return { ptr, len: bytes.length };
  }

  _callOne(fnName, payloadStr) {
    const a = this._writeBytes(payloadStr);
    const outPtr = this.exports[fnName](a.ptr, a.len);
    const outLen = this.exports.vk_last_len();
    this.exports.vk_dealloc(a.ptr, a.len);
    return decoder.decode(new Uint8Array(this.exports.memory.buffer, outPtr, outLen));
  }

  _callTwo(fnName, strA, strB) {
    const a = this._writeBytes(strA);
    const b = this._writeBytes(strB);
    const outPtr = this.exports[fnName](a.ptr, a.len, b.ptr, b.len);
    const outLen = this.exports.vk_last_len();
    this.exports.vk_dealloc(a.ptr, a.len);
    this.exports.vk_dealloc(b.ptr, b.len);
    return decoder.decode(new Uint8Array(this.exports.memory.buffer, outPtr, outLen));
  }

  runStudy(overridesObj, customNetwork = null) {
    const t0 = performance.now();
    const raw = customNetwork
      ? this._callTwo("vk_run_custom_study", JSON.stringify(customNetwork), JSON.stringify(overridesObj))
      : this._callOne("vk_run_study", JSON.stringify(overridesObj));
    const ms = performance.now() - t0;
    return { report: JSON.parse(raw), solveMs: ms };
  }

  exportDxf(overridesObj, customNetwork = null) {
    return customNetwork
      ? this._callTwo("vk_export_custom_dxf", JSON.stringify(customNetwork), JSON.stringify(overridesObj))
      : this._callOne("vk_export_dxf", JSON.stringify(overridesObj));
  }
}

const state = {
  preset_id: "industrial-plant-1600",
  customNetwork: null, // When non-null, Rust solves this custom topology directly!
  customCounter: 5,
  ats_mode: "UTILITY",
  cap_steps_active: 4,
  cap_detuning_pct: 7.0,
  load_scale: 1.0,
  tx_tap_pu: 1.0,
  selectedBusId: "BUS_MCC_CHILLER",
  selectedBreakerId: "BRK_MCC1",
  breakerSettings: {},
  openBreakers: new Set(),
  motor_load_id: "LD_CHILLER",
  motor_start_method: "STAR_DELTA",
  faultActive: false,
  fault_type: "3PH",
  fault_rf_ohm: 0.0,
  lastReport: null,
  lastSolveMs: 0,
};

const wasm = new VoltWasmBridge();
let sldView, tccView, room3dView;

function ensureCustomNetwork() {
  if (!state.customNetwork && state.lastReport) {
    state.customNetwork = structuredClone(state.lastReport.network);
  }
  return state.customNetwork;
}

function layoutFeedersCleanly(net) {
  const subBuses = net.buses.filter((b) => b.nominal_kv <= 1.0 && b.id !== "BUS_LVMDP");
  const n = Math.max(subBuses.length, 1);
  const padRoom = 500;
  const usableRoomW = Math.max(net.switchroom.length_mm - padRoom * 2, 4000);
  const gap = 350;
  const cabW = Math.min(1600, Math.floor((usableRoomW - gap * (n - 1)) / n));

  subBuses.forEach((b, idx) => {
    b.sld_x = n === 1 ? 500 : 120 + (idx / (n - 1)) * 760;
    b.sld_y = 470;
    b.width_mm = Math.max(700, cabW);
    b.room_x_mm = padRoom + idx * (cabW + gap);
    b.room_y_mm = 4100;
  });
}

function buildRequest() {
  const req = {
    preset_id: state.preset_id,
    ats_mode: state.ats_mode,
    cap_steps_active: state.cap_steps_active,
    cap_detuning_pct: state.cap_detuning_pct,
    load_scale: state.load_scale,
    tx_tap_pu: state.tx_tap_pu,
    motor_load_id: state.motor_load_id,
    motor_start_method: state.motor_start_method,
  };
  if (state.openBreakers.size > 0) {
    req.open_breakers = Array.from(state.openBreakers).join(",");
  }
  const ov = state.breakerSettings[state.selectedBreakerId];
  if (ov) {
    req.breaker_id = state.selectedBreakerId;
    if (ov.ir_mult !== undefined) req.ir_mult = ov.ir_mult;
    if (ov.tr_s !== undefined) req.tr_s = ov.tr_s;
    if (ov.isd_mult !== undefined) req.isd_mult = ov.isd_mult;
    if (ov.tsd_s !== undefined) req.tsd_s = ov.tsd_s;
    if (ov.ii_mult !== undefined) req.ii_mult = ov.ii_mult;
    if (ov.tms !== undefined) req.tms = ov.tms;
  }
  if (state.faultActive) {
    req.fault_bus_id = state.selectedBusId;
    req.fault_type = state.fault_type;
    req.fault_rf_ohm = state.fault_rf_ohm;
  }
  return req;
}

function solveAndRender() {
  if (!wasm.ready) return;
  const { report, solveMs } = wasm.runStudy(buildRequest(), state.customNetwork);
  if (report.error) {
    document.getElementById("wasmStatus").textContent = `ERR: ${report.error}`;
    return;
  }
  state.lastReport = report;
  state.lastSolveMs = solveMs;

  sldView.setData(report, state.selectedBusId);
  tccView.setData(report, state.selectedBreakerId, state.selectedBusId);
  room3dView.setData(report, state.selectedBusId);

  renderTelemetry(report, solveMs);
  renderFaultStrip(report);
  renderBreakerControls(report);
  renderTopologyEditor(report);
  renderTables(report);
}

function renderTelemetry(r, solveMs) {
  const lf = r.load_flow;
  const selPass = r.selectivity.filter((s) => s.status === "PASS_TOTAL").length;
  const selTotal = r.selectivity.length;
  const maxIk3 = Math.max(...r.short_circuit.map((s) => s.ik3_max_ka));
  const maxE = Math.max(...r.arc_flash.map((a) => a.incident_energy_cal_cm2));
  const maxPpe = Math.max(...r.arc_flash.map((a) => a.ppe_category));
  const harm = r.harmonics[0];
  const modeTag = state.customNetwork ? "CUSTOM" : "PRESET";

  document.getElementById("wasmStatus").textContent =
    `RUST WASM v${r.kernel_version} [${modeTag}] · ${(solveMs * 1000).toFixed(0)} µs · NR ${lf.iterations} iters`;

  document.getElementById("tLoadVal").textContent = `${lf.total_load_kw.toFixed(1)} kW`;
  document.getElementById("tLoadMeta").textContent =
    `Loss ${lf.total_loss_kw.toFixed(2)} kW · Slack ${lf.active_slack_bus}`;

  const pfEl = document.getElementById("tPfVal");
  pfEl.textContent = lf.plant_pf.toFixed(3);
  pfEl.style.color = lf.plant_pf >= 0.95 ? "var(--ok)" : "var(--warn)";
  document.getElementById("tPfMeta").textContent =
    lf.kvar_needed_for_pf95 > 1
      ? `Need +${lf.kvar_needed_for_pf95.toFixed(0)} kVAR for 0.95`
      : `PLN 0.95 PF OK (${lf.total_cap_kvar.toFixed(0)} kVAR ON)`;

  document.getElementById("tScVal").textContent = `${maxIk3.toFixed(2)} kA`;
  const lvSc = r.short_circuit.find((s) => s.bus_id === "BUS_LVMDP");
  document.getElementById("tScMeta").textContent = lvSc
    ? `LVMDP ip ${lvSc.ip_ka.toFixed(1)} kA · Ik1 ${lvSc.ik1_ka.toFixed(1)} kA`
    : "IEC 60909-0";

  const selEl = document.getElementById("tSelVal");
  selEl.textContent = `${selPass} / ${selTotal} PASS`;
  selEl.style.color = selPass === selTotal ? "var(--ok)" : "var(--fault)";
  document.getElementById("tSelMeta").textContent =
    selPass === selTotal ? "Full LV+MV Discrimination" : "Miscoordination Detected!";

  const afEl = document.getElementById("tAfVal");
  afEl.textContent = `${maxE.toFixed(2)} cal/cm²`;
  afEl.style.color = maxPpe >= 3 ? "var(--fault)" : (maxPpe >= 1 ? "var(--warn)" : "var(--ok)");
  document.getElementById("tAfMeta").textContent = `Peak NFPA 70E CAT ${maxPpe}`;

  const hEl = document.getElementById("tHarmVal");
  hEl.textContent = harm ? `${harm.thd_v_pct.toFixed(2)}% THD` : "0.00%";
  hEl.style.color = harm && !harm.compliant ? "var(--fault)" : "var(--ok)";
  document.getElementById("tHarmMeta").textContent = harm
    ? `h_r=${harm.parallel_resonance_order.toFixed(2)} (${harm.parallel_resonance_hz.toFixed(0)} Hz)`
    : "IEEE 519";
}

function renderFaultStrip(r) {
  const strip = document.getElementById("faultStrip");
  const fi = r.active_fault;
  if (!fi) {
    strip.classList.remove("visible");
    return;
  }
  strip.classList.add("visible");
  document.getElementById("faultSummary").textContent =
    `⚡ ACTIVE ${fi.fault_type} FAULT @ ${fi.fault_bus_id} (Rf=${fi.fault_impedance_ohm.toFixed(2)}Ω) · If=${fi.i_fault_ka.toFixed(2)} kA · ip=${fi.i_peak_ka.toFixed(1)} kA`;

  const pills = document.getElementById("tripTimeline");
  pills.innerHTML = "";
  if (fi.trip_sequence.length === 0) {
    const sp = document.createElement("span");
    sp.className = "trip-pill";
    sp.textContent = "No breaker pickup (utility upstream backup)";
    pills.appendChild(sp);
  } else {
    for (const ev of fi.trip_sequence) {
      const sp = document.createElement("span");
      sp.className = `trip-pill ${ev.step_order === 1 ? "primary" : ""}`;
      sp.textContent = `#${ev.step_order} ${ev.breaker_name}: ${ev.trip_time_ms.toFixed(1)} ms (${ev.role})`;
      pills.appendChild(sp);
    }
  }
}

function renderBreakerControls(r) {
  const brkSelect = document.getElementById("breakerSelect");
  const sig = `${r.preset_id}:${r.network.breakers.map((b) => `${b.id}:${b.name}`).join("|")}`;
  if (brkSelect.dataset.sig !== sig) {
    brkSelect.dataset.sig = sig;
    brkSelect.innerHTML = "";
    for (const b of r.network.breakers) {
      const opt = document.createElement("option");
      opt.value = b.id;
      opt.textContent = `${b.name} (${b.kind})`;
      brkSelect.appendChild(opt);
    }
  }
  if (!r.network.breakers.some((b) => b.id === state.selectedBreakerId) && r.network.breakers.length > 0) {
    state.selectedBreakerId = r.network.breakers[0].id;
  }
  brkSelect.value = state.selectedBreakerId;

  const brk = r.network.breakers.find((b) => b.id === state.selectedBreakerId) || r.network.breakers[0];
  if (!brk) return;
  const s = brk.settings;

  const isIdmt = brk.kind.startsWith("IDMT");
  document.getElementById("rowTsd").style.display = isIdmt ? "none" : "flex";
  document.getElementById("rowIsd").style.display = isIdmt ? "none" : "flex";
  document.getElementById("rowTms").style.display = isIdmt ? "flex" : "none";

  document.getElementById("slIr").value = s.ir_mult;
  document.getElementById("valIr").textContent = `${s.ir_mult.toFixed(2)}×In (${(brk.rated_a * s.ir_mult).toFixed(0)} A)`;
  document.getElementById("slTr").value = s.tr_s;
  document.getElementById("valTr").textContent = `${s.tr_s.toFixed(1)} s @ 6Ir`;
  document.getElementById("slIsd").value = s.isd_mult;
  document.getElementById("valIsd").textContent = `${s.isd_mult.toFixed(1)}×Ir`;
  document.getElementById("slTsd").value = s.tsd_s;
  document.getElementById("valTsd").textContent = `${(s.tsd_s * 1000).toFixed(0)} ms`;
  document.getElementById("slIi").value = s.ii_mult;
  document.getElementById("valIi").textContent = s.ii_mult <= 0.01 ? "OFF (Selective)" : `${s.ii_mult.toFixed(1)}×In`;
  document.getElementById("slTms").value = s.tms;
  document.getElementById("valTms").textContent = `TMS ${s.tms.toFixed(2)}`;
}

function renderTopologyEditor(r) {
  const net = state.customNetwork || r.network;
  const badge = document.getElementById("topoModeBadge");
  if (badge) {
    badge.textContent = state.customNetwork ? `CUSTOM (${net.cables.length} FEEDERS)` : "PRESET BASE";
  }

  const tx = net.transformers[0];
  const util = net.utilities[0];
  const gen = net.generators[0];
  if (tx) {
    if (document.activeElement?.id !== "edTxKva") document.getElementById("edTxKva").value = Math.round(tx.rated_kva);
    if (document.activeElement?.id !== "edTxUk") document.getElementById("edTxUk").value = Number(tx.uk_pct).toFixed(2);
    document.getElementById("edTxVg").value = tx.vector_group;
  }
  if (util && document.activeElement?.id !== "edUtilMva") {
    document.getElementById("edUtilMva").value = Math.round(util.sc_mva_max);
  }
  if (gen && document.activeElement?.id !== "edGenKva") {
    document.getElementById("edGenKva").value = Math.round(gen.rated_kva);
  }

  const tbody = document.getElementById("tblTopology");
  if (!tbody) return;
  tbody.innerHTML = "";

  net.cables.forEach((c) => {
    const bus = net.buses.find((b) => b.id === c.to_bus);
    const brk = net.breakers.find((b) => b.branch_id === c.id);
    const ld = net.loads.find((l) => l.bus_id === c.to_bus);
    if (!bus) return;

    const tr = document.createElement("tr");

    // 1. Bus name
    const tdName = document.createElement("td");
    const inName = document.createElement("input");
    inName.className = "cell-input wide";
    inName.value = bus.name;
    inName.addEventListener("change", () => {
      const cn = ensureCustomNetwork();
      const bObj = cn.buses.find((x) => x.id === bus.id);
      if (bObj) bObj.name = inName.value.trim() || bObj.name;
      solveAndRender();
    });
    tdName.appendChild(inName);
    tr.appendChild(tdName);

    // 2. Area mm²
    const tdArea = document.createElement("td");
    const selArea = document.createElement("select");
    selArea.className = "cell-select";
    STD_AREAS.forEach((a) => {
      const o = document.createElement("option");
      o.value = String(a);
      o.textContent = `${a}`;
      if (Math.abs(a - c.area_mm2) < 0.5) o.selected = true;
      selArea.appendChild(o);
    });
    selArea.addEventListener("change", () => {
      const cn = ensureCustomNetwork();
      const cObj = cn.cables.find((x) => x.id === c.id);
      if (cObj) cObj.area_mm2 = parseFloat(selArea.value);
      solveAndRender();
    });
    tdArea.appendChild(selArea);
    tr.appendChild(tdArea);

    // 3. Parallel runs
    const tdRuns = document.createElement("td");
    const inRuns = document.createElement("input");
    inRuns.className = "cell-input";
    inRuns.type = "number";
    inRuns.min = "1";
    inRuns.max = "4";
    inRuns.style.width = "48px";
    inRuns.value = String(c.parallel_runs);
    inRuns.addEventListener("change", () => {
      const cn = ensureCustomNetwork();
      const cObj = cn.cables.find((x) => x.id === c.id);
      if (cObj) cObj.parallel_runs = Math.max(1, Math.min(4, parseInt(inRuns.value, 10) || 1));
      solveAndRender();
    });
    tdRuns.appendChild(inRuns);
    tr.appendChild(tdRuns);

    // 4. Length m
    const tdLen = document.createElement("td");
    const inLen = document.createElement("input");
    inLen.className = "cell-input";
    inLen.type = "number";
    inLen.min = "5";
    inLen.max = "500";
    inLen.step = "5";
    inLen.style.width = "62px";
    inLen.value = String(Math.round(c.length_m));
    inLen.addEventListener("change", () => {
      const cn = ensureCustomNetwork();
      const cObj = cn.cables.find((x) => x.id === c.id);
      if (cObj) cObj.length_m = Math.max(2, parseFloat(inLen.value) || 20);
      solveAndRender();
    });
    tdLen.appendChild(inLen);
    tr.appendChild(tdLen);

    // 5. Material / Insulation
    const tdMat = document.createElement("td");
    const selMat = document.createElement("select");
    selMat.className = "cell-select";
    [
      ["Cu|XLPE-90C", "Cu XLPE"],
      ["Cu|PVC-70C", "Cu PVC"],
      ["Al|XLPE-90C", "Al XLPE"],
    ].forEach(([val, lbl]) => {
      const o = document.createElement("option");
      o.value = val;
      o.textContent = lbl;
      if (`${c.material}|${c.insulation}` === val) o.selected = true;
      selMat.appendChild(o);
    });
    selMat.addEventListener("change", () => {
      const [m, ins] = selMat.value.split("|");
      const cn = ensureCustomNetwork();
      const cObj = cn.cables.find((x) => x.id === c.id);
      if (cObj) {
        cObj.material = m;
        cObj.insulation = ins;
      }
      solveAndRender();
    });
    tdMat.appendChild(selMat);
    tr.appendChild(tdMat);

    // 6. Breaker A / Icu kA
    const tdBrk = document.createElement("td");
    if (brk) {
      const inA = document.createElement("input");
      inA.className = "cell-input";
      inA.type = "number";
      inA.min = "16";
      inA.max = "2500";
      inA.step = "20";
      inA.style.width = "64px";
      inA.value = String(Math.round(brk.rated_a));
      inA.title = "Breaker Rated Current (A)";
      inA.addEventListener("change", () => {
        const cn = ensureCustomNetwork();
        const bObj = cn.breakers.find((x) => x.id === brk.id);
        if (bObj) {
          bObj.rated_a = Math.max(16, parseFloat(inA.value) || 100);
          bObj.name = bObj.name.replace(/\d+A/, `${Math.round(bObj.rated_a)}A`);
        }
        solveAndRender();
      });

      const inIcu = document.createElement("input");
      inIcu.className = "cell-input";
      inIcu.type = "number";
      inIcu.min = "6";
      inIcu.max = "100";
      inIcu.step = "5";
      inIcu.style.width = "54px";
      inIcu.style.marginLeft = "4px";
      inIcu.value = String(Math.round(brk.icu_ka));
      inIcu.title = "Breaker Icu (kA)";
      inIcu.addEventListener("change", () => {
        const cn = ensureCustomNetwork();
        const bObj = cn.breakers.find((x) => x.id === brk.id);
        if (bObj) bObj.icu_ka = Math.max(6, parseFloat(inIcu.value) || 36);
        solveAndRender();
      });
      tdBrk.append(inA, inIcu);
    }
    tr.appendChild(tdBrk);

    // 7. Primary Load kW / PF
    const tdLd = document.createElement("td");
    if (ld) {
      const inKw = document.createElement("input");
      inKw.className = "cell-input";
      inKw.type = "number";
      inKw.min = "5";
      inKw.max = "1500";
      inKw.step = "5";
      inKw.style.width = "64px";
      inKw.value = String(Math.round(ld.p_kw));
      inKw.addEventListener("change", () => {
        const cn = ensureCustomNetwork();
        const lObj = cn.loads.find((x) => x.id === ld.id);
        if (lObj) lObj.p_kw = Math.max(1, parseFloat(inKw.value) || 10);
        solveAndRender();
      });

      const inPf = document.createElement("input");
      inPf.className = "cell-input";
      inPf.type = "number";
      inPf.min = "0.60";
      inPf.max = "1.00";
      inPf.step = "0.02";
      inPf.style.width = "54px";
      inPf.style.marginLeft = "4px";
      inPf.value = Number(ld.pf).toFixed(2);
      inPf.addEventListener("change", () => {
        const cn = ensureCustomNetwork();
        const lObj = cn.loads.find((x) => x.id === ld.id);
        if (lObj) lObj.pf = Math.max(0.5, Math.min(1.0, parseFloat(inPf.value) || 0.85));
        solveAndRender();
      });
      tdLd.append(inKw, inPf);
    }
    tr.appendChild(tdLd);

    // 8. Remove button
    const tdDel = document.createElement("td");
    if (net.cables.length > 1) {
      const btnDel = document.createElement("button");
      btnDel.className = "btn btn-sm btn-ghost";
      btnDel.type = "button";
      btnDel.textContent = "✕";
      btnDel.title = "Remove feeder & bus";
      btnDel.addEventListener("click", () => {
        const cn = ensureCustomNetwork();
        cn.cables = cn.cables.filter((x) => x.id !== c.id);
        cn.buses = cn.buses.filter((x) => x.id !== bus.id);
        cn.loads = cn.loads.filter((x) => x.bus_id !== bus.id);
        cn.breakers = cn.breakers.filter((x) => x.branch_id !== c.id);
        layoutFeedersCleanly(cn);
        if (state.selectedBusId === bus.id) state.selectedBusId = "BUS_LVMDP";
        solveAndRender();
      });
      tdDel.appendChild(btnDel);
    }
    tr.appendChild(tdDel);
    tbody.appendChild(tr);
  });
}

function renderTables(r) {
  const busTbody = document.getElementById("tblBuses");
  const scMap = Object.fromEntries(r.short_circuit.map((s) => [s.bus_id, s]));
  const afMap = Object.fromEntries(r.arc_flash.map((a) => [a.bus_id, a]));
  busTbody.innerHTML = r.load_flow.buses
    .map((b) => {
      const sc = scMap[b.bus_id];
      const af = afMap[b.bus_id];
      const selCls = b.bus_id === state.selectedBusId ? "selected-row" : "";
      const vBadge = !b.energized
        ? `<span class="badge badge-warn">OFF</span>`
        : b.v_drop_compliant
        ? `<span class="badge badge-ok">OK</span>`
        : `<span class="badge badge-fault">LOW V</span>`;
      const ppeCls = af.ppe_category >= 3 ? "badge-fault" : af.ppe_category >= 1 ? "badge-warn" : "badge-ok";
      return `<tr class="${selCls}" data-bus="${b.bus_id}" style="cursor:pointer">
        <td><strong>${b.bus_name}</strong></td>
        <td class="num">${b.nominal_kv.toFixed(2)} kV</td>
        <td class="num">${b.v_pu.toFixed(4)}</td>
        <td class="num">-${b.v_drop_pct.toFixed(2)}%</td>
        <td class="num">${sc.ik3_max_ka.toFixed(2)}</td>
        <td class="num">${sc.ik1_ka.toFixed(2)}</td>
        <td class="num">${sc.ip_ka.toFixed(1)}</td>
        <td class="num">${af.incident_energy_cal_cm2.toFixed(2)}</td>
        <td><span class="badge ${ppeCls}">CAT ${af.ppe_category}</span> ${vBadge}</td>
      </tr>`;
    })
    .join("");

  busTbody.querySelectorAll("tr").forEach((tr) => {
    tr.addEventListener("click", () => {
      state.selectedBusId = tr.dataset.bus;
      const matchedBrk = r.network.breakers.find((x) => x.downstream_bus_id === state.selectedBusId);
      if (matchedBrk) state.selectedBreakerId = matchedBrk.id;
      solveAndRender();
    });
  });

  document.getElementById("tblSelectivity").innerHTML = r.selectivity
    .map((s) => {
      const cls =
        s.status === "PASS_TOTAL" ? "badge-ok" : s.status === "WARN_PARTIAL" ? "badge-warn" : "badge-fault";
      return `<tr>
        <td><strong>${s.downstream_name}</strong></td>
        <td>${s.upstream_name}</td>
        <td class="num">${s.ik3_max_ka.toFixed(2)} kA</td>
        <td class="num">${s.downstream_clear_ms.toFixed(0)} ms</td>
        <td class="num">${s.upstream_pickup_ms.toFixed(0)} ms</td>
        <td class="num">${s.grading_margin_ms >= 0 ? "+" : ""}${s.grading_margin_ms.toFixed(0)} ms</td>
        <td><span class="badge ${cls}">${s.status}</span></td>
      </tr>`;
    })
    .join("");

  document.getElementById("tblBranches").innerHTML = r.load_flow.branches
    .map((br) => {
      const cls = br.cable_compliant ? "badge-ok" : "badge-fault";
      return `<tr>
        <td><strong>${br.name}</strong></td>
        <td class="mono">${br.kind}</td>
        <td class="num">${br.p_from_kw.toFixed(1)} kW</td>
        <td class="num">${br.current_a.toFixed(1)} A</td>
        <td class="num">${br.rated_a.toFixed(0)} A</td>
        <td class="num">${br.loading_pct.toFixed(1)}%</td>
        <td class="num">${br.p_loss_kw.toFixed(2)} kW</td>
        <td class="num">${br.min_pe_mm2 > 0 ? br.min_pe_mm2.toFixed(0) + " mm²" : "—"}</td>
        <td><span class="badge ${cls}">${br.cable_compliant ? "PASS" : "OVERLOAD"}</span></td>
      </tr>`;
    })
    .join("");

  document.getElementById("tblMotors").innerHTML = r.motor_starts
    .map((m) => {
      const cls = m.compliant ? "badge-ok" : "badge-fault";
      return `<tr>
        <td><strong>${m.motor_name}</strong></td>
        <td class="mono">${m.start_method}</td>
        <td class="num">${m.locked_rotor_current_a.toFixed(0)} A</td>
        <td class="num">${m.v_start_terminal_pu.toFixed(3)} pu</td>
        <td class="num">-${m.v_dip_terminal_pct.toFixed(2)}%</td>
        <td class="num">-${m.v_dip_main_bus_pct.toFixed(2)}%</td>
        <td class="num">${m.torque_ratio_pct.toFixed(1)}%</td>
        <td><span class="badge ${cls}">${m.compliant ? "PASS" : "FAIL"}</span></td>
      </tr>`;
    })
    .join("");

  const harm = r.harmonics[0];
  if (harm) {
    document.getElementById("harmNote").textContent = harm.note;
    document.getElementById("harmNote").style.color = harm.compliant ? "var(--ok)" : "var(--fault)";
    const barsEl = document.getElementById("harmBars");
    const maxV = Math.max(5.0, ...harm.spectrum.map((x) => x.v_h_pct));
    barsEl.innerHTML = harm.spectrum
      .map((sp) => {
        const pctH = Math.max(6, Math.round((sp.v_h_pct / maxV) * 80));
        const dng = sp.v_h_pct > 3.0 ? "danger" : "";
        return `<div class="harm-col">
          <span class="harm-lbl">${sp.v_h_pct.toFixed(2)}%</span>
          <div class="harm-bar ${dng}" style="height:${pctH}px"></div>
          <span class="harm-lbl">H${sp.order} (${sp.freq_hz.toFixed(0)}Hz)</span>
        </div>`;
      })
      .join("");
  }

  const allChecks = [
    ...r.switchroom_checks,
    ...r.breaker_audits.map((a) => ({
      code: `Icu/I²t ${a.breaker_id}`,
      passed: a.icu_pass && a.thermal_pass,
      detail: `${a.name}: Ik3 ${a.ik3_max_ka.toFixed(2)} kA <= Icu ${a.icu_ka.toFixed(0)} kA (${a.icu_pass ? "OK" : "FAIL"})${a.cable_id ? `, Cable I²t ${a.thermal_pass ? "PASS" : "FAIL"}` : ""}`,
    })),
  ];
  document.getElementById("switchroomChecks").innerHTML = allChecks
    .map(
      (c) => `<div class="check-item">
        <span class="badge ${c.passed ? "badge-ok" : "badge-fault"}">${c.passed ? "PASS" : "FAIL"}</span>
        <div><strong class="mono">${c.code}</strong> — ${c.detail}</div>
      </div>`
    )
    .join("");
}

function wireControls() {
  document.getElementById("presetSelect").addEventListener("change", (e) => {
    state.preset_id = e.target.value;
    state.customNetwork = null;
    state.breakerSettings = {};
    state.openBreakers.clear();
    state.faultActive = false;
    state.selectedBusId = "BUS_MCC_CHILLER";
    state.selectedBreakerId = "BRK_MCC1";
    document.getElementById("btnFault").classList.remove("btn-danger");
    document.getElementById("btnFault").textContent = "⚡ Inject Fault";
    solveAndRender();
  });

  // Custom Topology Editor controls
  document.getElementById("btnAddFeeder").addEventListener("click", () => {
    const cn = ensureCustomNetwork();
    if (!cn || cn.cables.length >= 6) return;
    const n = state.customCounter++;
    const busId = `BUS_SDP_0${n}`;
    const cblId = `CBL_SDP_0${n}`;
    const brkId = `BRK_SDP_0${n}`;
    const ldId = `LD_SDP_0${n}`;
    cn.buses.push({
      id: busId,
      name: `SDP-0${n} Expansion Panel`,
      nominal_kv: 0.4,
      kind: "PQ",
      zone: `EXPANSION_${n}`,
      sld_x: 880,
      sld_y: 470,
      room_x_mm: 7600,
      room_y_mm: 4100,
      room_z_mm: 0,
      width_mm: 1100,
      depth_mm: 650,
      height_mm: 1950,
      enclosure: "VCB",
      gap_mm: 25,
      working_distance_mm: 455,
      box_height_mm: 508,
      box_width_mm: 508,
      box_depth_mm: 508,
      max_vdrop_pct: 5.0,
    });
    cn.cables.push({
      id: cblId,
      name: `Feeder SDP-0${n}`,
      from_bus: "BUS_LVMDP",
      to_bus: busId,
      material: "Cu",
      insulation: "XLPE-90C",
      method: "E",
      area_mm2: 95,
      parallel_runs: 1,
      length_m: 35,
      ambient_c: 35,
      grouping_factor: 0.88,
      soil_factor: 1.0,
      tray_z_mm: 2700,
      is_control_tray: false,
      online: true,
    });
    cn.loads.push({
      id: ldId,
      name: `Aux Process Line ${n}`,
      bus_id: busId,
      kind: "STATIC",
      p_kw: 85,
      pf: 0.88,
      demand_factor: 0.85,
      harmonic_profile: "LINEAR",
      is_motor: false,
      start_method: "",
    });
    cn.breakers.push({
      id: brkId,
      name: `MCCB-0${n} Aux 250A`,
      branch_id: cblId,
      bus_id: "BUS_LVMDP",
      downstream_bus_id: busId,
      kind: "MCCB-LSIG",
      rated_a: 250,
      icu_ka: 50,
      closed: true,
      settings: { ir_mult: 0.85, tr_s: 6.0, isd_mult: 6.0, tsd_s: 0.08, i2t_on: true, ii_mult: 12.0, tms: 0.1 },
    });
    layoutFeedersCleanly(cn);
    state.selectedBusId = busId;
    state.selectedBreakerId = brkId;
    solveAndRender();
  });

  document.getElementById("btnResetNet").addEventListener("click", () => {
    state.customNetwork = null;
    state.breakerSettings = {};
    state.openBreakers.clear();
    solveAndRender();
  });

  document.getElementById("btnSaveNet").addEventListener("click", () => {
    const net = state.customNetwork || state.lastReport?.network;
    if (!net) return;
    downloadBlob(JSON.stringify(net, null, 2), `${net.id || "custom-plant"}_topology.json`, "application/json");
  });

  document.getElementById("btnLoadNet").addEventListener("click", () => {
    document.getElementById("fileLoadNet").click();
  });

  document.getElementById("fileLoadNet").addEventListener("change", async (e) => {
    const f = e.target.files?.[0];
    if (!f) return;
    try {
      const obj = JSON.parse(await f.text());
      state.customNetwork = obj.network || obj;
      solveAndRender();
    } catch (err) {
      document.getElementById("wasmStatus").textContent = `Import ERR: ${err.message}`;
    }
    e.target.value = "";
  });

  // Source / Transformer inline editors
  document.getElementById("edTxKva").addEventListener("change", (e) => {
    const cn = ensureCustomNetwork();
    if (cn?.transformers[0]) {
      const kva = Math.max(100, parseFloat(e.target.value) || 1600);
      cn.transformers[0].rated_kva = kva;
      cn.transformers[0].p_cu_kw = +(kva * 0.009).toFixed(2);
      solveAndRender();
    }
  });
  document.getElementById("edTxUk").addEventListener("change", (e) => {
    const cn = ensureCustomNetwork();
    if (cn?.transformers[0]) {
      cn.transformers[0].uk_pct = Math.max(2.5, Math.min(14.0, parseFloat(e.target.value) || 6.0));
      solveAndRender();
    }
  });
  document.getElementById("edTxVg").addEventListener("change", (e) => {
    const cn = ensureCustomNetwork();
    if (cn?.transformers[0]) {
      cn.transformers[0].vector_group = e.target.value;
      solveAndRender();
    }
  });
  document.getElementById("edUtilMva").addEventListener("change", (e) => {
    const cn = ensureCustomNetwork();
    if (cn?.utilities[0]) {
      cn.utilities[0].sc_mva_max = Math.max(20, parseFloat(e.target.value) || 250);
      solveAndRender();
    }
  });
  document.getElementById("edGenKva").addEventListener("change", (e) => {
    const cn = ensureCustomNetwork();
    if (cn?.generators[0]) {
      cn.generators[0].rated_kva = Math.max(50, parseFloat(e.target.value) || 500);
      solveAndRender();
    }
  });

  // ATS Mode segmented buttons
  document.querySelectorAll("[data-ats]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.ats_mode = btn.dataset.ats;
      document.querySelectorAll("[data-ats]").forEach((b) => b.classList.toggle("active", b === btn));
      solveAndRender();
    });
  });

  // Fault Injection
  document.getElementById("btnFault").addEventListener("click", () => {
    state.faultActive = !state.faultActive;
    const btn = document.getElementById("btnFault");
    btn.classList.toggle("btn-danger", state.faultActive);
    btn.textContent = state.faultActive ? "✕ Clear Fault" : "⚡ Inject Fault";
    solveAndRender();
  });

  document.querySelectorAll("[data-ftype]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.fault_type = btn.dataset.ftype;
      document.querySelectorAll("[data-ftype]").forEach((b) => b.classList.toggle("active-fault", b === btn));
      if (!state.faultActive) {
        state.faultActive = true;
        const fb = document.getElementById("btnFault");
        fb.classList.add("btn-danger");
        fb.textContent = "✕ Clear Fault";
      }
      solveAndRender();
    });
  });

  document.getElementById("slRf").addEventListener("input", (e) => {
    state.fault_rf_ohm = parseFloat(e.target.value);
    document.getElementById("valRf").textContent = `${state.fault_rf_ohm.toFixed(2)} Ω`;
    if (state.faultActive) solveAndRender();
  });

  document.getElementById("slCapSteps").addEventListener("input", (e) => {
    state.cap_steps_active = parseInt(e.target.value, 10);
    document.getElementById("valCapSteps").textContent = `${state.cap_steps_active} / 6 steps`;
    solveAndRender();
  });

  document.getElementById("selDetune").addEventListener("change", (e) => {
    state.cap_detuning_pct = parseFloat(e.target.value);
    solveAndRender();
  });

  document.getElementById("slLoadScale").addEventListener("input", (e) => {
    state.load_scale = parseFloat(e.target.value);
    document.getElementById("valLoadScale").textContent = `${Math.round(state.load_scale * 100)}%`;
    solveAndRender();
  });

  document.getElementById("slTap").addEventListener("input", (e) => {
    state.tx_tap_pu = parseFloat(e.target.value);
    document.getElementById("valTap").textContent = `${state.tx_tap_pu.toFixed(3)} pu`;
    solveAndRender();
  });

  document.getElementById("selMotorMethod").addEventListener("change", (e) => {
    state.motor_start_method = e.target.value;
    solveAndRender();
  });

  document.getElementById("breakerSelect").addEventListener("change", (e) => {
    state.selectedBreakerId = e.target.value;
    solveAndRender();
  });

  const bindDial = (id, key) => {
    document.getElementById(id).addEventListener("input", (e) => {
      const val = parseFloat(e.target.value);
      if (!state.breakerSettings[state.selectedBreakerId]) {
        state.breakerSettings[state.selectedBreakerId] = {};
      }
      state.breakerSettings[state.selectedBreakerId][key] = val;
      solveAndRender();
    });
  };
  bindDial("slIr", "ir_mult");
  bindDial("slTr", "tr_s");
  bindDial("slIsd", "isd_mult");
  bindDial("slTsd", "tsd_s");
  bindDial("slIi", "ii_mult");
  bindDial("slTms", "tms");

  document.querySelectorAll(".tab-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".tab-btn").forEach((b) => b.classList.toggle("active", b === btn));
      document.querySelectorAll(".tab-pane").forEach((p) => p.classList.toggle("active", p.id === btn.dataset.tab));
    });
  });

  document.getElementById("btnTheme").addEventListener("click", () => {
    const cur = document.documentElement.getAttribute("data-theme");
    const next = cur === "dark" ? "light" : "dark";
    document.documentElement.setAttribute("data-theme", next);
    document.getElementById("btnTheme").textContent = next === "dark" ? "☀ Drafting Vellum" : "☾ Control Room";
    tccView.draw();
    room3dView.draw();
  });

  document.getElementById("btnExportDxf").addEventListener("click", () => {
    const dxf = wasm.exportDxf(buildRequest(), state.customNetwork);
    const id = state.customNetwork?.id || state.preset_id;
    downloadBlob(dxf, `${id}_sld.dxf`, "application/dxf");
  });

  document.getElementById("btnExportJson").addEventListener("click", () => {
    if (!state.lastReport) return;
    const id = state.customNetwork?.id || state.preset_id;
    downloadBlob(JSON.stringify(state.lastReport, null, 2), `${id}_study.json`, "application/json");
  });
}

function downloadBlob(text, filename, mime) {
  const blob = new Blob([text], { type: mime });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 2000);
}

async function boot() {
  sldView = new SldCanvas(
    document.getElementById("sldCanvas"),
    (busId) => {
      state.selectedBusId = busId;
      if (state.lastReport) {
        const brk = state.lastReport.network.breakers.find((b) => b.downstream_bus_id === busId);
        if (brk) state.selectedBreakerId = brk.id;
      }
      solveAndRender();
    },
    (brkId) => {
      if (state.openBreakers.has(brkId)) state.openBreakers.delete(brkId);
      else state.openBreakers.add(brkId);
      solveAndRender();
    }
  );
  tccView = new TccCanvas(document.getElementById("tccCanvas"));
  room3dView = new Switchroom3D(document.getElementById("room3dCanvas"), (busId) => {
    state.selectedBusId = busId;
    solveAndRender();
  });

  wireControls();

  const wasmUrl = document.documentElement.dataset.wasmUrl || new URL("./volt_wasm.wasm", import.meta.url).href;
  try {
    await wasm.init(wasmUrl);
    solveAndRender();
    window.__VOLTKERNEL_READY__ = true;
  } catch (err) {
    document.getElementById("wasmStatus").textContent = err.message;
    console.error(err);
  }

  let lastTs = performance.now();
  function frame(ts) {
    const dt = Math.min((ts - lastTs) / 1000, 0.05);
    lastTs = ts;
    sldView.draw(dt);
    requestAnimationFrame(frame);
  }
  requestAnimationFrame(frame);

  window.addEventListener("resize", () => {
    tccView.draw();
    room3dView.draw();
  });
}

boot();
