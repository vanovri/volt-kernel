# VoltKernel Engineering Study Dossier — 1000 kVA Medical Center Essential ATS System

- **Kernel**: `volt-core v0.1.0` (`#![forbid(unsafe_code)]`, 0 external deps, solved in `576 us`)
- **Standards**: `PUIL 2020 / IEC 60909 / IEEE 1584` | **Frequency**: `50 Hz`
- **Newton-Raphson Load Flow**: `3 iterations`, max mismatch `1.017e-14 p.u.`, Total Load `349.20 kW`, Losses `3.71 kW`, Plant PF `0.9839`

## 1. Bus Voltage & IEC 60909 Short-Circuit Summary

| Bus | Vnom (kV) | V (p.u.) | Drop (%) | Ik3 max (kA) | Ik2 (kA) | Ik1 (kA) | ip (kA) | R/X | PPE Cat | E (cal/cm²) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20kV MV Incoming Cubicle | 20.00 | 1.0000 | 0.00% | 7.22 | 6.25 | 7.19 | 17.28 | 0.125 | CAT 0 | 0.89 |
| 400V Main Essential ATS Bus | 0.40 | 0.9934 | 0.66% | 28.68 | 24.84 | 29.97 | 63.10 | 0.201 | CAT 1 | 1.62 |
| HVAC & Medical Chiller MCC | 0.40 | 0.9879 | 1.21% | 18.64 | 16.15 | 14.54 | 31.88 | 0.548 | CAT 0 | 0.13 |
| MRI & CT Imaging Panel | 0.40 | 0.9861 | 1.39% | 16.54 | 14.32 | 12.08 | 26.61 | 0.706 | CAT 0 | 0.11 |
| OT / ICU Isolation Panel | 0.40 | 0.9858 | 1.42% | 14.20 | 12.30 | 9.69 | 21.72 | 0.922 | CAT 0 | 0.10 |
| Ward Lighting & Nurse Call | 0.40 | 0.9877 | 1.23% | 11.37 | 9.84 | 7.04 | 16.51 | 1.641 | CAT 0 | 0.12 |

## 2. PUIL 2020 Feeder Loading & Losses

| Branch | Type | P (kW) | I (A) | Iz / Ir (A) | Loading (%) | Loss (kW) | Min PE (mm²) | Status |
|---|---|---:|---:|---:|---:|---:|---:|---|
| TX-MED 1000kVA | TRANSFORMER | 352.9 | 517.7 | 1443.4 | 35.9% | 1.31 | 0 | PASS |
| Feeder MCC-01 | CABLE | 110.1 | 187.5 | 398.5 | 47.1% | 0.63 | 95 | PASS |
| Feeder SDP-02 CNC | CABLE | 111.5 | 180.0 | 345.4 | 52.1% | 0.84 | 70 | PASS |
| Feeder SDP-03 Welding | CABLE | 86.5 | 132.2 | 296.6 | 44.6% | 0.66 | 50 | PASS |
| Feeder DB-04 Light/UPS | CABLE | 43.5 | 66.5 | 123.8 | 53.7% | 0.26 | 16 | PASS |

## 3. Protection Coordination (TCC Selectivity Matrix)

| Downstream | Upstream | Ik3 (kA) | Margin (ms) | Status | Detail |
|---|---|---:|---:|---|---|
| ACB-MED 1600A | MV Relay 50/51 | 28.68 | +159 | `PASS_TOTAL` | Full selectivity up to 28.68 kA (min margin +159 ms) |
| MCCB-01 HVAC 400A | ACB-MED 1600A | 18.64 | +230 | `PASS_TOTAL` | Full selectivity up to 18.64 kA (min margin +230 ms) |
| MCCB-02 MRI 320A | ACB-MED 1600A | 16.54 | +230 | `PASS_TOTAL` | Full selectivity up to 16.54 kA (min margin +230 ms) |
| MCCB-03 OT/ICU 250A | ACB-MED 1600A | 14.20 | +230 | `PASS_TOTAL` | Full selectivity up to 14.20 kA (min margin +230 ms) |
| MCCB-04 Ward 125A | ACB-MED 1600A | 11.37 | +230 | `PASS_TOTAL` | Full selectivity up to 11.37 kA (min margin +230 ms) |

## 4. Motor Starting Voltage Dip & IEEE 519 Harmonics

- **75kW Hospital Chiller** (`SOFT_STARTER`): Terminal Dip `1.76%` (`V_start=0.971 p.u.`), Main Bus Dip `1.20%`, Starting Torque `94.2%` -> `PASS`
- **45kW Cleanroom AHU** (`VFD`): Terminal Dip `0.11%` (`V_start=0.987 p.u.`), Main Bus Dip `0.03%`, Starting Torque `100.0%` -> `PASS`
- **Harmonics @ 400V Main Essential ATS Bus**: `THD_V = 1.27%` (limit `8.0%`), `TDD_I = 6.10%`, `h_r = 3.65` (`182 Hz`, `p=7%`) -> IEEE 519 COMPLIANT: THD_V 1.27% <= 8.0%, resonance safe at h_r=3.65 (182 Hz, p=7%).

## 5. Switchroom 3D Equipment & Cable Tray Z-Zone Checks

- `[PASS]` **SR-BOUNDS**: All 6 switchgear/panel enclosures sit within 10000x5600 mm switchroom envelope (>=200 mm wall clearance).
- `[PASS]` **SR-CLASH**: 0 hard 3D equipment footprint clashes verified.
- `[PASS]` **SR-AISLE**: Front maintenance aisle 4000 mm vs IEC 61439 minimum 1500 mm.
- `[PASS]` **SR-TRAY-Z**: Overhead Power vs Control cable tray Z-separation 450 mm (Control Z=+2200 mm, min 300 mm).
