// Live Interactive IEC 60617 Single-Line Diagram Canvas Renderer
export class SldCanvas {
  constructor(canvas, onSelectBus, onToggleBreaker) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.onSelectBus = onSelectBus;
    this.onToggleBreaker = onToggleBreaker;
    this.report = null;
    this.selectedBusId = "BUS_LVMDP";
    this.hitBuses = [];
    this.hitBreakers = [];
    this.phase = 0;

    canvas.addEventListener("click", (e) => this._handleClick(e));
  }

  setData(report, selectedBusId) {
    this.report = report;
    this.selectedBusId = selectedBusId;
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
      copper: cs.getPropertyValue("--copper").trim() || "#B85A18",
      ok: cs.getPropertyValue("--ok").trim() || "#1B7A50",
      warn: cs.getPropertyValue("--warn").trim() || "#B06F10",
      fault: cs.getPropertyValue("--fault").trim() || "#C42B2B",
    };
  }

  _handleClick(e) {
    const rect = this.canvas.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;

    for (const brk of this.hitBreakers) {
      if (Math.abs(x - brk.cx) <= 16 && Math.abs(y - brk.cy) <= 16) {
        if (this.onToggleBreaker) this.onToggleBreaker(brk.id);
        return;
      }
    }
    for (const b of this.hitBuses) {
      if (x >= b.x1 - 10 && x <= b.x2 + 10 && Math.abs(y - b.y) <= 22) {
        if (this.onSelectBus) this.onSelectBus(b.id);
        return;
      }
    }
  }

  draw(dtSec = 0.016) {
    if (!this.report) return;
    this.phase = (this.phase + dtSec * 1.4) % 1.0;

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = this.canvas.clientWidth || 900;
    const h = this.canvas.clientHeight || 410;
    if (this.canvas.width !== Math.round(w * dpr) || this.canvas.height !== Math.round(h * dpr)) {
      this.canvas.width = Math.round(w * dpr);
      this.canvas.height = Math.round(h * dpr);
    }

    const ctx = this.ctx;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const T = this._theme();

    ctx.fillStyle = T.bg;
    ctx.fillRect(0, 0, w, h);

    // Subtle engineering drafting dot grid
    ctx.fillStyle = T.line;
    for (let gx = 20; gx < w; gx += 24) {
      for (let gy = 20; gy < h; gy += 24) {
        ctx.fillRect(gx, gy, 1.2, 1.2);
      }
    }

    const net = this.report.network;
    const lf = this.report.load_flow;
    const scMap = Object.fromEntries(this.report.short_circuit.map((s) => [s.bus_id, s]));
    const lfBusMap = Object.fromEntries(lf.buses.map((b) => [b.bus_id, b]));
    const lfBrMap = Object.fromEntries(lf.branches.map((b) => [b.branch_id, b]));
    const afMap = Object.fromEntries(this.report.arc_flash.map((a) => [a.bus_id, a]));
    const fault = this.report.active_fault;
    const faultVMap = fault ? Object.fromEntries(fault.bus_voltages.map((v) => [v.bus_id, v])) : {};
    const faultBrMap = fault ? Object.fromEntries(fault.branch_currents.map((c) => [c.branch_id, c])) : {};

    const mapX = (sx) => 40 + (sx / 1000) * (w - 80);
    const mapY = (sy) => 46 + (sy / 600) * (h - 92);

    this.hitBuses = [];
    this.hitBreakers = [];

    // Compute dynamic busbar spans so every child feeder taps onto the solid busbar
    const busGeom = {};
    for (const bus of net.buses) {
      const bx = mapX(bus.sld_x);
      const by = mapY(bus.sld_y);
      let x1 = bx - 52;
      let x2 = bx + 52;
      for (const c of net.cables) {
        if (c.from_bus === bus.id) {
          const child = net.buses.find((b) => b.id === c.to_bus);
          if (child) {
            const cx = mapX(child.sld_x);
            x1 = Math.min(x1, cx - 34);
            x2 = Math.max(x2, cx + 34);
          }
        }
      }
      busGeom[bus.id] = { bx, by, x1, x2, isMain: x2 - x1 > 220 };
    }

    // 1. Utility & Standby Genset Sources
    for (const u of net.utilities) {
      const g = busGeom[u.bus_id];
      if (!g) continue;
      const sx = g.bx;
      const sy = g.by - 32;
      ctx.strokeStyle = u.online ? T.ink : T.ink3;
      ctx.lineWidth = 1.8;
      ctx.beginPath();
      ctx.moveTo(sx, g.by);
      ctx.lineTo(sx, sy + 10);
      ctx.stroke();

      ctx.fillStyle = u.online ? T.sheet : T.bg;
      ctx.fillRect(sx - 18, sy - 8, 36, 18);
      ctx.strokeRect(sx - 18, sy - 8, 36, 18);
      ctx.beginPath();
      ctx.moveTo(sx - 18, sy - 8); ctx.lineTo(sx + 18, sy + 10);
      ctx.moveTo(sx - 18, sy + 10); ctx.lineTo(sx + 18, sy - 8);
      ctx.stroke();

      ctx.fillStyle = u.online ? T.ink : T.ink3;
      ctx.font = "600 11px var(--font-mono, monospace)";
      ctx.fillText(`${u.name} (${u.sc_mva_max.toFixed(0)} MVA) ${u.online ? "ONLINE" : "OPEN"}`, sx + 24, sy + 4);
    }

    for (const gen of net.generators) {
      const g = busGeom[gen.bus_id];
      if (!g) continue;
      const gx = g.x2 - 58;
      const gy = g.by - 40;
      ctx.strokeStyle = gen.online ? T.ok : T.ink3;
      ctx.lineWidth = gen.online ? 2.2 : 1.4;
      if (!gen.online) ctx.setLineDash([4, 3]);
      ctx.beginPath();
      ctx.moveTo(gx, g.by);
      ctx.lineTo(gx, gy + 14);
      ctx.stroke();
      ctx.setLineDash([]);

      ctx.fillStyle = T.sheet;
      ctx.beginPath();
      ctx.arc(gx, gy, 14, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle = gen.online ? T.ok : T.ink3;
      ctx.font = "700 12px var(--font-mono, monospace)";
      ctx.textAlign = "center";
      ctx.fillText("G", gx, gy + 4);
      ctx.textAlign = "left";
      ctx.font = "600 10px var(--font-mono, monospace)";
      ctx.fillText(`${gen.rated_kva.toFixed(0)}kVA ${gen.online ? "ATS ON" : "STBY"}`, gx + 18, gy + 3);
    }

    // 2. Transformers
    for (const tx of net.transformers) {
      const g1 = busGeom[tx.from_bus];
      const g2 = busGeom[tx.to_bus];
      if (!g1 || !g2) continue;
      const x = g1.bx;
      const ym = (g1.by + g2.by) * 0.5;
      const fBr = faultBrMap[tx.id];
      const isFaultPath = fBr && fBr.i_fault_ka > 0.2;
      const brLf = lfBrMap[tx.id];
      const energized = tx.online && brLf && brLf.current_a > 0.1;

      ctx.strokeStyle = isFaultPath ? T.fault : (energized ? T.ink : T.ink3);
      ctx.lineWidth = isFaultPath ? 3.0 : 1.8;
      ctx.beginPath();
      ctx.moveTo(x, g1.by);
      ctx.lineTo(x, ym - 17);
      ctx.moveTo(x, ym + 17);
      ctx.lineTo(x, g2.by);
      ctx.stroke();

      // IEC 60617 interlocking circles
      ctx.fillStyle = T.sheet;
      ctx.beginPath(); ctx.arc(x, ym - 7, 11, 0, Math.PI * 2); ctx.fill(); ctx.stroke();
      ctx.beginPath(); ctx.arc(x, ym + 7, 11, 0, Math.PI * 2); ctx.fill(); ctx.stroke();

      // Animated current pulse
      if (isFaultPath || energized) {
        const py = g1.by + ((g2.by - g1.by) * this.phase);
        ctx.fillStyle = isFaultPath ? T.fault : T.copper;
        ctx.beginPath();
        ctx.arc(x, py, isFaultPath ? 4.5 : 3.0, 0, Math.PI * 2);
        ctx.fill();
      }

      // Main ACB symbol just above LVMDP
      const mainBrk = net.breakers.find((b) => b.id === "BRK_ACB_MAIN");
      if (mainBrk) {
        this._drawBreaker(ctx, x, g2.by - 20, mainBrk, T, isFaultPath);
      }

      ctx.fillStyle = T.ink;
      ctx.font = "600 11px var(--font-mono, monospace)";
      ctx.fillText(`${tx.name} · ${tx.rated_kva.toFixed(0)}kVA ${tx.vector_group}`, x + 18, ym - 2);
      ctx.fillStyle = isFaultPath ? T.fault : T.ink2;
      ctx.font = "500 10px var(--font-mono, monospace)";
      const statTxt = isFaultPath
        ? `FAULT FLOW: ${fBr.i_fault_ka.toFixed(2)} kA`
        : `${brLf ? brLf.loading_pct.toFixed(1) : "0.0"}% load · ${brLf ? brLf.p_from_kw.toFixed(0) : "0"} kW`;
      ctx.fillText(statTxt, x + 18, ym + 12);
    }

    // 3. Cables & Outgoing Breakers
    for (const c of net.cables) {
      const g1 = busGeom[c.from_bus];
      const g2 = busGeom[c.to_bus];
      if (!g1 || !g2) continue;
      const x = g2.bx;
      const brk = net.breakers.find((b) => b.branch_id === c.id);
      const closed = c.online && (!brk || brk.closed);
      const fBr = faultBrMap[c.id];
      const isFaultPath = fBr && fBr.i_fault_ka > 0.2;
      const brLf = lfBrMap[c.id];

      ctx.strokeStyle = isFaultPath ? T.fault : (closed ? T.ink : T.ink3);
      ctx.lineWidth = isFaultPath ? 3.2 : (closed ? 1.8 : 1.2);
      if (!closed) ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(x, g1.by);
      ctx.lineTo(x, g2.by);
      ctx.stroke();
      ctx.setLineDash([]);

      if (closed && (isFaultPath || (brLf && brLf.current_a > 0.5))) {
        const py = g1.by + ((g2.by - g1.by) * this.phase);
        ctx.fillStyle = isFaultPath ? T.fault : T.copper;
        ctx.beginPath();
        ctx.arc(x, py, isFaultPath ? 4.5 : 3.0, 0, Math.PI * 2);
        ctx.fill();
      }

      if (brk) {
        this._drawBreaker(ctx, x, g1.by + 28, brk, T, isFaultPath);
      }

      const midY = (g1.by + g2.by) * 0.5 + 10;
      ctx.fillStyle = isFaultPath ? T.fault : T.ink2;
      ctx.font = "500 10px var(--font-mono, monospace)";
      ctx.fillText(`${c.parallel_runs}×${c.area_mm2}mm² ${c.material} ${c.length_m}m`, x + 9, midY);
      if (isFaultPath) {
        ctx.font = "700 10px var(--font-mono, monospace)";
        ctx.fillText(`⚡ ${fBr.i_fault_ka.toFixed(2)} kA`, x + 9, midY + 13);
      } else if (brLf && closed) {
        ctx.fillStyle = brLf.cable_compliant ? T.ok : T.fault;
        ctx.fillText(`${brLf.current_a.toFixed(0)}A (${brLf.loading_pct.toFixed(0)}%)`, x + 9, midY + 13);
      }
    }

    // 4. Capacitor Bank on LVMDP — positioned cleanly in open bay between feeder 1 & feeder 2
    for (const cap of net.capacitors) {
      const g = busGeom[cap.bus_id];
      if (!g) continue;
      const childXs = net.cables
        .filter((c) => c.from_bus === cap.bus_id)
        .map((c) => busGeom[c.to_bus]?.bx)
        .filter((v) => v !== undefined)
        .sort((a, b) => a - b);
      const cx = childXs.length >= 2 ? (childXs[0] + childXs[1]) * 0.5 : g.x1 + 26;
      const cy = g.by + 22;
      const on = cap.active_kvar > 0.1;
      ctx.strokeStyle = on ? T.ok : T.ink3;
      ctx.lineWidth = 1.6;
      ctx.beginPath();
      ctx.moveTo(cx, g.by);
      ctx.lineTo(cx, cy);
      ctx.moveTo(cx - 9, cy); ctx.lineTo(cx + 9, cy);
      ctx.moveTo(cx - 9, cy + 5); ctx.lineTo(cx + 9, cy + 5);
      ctx.moveTo(cx, cy + 5); ctx.lineTo(cx, cy + 13);
      ctx.moveTo(cx - 6, cy + 13); ctx.lineTo(cx + 6, cy + 13);
      ctx.stroke();

      ctx.fillStyle = on ? T.ok : T.ink3;
      ctx.font = "600 10px var(--font-mono, monospace)";
      ctx.textAlign = "center";
      ctx.fillText(`CAP ${cap.active_kvar.toFixed(0)}kVAR`, cx, cy + 26);
      ctx.fillStyle = T.ink3;
      ctx.fillText(`p=${cap.detuning_pct.toFixed(0)}%`, cx, cy + 37);
      ctx.textAlign = "left";
    }

    // 5. Loads below sub-buses
    const loadCountByBus = {};
    for (const ld of net.loads) loadCountByBus[ld.bus_id] = (loadCountByBus[ld.bus_id] || 0) + 1;
    const loadSeen = {};
    for (const ld of net.loads) {
      const g = busGeom[ld.bus_id];
      if (!g) continue;
      const tot = loadCountByBus[ld.bus_id];
      const idx = loadSeen[ld.bus_id] || 0;
      loadSeen[ld.bus_id] = idx + 1;
      const lx = g.bx + (tot > 1 ? (idx - (tot - 1) * 0.5) * 34 : 0);
      const ly = g.by + 26;
      const bFlow = lfBusMap[ld.bus_id];
      const on = bFlow && bFlow.energized;

      ctx.strokeStyle = on ? T.ink2 : T.ink3;
      ctx.lineWidth = 1.5;
      ctx.beginPath();
      ctx.moveTo(lx, g.by);
      ctx.lineTo(lx, ly - (ld.is_motor ? 9 : 0));
      ctx.stroke();

      if (ld.is_motor) {
        ctx.fillStyle = T.sheet;
        ctx.beginPath();
        ctx.arc(lx, ly, 10, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = T.ink;
        ctx.font = "700 10px var(--font-mono, monospace)";
        ctx.textAlign = "center";
        ctx.fillText("M", lx, ly + 3.5);
        ctx.textAlign = "left";
      } else {
        ctx.beginPath();
        ctx.moveTo(lx - 5, ly - 5); ctx.lineTo(lx, ly + 2); ctx.lineTo(lx + 5, ly - 5);
        ctx.stroke();
      }
    }

    // 6. Busbars (Drawn on top for crisp copper visual hierarchy)
    for (const bus of net.buses) {
      const g = busGeom[bus.id];
      const bf = lfBusMap[bus.id];
      const sc = scMap[bus.id];
      const af = afMap[bus.id];
      const fv = faultVMap[bus.id];
      const isSelected = bus.id === this.selectedBusId;
      const isFaulted = fault && fault.fault_bus_id === bus.id;

      this.hitBuses.push({ id: bus.id, x1: g.x1, x2: g.x2, y: g.by });

      // Selection halo
      if (isSelected || isFaulted) {
        ctx.strokeStyle = isFaulted ? T.fault : T.copper;
        ctx.lineWidth = 1.5;
        ctx.setLineDash([4, 3]);
        ctx.strokeRect(g.x1 - 6, g.by - 10, g.x2 - g.x1 + 12, 20);
        ctx.setLineDash([]);
      }

      // Solid Busbar
      let barColor = !bf?.energized ? T.ink3 : T.copper;
      if (isFaulted) barColor = T.fault;
      else if (fv && fv.v_sag_pct > 40) barColor = T.warn;

      ctx.strokeStyle = barColor;
      ctx.lineWidth = g.isMain ? 5.5 : 4.5;
      ctx.lineCap = "round";
      ctx.beginPath();
      ctx.moveTo(g.x1, g.by);
      ctx.lineTo(g.x2, g.by);
      ctx.stroke();
      ctx.lineCap = "butt";

      // Fault lightning burst pill positioned cleanly above bus label
      if (isFaulted) {
        const pulseR = 8 + Math.sin(this.phase * Math.PI * 2) * 2.5;
        ctx.fillStyle = "rgba(196, 43, 43, 0.22)";
        ctx.beginPath();
        ctx.arc(g.bx, g.by, pulseR + 4, 0, Math.PI * 2);
        ctx.fill();
        const badgeTxt = `⚡ ${fault.fault_type} ${fault.i_fault_ka.toFixed(2)} kA`;
        ctx.font = "700 10.5px var(--font-mono, monospace)";
        const tw = ctx.measureText(badgeTxt).width + 12;
        const py = g.by - 40;
        ctx.fillStyle = T.fault;
        ctx.fillRect(g.bx - tw * 0.5, py, tw, 17);
        ctx.fillStyle = "#ffffff";
        ctx.textAlign = "center";
        ctx.fillText(badgeTxt, g.bx, py + 12);
        ctx.textAlign = "left";
      }

      // Bus labels
      ctx.fillStyle = T.ink;
      ctx.font = "700 11px var(--font-sans, sans-serif)";
      const lblX = g.isMain ? g.x1 : g.x1;
      const lblY = g.isMain ? g.by - 22 : g.by - 11;
      ctx.fillText(bus.name, lblX, lblY);

      ctx.font = "600 10px var(--font-mono, monospace)";
      const vTxt = fv
        ? `Vf=${fv.v_fault_pu.toFixed(3)}pu (-${fv.v_sag_pct.toFixed(0)}%)`
        : (bf?.energized ? `${bf.v_pu.toFixed(4)}pu (-${bf.v_drop_pct.toFixed(2)}%)` : "OFF");
      const ikTxt = sc?.energized ? `Ik3=${sc.ik3_max_ka.toFixed(1)}kA` : "";
      const ppeTxt = af && af.ppe_category > 0 ? `CAT${af.ppe_category}` : "";

      ctx.fillStyle = fv && fv.v_sag_pct > 25 ? T.fault : (bf?.v_drop_compliant ? T.ink2 : T.warn);
      const subY = g.isMain ? g.by - 9 : g.by + 15;
      ctx.fillText(`${vTxt}  ${ikTxt}  ${ppeTxt}`, lblX, subY);
    }
  }

  _drawBreaker(ctx, cx, cy, brk, T, isFaultPath) {
    this.hitBreakers.push({ id: brk.id, cx, cy });
    ctx.fillStyle = T.sheet;
    ctx.strokeStyle = !brk.closed ? T.warn : (isFaultPath ? T.fault : T.copper);
    ctx.lineWidth = 1.8;
    ctx.fillRect(cx - 7, cy - 7, 14, 14);
    ctx.strokeRect(cx - 7, cy - 7, 14, 14);

    if (brk.closed) {
      ctx.beginPath();
      ctx.moveTo(cx - 4, cy - 4); ctx.lineTo(cx + 4, cy + 4);
      ctx.moveTo(cx - 4, cy + 4); ctx.lineTo(cx + 4, cy - 4);
      ctx.stroke();
    } else {
      ctx.beginPath();
      ctx.moveTo(cx, cy + 5);
      ctx.lineTo(cx + 5, cy - 4);
      ctx.stroke();
    }
  }
}
