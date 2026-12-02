// Log-Log Time-Current Coordination (TCC) Curve Plotter (10 A..100 kA x 0.01 s..1000 s)
export class TccCanvas {
  constructor(canvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.report = null;
    this.selectedBreakerId = "BRK_MCC1";
    this.selectedBusId = "BUS_MCC_CHILLER";
    this.hoverPos = null;

    canvas.addEventListener("mousemove", (e) => {
      const r = canvas.getBoundingClientRect();
      this.hoverPos = { x: e.clientX - r.left, y: e.clientY - r.top };
      this.draw();
    });
    canvas.addEventListener("mouseleave", () => {
      this.hoverPos = null;
      this.draw();
    });
  }

  setData(report, selectedBreakerId, selectedBusId) {
    this.report = report;
    this.selectedBreakerId = selectedBreakerId;
    this.selectedBusId = selectedBusId;
    this.draw();
  }

  _theme() {
    const cs = getComputedStyle(document.documentElement);
    return {
      bg: cs.getPropertyValue("--vellum").trim() || "#F4F1EA",
      sheet: cs.getPropertyValue("--sheet").trim() || "#FAF8F3",
      ink: cs.getPropertyValue("--ink").trim() || "#16191F",
      ink2: cs.getPropertyValue("--ink-2").trim() || "#4A515E",
      ink3: cs.getPropertyValue("--ink-3").trim() || "#78808E",
      line: cs.getPropertyValue("--line").trim() || "rgba(22,25,31,0.11)",
      lineStrong: cs.getPropertyValue("--line-strong").trim() || "rgba(22,25,31,0.22)",
      copper: cs.getPropertyValue("--copper").trim() || "#B85A18",
      ok: cs.getPropertyValue("--ok").trim() || "#1B7A50",
      warn: cs.getPropertyValue("--warn").trim() || "#B06F10",
      fault: cs.getPropertyValue("--fault").trim() || "#C42B2B",
    };
  }

