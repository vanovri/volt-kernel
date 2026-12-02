# VoltKernel Engineering Study Dossier — 1600 kVA Industrial Manufacturing Plant

- **Kernel**: `volt-core v0.1.0` (`#![forbid(unsafe_code)]`, 0 external deps, solved in `439 us`)
- **Standards**: `PUIL 2020 / IEC 60909 / IEEE 1584` | **Frequency**: `50 Hz`
- **Newton-Raphson Load Flow**: `3 iterations`, max mismatch `5.185e-14 p.u.`, Total Load `509.85 kW`, Losses `5.66 kW`, Plant PF `0.9826`

## 1. Bus Voltage & IEC 60909 Short-Circuit Summary

| Bus | Vnom (kV) | V (p.u.) | Drop (%) | Ik3 max (kA) | Ik2 (kA) | Ik1 (kA) | ip (kA) | R/X | PPE Cat | E (cal/cm²) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20kV MV Incoming Cubicle | 20.00 | 1.0000 | 0.00% | 7.22 | 6.25 | 7.19 | 17.28 | 0.125 | CAT 0 | 0.89 |
| 400V Main LVMDP Bus | 0.40 | 0.9936 | 0.64% | 37.40 | 32.39 | 39.41 | 87.03 | 0.150 | CAT 1 | 2.03 |
| MCC-01 Chiller & Compressor | 0.40 | 0.9901 | 0.99% | 28.93 | 25.05 | 25.07 | 55.46 | 0.357 | CAT 0 | 0.20 |
| SDP-02 CNC & VFD Line | 0.40 | 0.9852 | 1.48% | 20.29 | 17.57 | 14.65 | 33.48 | 0.633 | CAT 0 | 0.13 |
| SDP-03 Welding & Press | 0.40 | 0.9826 | 1.74% | 17.52 | 15.18 | 11.90 | 27.32 | 0.825 | CAT 0 | 0.12 |
| DB-04 Lighting & UPS | 0.40 | 0.9864 | 1.36% | 13.21 | 11.44 | 8.07 | 19.23 | 1.555 | CAT 0 | 0.13 |

## 2. PUIL 2020 Feeder Loading & Losses

| Branch | Type | P (kW) | I (A) | Iz / Ir (A) | Loading (%) | Loss (kW) | Min PE (mm²) | Status |
|---|---|---:|---:|---:|---:|---:|---:|---|
| TX-01 20/0.4kV | TRANSFORMER | 515.5 | 757.3 | 2309.4 | 32.8% | 1.56 | 0 | PASS |
| Feeder MCC-01 | CABLE | 168.9 | 287.7 | 913.3 | 31.5% | 0.60 | 95 | PASS |
| Feeder SDP-02 CNC | CABLE | 153.0 | 244.2 | 398.5 | 61.3% | 1.26 | 95 | PASS |
| Feeder SDP-03 Welding | CABLE | 130.5 | 242.4 | 345.4 | 70.2% | 1.76 | 70 | PASS |
| Feeder DB-04 Light/UPS | CABLE | 61.7 | 95.3 | 150.7 | 63.2% | 0.47 | 25 | PASS |

## 3. Protection Coordination (TCC Selectivity Matrix)

| Downstream | Upstream | Ik3 (kA) | Margin (ms) | Status | Detail |
|---|---|---:|---:|---|---|
| ACB-01 Main 2500A | MV Relay 50/51 | 37.40 | +218 | `PASS_TOTAL` | Full selectivity up to 37.40 kA (min margin +218 ms) |
| MCCB-01 Chiller 630A | ACB-01 Main 2500A | 28.93 | +230 | `PASS_TOTAL` | Full selectivity up to 28.93 kA (min margin +230 ms) |
| MCCB-02 CNC 400A | ACB-01 Main 2500A | 20.29 | +230 | `PASS_TOTAL` | Full selectivity up to 20.29 kA (min margin +230 ms) |
| MCCB-03 Weld 400A | ACB-01 Main 2500A | 17.52 | +230 | `PASS_TOTAL` | Full selectivity up to 17.52 kA (min margin +230 ms) |
| MCCB-04 Light 160A | ACB-01 Main 2500A | 13.21 | +230 | `PASS_TOTAL` | Full selectivity up to 13.21 kA (min margin +230 ms) |

## 4. Motor Starting Voltage Dip & IEEE 519 Harmonics

- **110kW Screw Chiller** (`STAR_DELTA`): Terminal Dip `0.96%` (`V_start=0.981 p.u.`), Main Bus Dip `0.81%`, Starting Torque `32.0%` -> `PASS`
- **75kW Air Compressor** (`SOFT_STARTER`): Terminal Dip `1.22%` (`V_start=0.978 p.u.`), Main Bus Dip `0.95%`, Starting Torque `95.7%` -> `PASS`
- **Harmonics @ 400V Main LVMDP Bus**: `THD_V = 2.34%` (limit `8.0%`), `TDD_I = 16.14%`, `h_r = 3.58` (`179 Hz`, `p=7%`) -> IEEE 519 COMPLIANT: THD_V 2.34% <= 8.0%, resonance safe at h_r=3.58 (179 Hz, p=7%).

## 5. Switchroom 3D Equipment & Cable Tray Z-Zone Checks

- `[PASS]` **SR-BOUNDS**: All 6 switchgear/panel enclosures sit within 10000x5600 mm switchroom envelope (>=200 mm wall clearance).
- `[PASS]` **SR-CLASH**: 0 hard 3D equipment footprint clashes verified.
- `[PASS]` **SR-AISLE**: Front maintenance aisle 4000 mm vs IEC 61439 minimum 1500 mm.
- `[PASS]` **SR-TRAY-Z**: Overhead Power vs Control cable tray Z-separation 450 mm (Control Z=+2200 mm, min 300 mm).
