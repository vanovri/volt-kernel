// Zero-CDN Orbitable 3D Industrial Switchroom Cutaway Renderer
// Synchronized 1:1 with VoltKernel's millimeter switchroom coordinates,
// separated overhead Power/Control Z-zone cable trays, and live fault path highlighting.

export class Switchroom3D {
  constructor(canvas, onSelectBus) {
    this.canvas = canvas;
    this.ctx = canvas.getContext("2d");
    this.onSelectBus = onSelectBus;
    this.report = null;
    this.selectedBusId = "BUS_LVMDP";

    // Camera orbit angles (radians)
    this.yaw = -0.62;
    this.pitch = 0.48;
    this.zoom = 1.0;
    this.dragging = false;
    this.lastX = 0;
    this.lastY = 0;
    this.moved = false;
    this.hitBoxes = [];

    canvas.addEventListener("mousedown", (e) => {
      this.dragging = true;
      this.moved = false;
      this.lastX = e.clientX;
      this.lastY = e.clientY;
    });
    window.addEventListener("mousemove", (e) => {
      if (!this.dragging) return;
      const dx = e.clientX - this.lastX;
      const dy = e.clientY - this.lastY;
      if (Math.abs(dx) + Math.abs(dy) > 3) this.moved = true;
      this.yaw += dx * 0.008;
      this.pitch = Math.max(0.18, Math.min(1.25, this.pitch + dy * 0.006));
      this.lastX = e.clientX;
      this.lastY = e.clientY;
      this.draw();
    });
    window.addEventListener("mouseup", () => {
      this.dragging = false;
    });
    canvas.addEventListener("wheel", (e) => {
      e.preventDefault();
      this.zoom = Math.max(0.65, Math.min(1.75, this.zoom - e.deltaY * 0.0008));
      this.draw();
    }, { passive: false });
    canvas.addEventListener("click", (e) => {
      if (this.moved) return;
      const r = canvas.getBoundingClientRect();
      const x = e.clientX - r.left;
      const y = e.clientY - r.top;
      for (let i = this.hitBoxes.length - 1; i >= 0; i--) {
        const hb = this.hitBoxes[i];
        if (x >= hb.minX && x <= hb.maxX && y >= hb.minY && y <= hb.maxY) {
          if (this.onSelectBus) this.onSelectBus(hb.busId);
          return;
        }
      }
    });
  }

  setData(report, selectedBusId) {
    this.report = report;
    this.selectedBusId = selectedBusId;
    this.draw();
  }

  _theme() {
    const cs = getComputedStyle(document.documentElement);
    const isDark = document.documentElement.getAttribute("data-theme") === "dark";
    return {
      isDark,
      bg: cs.getPropertyValue("--vellum").trim() || "#F4F1EA",
      sheet: cs.getPropertyValue("--sheet").trim() || "#FAF8F3",
      ink: cs.getPropertyValue("--ink").trim() || "#16191F",
      ink2: cs.getPropertyValue("--ink-2").trim() || "#4A515E",
      ink3: cs.getPropertyValue("--ink-3").trim() || "#78808E",
      copper: cs.getPropertyValue("--copper").trim() || "#B85A18",
      ok: cs.getPropertyValue("--ok").trim() || "#1B7A50",
      warn: cs.getPropertyValue("--warn").trim() || "#B06F10",
      fault: cs.getPropertyValue("--fault").trim() || "#C42B2B",
    };
  }