  draw() {
    if (!this.report) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = this.canvas.clientWidth || 560;
    const h = this.canvas.clientHeight || 360;
    if (this.canvas.width !== Math.round(w * dpr) || this.canvas.height !== Math.round(h * dpr)) {
      this.canvas.width = Math.round(w * dpr);
      this.canvas.height = Math.round(h * dpr);
    }

    const ctx = this.ctx;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const T = this._theme();

    ctx.fillStyle = T.bg;
    ctx.fillRect(0, 0, w, h);

    const pad = { l: 54, r: 18, t: 22, b: 36 };
    const pw = w - pad.l - pad.r;
    const ph = h - pad.t - pad.b;

    const logIMin = 1.5; // ~31 A
    const logIMax = 5.0; // 100,000 A
    const logTMin = -2.0; // 0.01 s (10 ms)
    const logTMax = 3.0;  // 1000 s

    const xOf = (iA) => pad.l + ((Math.log10(Math.max(iA, 1)) - logIMin) / (logIMax - logIMin)) * pw;
    const yOf = (tS) => pad.t + (1 - (Math.log10(Math.max(tS, 1e-4)) - logTMin) / (logTMax - logTMin)) * ph;

    // Plot box
    ctx.fillStyle = T.sheet;
    ctx.fillRect(pad.l, pad.t, pw, ph);

    // Log-log grid (major + minor decades)
    for (let dec = 1; dec <= 5; dec++) {
      for (let m = 1; m < 10; m++) {
        const val = m * Math.pow(10, dec);
        const li = Math.log10(val);
        if (li < logIMin || li > logIMax) continue;
        const x = xOf(val);
        ctx.strokeStyle = m === 1 ? T.lineStrong : T.line;
        ctx.lineWidth = m === 1 ? 1.0 : 0.6;
        ctx.beginPath();
        ctx.moveTo(x, pad.t);
        ctx.lineTo(x, pad.t + ph);
        ctx.stroke();
        if (m === 1 || m === 2 || m === 5) {
          ctx.fillStyle = T.ink3;
          ctx.font = "500 10px var(--font-mono, monospace)";
          ctx.textAlign = "center";
          const lbl = val >= 1000 ? `${val / 1000}k` : `${val}`;
          ctx.fillText(lbl, x, pad.t + ph + 14);
        }
      }
    }

    for (let dec = -2; dec <= 3; dec++) {
      for (let m = 1; m < 10; m++) {
        const val = m * Math.pow(10, dec);
        const lt = Math.log10(val);
        if (lt < logTMin || lt > logTMax) continue;
        const y = yOf(val);
        ctx.strokeStyle = m === 1 ? T.lineStrong : T.line;
        ctx.lineWidth = m === 1 ? 1.0 : 0.6;
        ctx.beginPath();
        ctx.moveTo(pad.l, y);
        ctx.lineTo(pad.l + pw, y);
        ctx.stroke();
        if (m === 1) {
          ctx.fillStyle = T.ink3;
          ctx.font = "500 10px var(--font-mono, monospace)";
          ctx.textAlign = "right";
          const lbl = val < 1 ? `${(val * 1000).toFixed(0)}ms` : `${val}s`;
          ctx.fillText(lbl, pad.l - 6, y + 3);
        }
      }
    }
    ctx.textAlign = "left";

    // Axis titles
    ctx.fillStyle = T.ink2;
    ctx.font = "600 10px var(--font-mono, monospace)";
    ctx.textAlign = "center";
    ctx.fillText("CURRENT REFERRED TO 400V BASE (AMPERES)", pad.l + pw * 0.5, h - 6);
    ctx.textAlign = "left";

    // Clip to plot box
    ctx.save();
    ctx.beginPath();
    ctx.rect(pad.l, pad.t, pw, ph);
    ctx.clip();

    // 1. Cable Adiabatic Thermal Damage Curve for selected breaker's cable (if any)
    const selBrk = this.report.network.breakers.find((b) => b.id === this.selectedBreakerId);
    const cableCurve = selBrk
      ? this.report.cable_damage_curves.find((c) => c.cable_id === selBrk.branch_id)
      : this.report.cable_damage_curves[0];

    if (cableCurve && cableCurve.points.length > 1) {
      ctx.strokeStyle = T.warn;
      ctx.lineWidth = 1.6;
      ctx.setLineDash([6, 4]);
      ctx.beginPath();
      cableCurve.points.forEach(([ia, ts], i) => {
        const x = xOf(ia);
        const y = yOf(ts);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.stroke();
      ctx.setLineDash([]);

      const midPt = cableCurve.points[Math.floor(cableCurve.points.length * 0.4)];
      if (midPt) {
        ctx.fillStyle = T.warn;
        ctx.font = "600 10px var(--font-mono, monospace)";
        ctx.fillText(`Cable I²t (${cableCurve.name})`, xOf(midPt[0]) + 6, yOf(midPt[1]) - 4);
      }
    }

    // 2. Plot key breaker curves: MV Relay 50/51, ACB-01 Main, and Selected Feeder MCCB
    const palette = {
      BRK_MV_51: { stroke: "#5B6F99", fill: "rgba(91, 111, 153, 0.22)" },
      BRK_ACB_MAIN: { stroke: T.copper, fill: "rgba(184, 90, 24, 0.22)" },
      ACTIVE: { stroke: T.ok, fill: "rgba(27, 122, 80, 0.24)" },
    };

    const showIds = new Set(["BRK_MV_51", "BRK_ACB_MAIN", this.selectedBreakerId]);
    const curvesToDraw = this.report.tcc_curves.filter((c) => showIds.has(c.breaker_id));

    for (const c of curvesToDraw) {
      if (!c.points || c.points.length < 2) continue;
      const isSelected = c.breaker_id === this.selectedBreakerId;
      const col = palette[c.breaker_id] || palette.ACTIVE;

      // Operating tolerance band polygon (t_min -> t_max)
      ctx.fillStyle = col.fill;
      ctx.beginPath();
      c.points.forEach((pt, idx) => {
        const x = xOf(pt[0]);
        const y = yOf(pt[2]); // t_max (upper bound)
        if (idx === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      for (let i = c.points.length - 1; i >= 0; i--) {
        const pt = c.points[i];
        ctx.lineTo(xOf(pt[0]), yOf(pt[1])); // t_min (lower bound)
      }
      ctx.closePath();
      ctx.fill();

      // Upper and lower crisp boundary strokes
      ctx.strokeStyle = col.stroke;
      ctx.lineWidth = isSelected ? 2.2 : 1.5;
      ctx.beginPath();
      c.points.forEach((pt, idx) => {
        const x = xOf(pt[0]);
        const y = yOf(pt[2]);
        if (idx === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.stroke();

      ctx.beginPath();
      c.points.forEach((pt, idx) => {
        const x = xOf(pt[0]);
        const y = yOf(pt[1]);
        if (idx === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      });
      ctx.stroke();
    }

    // 3. Transformer magnetizing inrush marker (10x In @ 0.1s)
    const tx = this.report.network.transformers[0];
    if (tx) {
      const iInrushA = (tx.rated_kva / (Math.sqrt(3) * 0.4)) * 10.0;
      const ix = xOf(iInrushA);
      const iy = yOf(0.1);
      ctx.fillStyle = T.ink;
      ctx.beginPath();
      ctx.moveTo(ix, iy - 5);
      ctx.lineTo(ix + 5, iy);
      ctx.lineTo(ix, iy + 5);
      ctx.lineTo(ix - 5, iy);
      ctx.closePath();
      ctx.fill();
      ctx.font = "600 9.5px var(--font-mono, monospace)";
      ctx.fillText("TX Inrush (10×In)", ix - 46, iy + 15);
    }

    // 4. Vertical Fault Current Cursor (Active injected fault OR Selected Bus Ik3_max)
    const fault = this.report.active_fault;
    let faultBusId = fault ? fault.fault_bus_id : (selBrk ? selBrk.downstream_bus_id : this.selectedBusId);
    const scTarget = this.report.short_circuit.find((s) => s.bus_id === faultBusId);
    const faultKA = fault ? fault.i_fault_ka : (scTarget ? scTarget.ik3_max_ka : 0);
    if (faultKA > 0.05) {
      const fx = xOf(faultKA * 1000);
      ctx.strokeStyle = T.fault;
      ctx.lineWidth = 1.6;
      ctx.setLineDash([4, 3]);
      ctx.beginPath();
      ctx.moveTo(fx, pad.t);
      ctx.lineTo(fx, pad.t + ph);
      ctx.stroke();
      ctx.setLineDash([]);

      ctx.fillStyle = T.fault;
      ctx.font = "700 10px var(--font-mono, monospace)";
      const lbl = fault
        ? `⚡ ${fault.fault_type} ${faultKA.toFixed(2)} kA`
        : `Ik3 ${faultKA.toFixed(2)} kA`;
      ctx.fillText(lbl, Math.min(fx + 5, pad.l + pw - 95), pad.t + 16);
    }

    // 5. Interactive Crosshair Readout
    if (this.hoverPos) {
      const { x, y } = this.hoverPos;
      if (x >= pad.l && x <= pad.l + pw && y >= pad.t && y <= pad.t + ph) {
        ctx.strokeStyle = T.ink3;
        ctx.lineWidth = 0.8;
        ctx.setLineDash([2, 2]);
        ctx.beginPath();
        ctx.moveTo(x, pad.t); ctx.lineTo(x, pad.t + ph);
        ctx.moveTo(pad.l, y); ctx.lineTo(pad.l + pw, y);
        ctx.stroke();
        ctx.setLineDash([]);

        const iVal = Math.pow(10, logIMin + ((x - pad.l) / pw) * (logIMax - logIMin));
        const tVal = Math.pow(10, logTMin + (1 - (y - pad.t) / ph) * (logTMax - logTMin));
        const txt = `${iVal >= 1000 ? (iVal / 1000).toFixed(2) + " kA" : iVal.toFixed(0) + " A"}  |  ${tVal < 1 ? (tVal * 1000).toFixed(0) + " ms" : tVal.toFixed(2) + " s"}`;
        ctx.fillStyle = T.ink;
        ctx.fillRect(pad.l + 6, pad.t + ph - 22, 168, 17);
        ctx.fillStyle = T.sheet;
        ctx.font = "600 10px var(--font-mono, monospace)";
        ctx.fillText(txt, pad.l + 11, pad.t + ph - 10);
      }
    }

    ctx.restore();

    // Compact legend at top
    let lx = pad.l;
    for (const c of curvesToDraw) {
      const col = palette[c.breaker_id] || palette.ACTIVE;
      ctx.fillStyle = col.stroke;
      ctx.fillRect(lx, 6, 10, 8);
      ctx.fillStyle = T.ink;
      ctx.font = "600 10px var(--font-mono, monospace)";
      const name = c.name.slice(0, 24);
      ctx.fillText(name, lx + 14, 14);
      lx += ctx.measureText(name).width + 24;
    }

    // Border frame
    ctx.strokeStyle = T.lineStrong;
    ctx.lineWidth = 1;
    ctx.strokeRect(pad.l, pad.t, pw, ph);
  }
}