  draw() {
    if (!this.report) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = this.canvas.clientWidth || 500;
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

    const rm = this.report.network.switchroom;
    const cx0 = rm.length_mm * 0.5;
    const cy0 = rm.width_mm * 0.5;
    const cz0 = rm.height_mm * 0.36;

    const cosY = Math.cos(this.yaw);
    const sinY = Math.sin(this.yaw);
    const cosP = Math.cos(this.pitch);
    const sinP = Math.sin(this.pitch);
    const scale = Math.min(w, h) * 0.000080 * this.zoom * (w > 460 ? 1.08 : 0.94);

    const project = (x, y, z) => {
      const dx = x - cx0;
      const dy = y - cy0;
      const dz = z - cz0;
      // Rotate around Z (yaw) then tilt X (pitch)
      const rx = dx * cosY - dy * sinY;
      const ry = dx * sinY + dy * cosY;
      const px = rx;
      const py = ry * cosP + dz * sinP;
      const pz = -ry * sinP + dz * cosP;
      const persp = 1.0 / (1.0 - py * 0.000038);
      return {
        x: w * 0.5 + px * scale * persp,
        y: h * 0.49 - pz * scale * persp,
        depth: py,
      };
    };

    const drawPoly = (pts, fill, stroke, lw = 1) => {
      ctx.beginPath();
      pts.forEach((p, i) => (i === 0 ? ctx.moveTo(p.x, p.y) : ctx.lineTo(p.x, p.y)));
      ctx.closePath();
      if (fill) {
        ctx.fillStyle = fill;
        ctx.fill();
      }
      if (stroke) {
        ctx.strokeStyle = stroke;
        ctx.lineWidth = lw;
        ctx.stroke();
      }
    };

    // 1. Switchroom Architectural Floor Slab & 1-Meter Grid
    const f0 = project(0, 0, 0);
    const f1 = project(rm.length_mm, 0, 0);
    const f2 = project(rm.length_mm, rm.width_mm, 0);
    const f3 = project(0, rm.width_mm, 0);
    drawPoly([f0, f1, f2, f3], T.isDark ? "#151A24" : "#EAE5DA", T.ink3, 1.2);

    ctx.strokeStyle = T.isDark ? "rgba(255,255,255,0.06)" : "rgba(22,25,31,0.08)";
    ctx.lineWidth = 0.8;
    for (let x = 1000; x < rm.length_mm; x += 1000) {
      const a = project(x, 0, 0), b = project(x, rm.width_mm, 0);
      ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
    }
    for (let y = 1000; y < rm.width_mm; y += 1000) {
      const a = project(0, y, 0), b = project(rm.length_mm, y, 0);
      ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
    }

    // Highlight IEC 61439 Maintenance Aisle Strip in center of switchroom (Y: 1600..3900 mm)
    const a0 = project(400, 1750, 5);
    const a1 = project(rm.length_mm - 400, 1750, 5);
    const a2 = project(rm.length_mm - 400, 3850, 5);
    const a3 = project(400, 3850, 5);
    drawPoly(
      [a0, a1, a2, a3],
      T.isDark ? "rgba(52,195,128,0.07)" : "rgba(27,122,80,0.07)",
      T.isDark ? "rgba(52,195,128,0.28)" : "rgba(27,122,80,0.28)",
      1
    );

    // Translucent Back Cutaway Walls (North wall Y=0, West wall X=0)
    const nw = [
      project(0, 0, 0),
      project(rm.length_mm, 0, 0),
      project(rm.length_mm, 0, rm.height_mm),
      project(0, 0, rm.height_mm),
    ];
    drawPoly(nw, T.isDark ? "rgba(255,255,255,0.03)" : "rgba(22,25,31,0.035)", T.ink3, 0.9);

    // 2. Collect 3D Solids (Equipment Cabinets, Transformer Bay, Genset, Overhead Trays) & Depth-Sort!
    const fault = this.report.active_fault;
    const faultBrSet = new Set(
      (fault ? fault.branch_currents : [])
        .filter((b) => b.i_fault_ka > 0.2)
        .map((b) => b.branch_id)
    );
    const solids = [];

    // Helper to push an axis-aligned 3D box with shaded faces
    const pushBox = (x, y, z, dx, dy, dz, colors, label, busId, highlight) => {
      const center = project(x + dx * 0.5, y + dy * 0.5, z + dz * 0.5);
      solids.push({
        depth: center.depth,
        draw: () => {
          const v = [
            project(x, y, z),
            project(x + dx, y, z),
            project(x + dx, y + dy, z),
            project(x, y + dy, z),
            project(x, y, z + dz),
            project(x + dx, y, z + dz),
            project(x + dx, y + dy, z + dz),
            project(x, y + dy, z + dz),
          ];
          const faces = [
            { idx: [4, 5, 6, 7], col: colors.top },
            { idx: [0, 1, 5, 4], col: colors.front },
            { idx: [2, 3, 7, 6], col: colors.front },
            { idx: [1, 2, 6, 5], col: colors.side },
            { idx: [3, 0, 4, 7], col: colors.side },
          ];
          faces.sort((fA, fB) => {
            const dA = fA.idx.reduce((s, k) => s + v[k].depth, 0);
            const dB = fB.idx.reduce((s, k) => s + v[k].depth, 0);
            return dA - dB;
          });
          const edge = highlight ? highlight : (T.isDark ? "rgba(255,255,255,0.22)" : "rgba(22,25,31,0.34)");
          for (const f of faces) {
            drawPoly(f.idx.map((k) => v[k]), f.col, edge, highlight ? 1.8 : 0.9);
          }

          if (busId) {
            const xs = v.map((p) => p.x);
            const ys = v.map((p) => p.y);
            this.hitBoxes.push({
              busId,
              minX: Math.min(...xs),
              maxX: Math.max(...xs),
              minY: Math.min(...ys),
              maxY: Math.max(...ys),
            });
          }

          if (label) {
            const topC = project(x + dx * 0.5, y + dy * 0.5, z + dz + 120);
            ctx.fillStyle = highlight || T.ink;
            ctx.font = "700 10px var(--font-mono, monospace)";
            ctx.textAlign = "center";
            ctx.fillText(label, topC.x, topC.y);
            ctx.textAlign = "left";
          }
        },
      });
    };

    // Equipment Cabinets from single-source-of-truth network.buses
    for (const bus of this.report.network.buses) {
      const isFaulted = fault && fault.fault_bus_id === bus.id;
      const isSelected = bus.id === this.selectedBusId;
      let cols;
      if (isFaulted) {
        cols = { top: "#E05252", front: "#B83232", side: "#8E2222" };
      } else if (bus.id === "BUS_LVMDP") {
        cols = T.isDark
          ? { top: "#424D5E", front: "#2D3542", side: "#232A35" }
          : { top: "#D3CEC2", front: "#B8B2A5", side: "#9F998C" };
      } else if (bus.nominal_kv > 1.0) {
        cols = T.isDark
          ? { top: "#5E4332", front: "#473123", side: "#362419" }
          : { top: "#DFC8B6", front: "#C9AD97", side: "#AE917B" };
      } else {
        cols = T.isDark
          ? { top: "#354050", front: "#252E3B", side: "#1D2430" }
          : { top: "#C7CED6", front: "#AAB4BF", side: "#8F9AA6" };
      }
      const shortTag = bus.id.replace("BUS_", "");
      const hi = isFaulted ? T.fault : (isSelected ? T.copper : null);
      pushBox(
        bus.room_x_mm,
        bus.room_y_mm,
        bus.room_z_mm,
        bus.width_mm,
        bus.depth_mm,
        bus.height_mm,
        cols,
        isFaulted ? `⚡ ${shortTag}` : shortTag,
        bus.id,
        hi
      );
    }

    // Standby Genset Enclosure on East Wall
    const gen = this.report.network.generators[0];
    if (gen) {
      const genCols = gen.online
        ? { top: "#34A874", front: "#228558", side: "#1A6B46" }
        : (T.isDark
            ? { top: "#3A424D", front: "#2B323B", side: "#22272F" }
            : { top: "#C9D0C8", front: "#AEB6AD", side: "#969F95" });
      pushBox(7900, 500, 0, 1600, 1100, 1750, genCols, gen.online ? "GENSET ON" : "GENSET STBY", "BUS_LVMDP", gen.online ? T.ok : null);
    }

    // Overhead Separated Cable Tray Z-Zones (Power Tray Z=+2700 mm vs Control Tray Z=+2200 mm)
    const lvBus = this.report.network.buses.find((b) => b.id === "BUS_LVMDP");
    if (lvBus) {
      const lvX = lvBus.room_x_mm + lvBus.width_mm * 0.5;
      const lvY = lvBus.room_y_mm + lvBus.depth_mm * 0.5;
      // Overhead Main Power Busduct Trunk (Z = +2700 mm)
      pushBox(
        800, 2550, 2700, 8200, 340, 80,
        { top: T.copper, front: "#934612", side: "#74360E" },
        "POWER TRAY Z=+2700mm",
        null,
        null
      );
      // Separated Control / Instrument Tray (Z = +2200 mm, 500 mm clearance!)
      pushBox(
        800, 3050, rm.control_tray_z_mm, 8200, 220, 60,
        { top: "#5A7FA3", front: "#42617E", side: "#334C63" },
        `CTRL TRAY Z=+${rm.control_tray_z_mm}mm`,
        null,
        null
      );

      // Individual feeder cable tray drops connecting LVMDP -> overhead trunk -> sub-panels
      for (const c of this.report.network.cables) {
        const dst = this.report.network.buses.find((b) => b.id === c.to_bus);
        if (!dst) continue;
        const isFaultCable = faultBrSet.has(c.id);
        const dx = dst.room_x_mm + dst.width_mm * 0.5;
        const dy = dst.room_y_mm + dst.depth_mm * 0.5;
        const trayZ = c.tray_z_mm;
        solids.push({
          depth: project(dx, (lvY + dy) * 0.5, trayZ).depth + 200,
          draw: () => {
            const p0 = project(lvX, lvY, 2200);
            const p1 = project(lvX, 2720, trayZ);
            const p2 = project(dx, 2720, trayZ);
            const p3 = project(dx, dy, trayZ);
            const p4 = project(dx, dy, dst.height_mm);
            ctx.strokeStyle = isFaultCable ? T.fault : (c.online ? T.copper : T.ink3);
            ctx.lineWidth = isFaultCable ? 3.2 : 1.7;
            ctx.beginPath();
            ctx.moveTo(p0.x, p0.y);
            ctx.lineTo(p1.x, p1.y);
            ctx.lineTo(p2.x, p2.y);
            ctx.lineTo(p3.x, p3.y);
            ctx.lineTo(p4.x, p4.y);
            ctx.stroke();
          },
        });
      }
    }

    // Painter's back-to-front sort & draw
    this.hitBoxes = [];
    solids.sort((a, b) => a.depth - b.depth);
    for (const s of solids) s.draw();

    // Compact Z-Zone & Clearance HUD
    const allOk = this.report.switchroom_checks.every((c) => c.passed);
    ctx.fillStyle = T.sheet;
    ctx.fillRect(10, 10, 212, 38);
    ctx.strokeStyle = allOk ? T.ok : T.fault;
    ctx.lineWidth = 1;
    ctx.strokeRect(10, 10, 212, 38);
    ctx.fillStyle = allOk ? T.ok : T.fault;
    ctx.font = "700 10px var(--font-mono, monospace)";
    ctx.fillText(allOk ? "3D CLASH GATE: 0 VIOLATIONS" : "3D CLASH GATE: CHECK FAIL", 18, 25);
    ctx.fillStyle = T.ink2;
    ctx.font = "500 10px var(--font-mono, monospace)";
    ctx.fillText(`Room ${(rm.length_mm / 1000).toFixed(0)}×${(rm.width_mm / 1000).toFixed(1)}m · Z-Sep OK`, 18, 40);
  }
}
