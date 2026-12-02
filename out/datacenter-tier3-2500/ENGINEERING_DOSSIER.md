# VoltKernel Engineering Study Dossier — 2500 kVA Tier-III Data Center Power Train

- **Kernel**: `volt-core v0.1.0` (`#![forbid(unsafe_code)]`, 0 external deps, solved in `385 us`)
- **Standards**: `PUIL 2020 / IEC 60909 / IEEE 1584` | **Frequency**: `50 Hz`
- **Newton-Raphson Load Flow**: `3 iterations`, max mismatch `6.934e-13 p.u.`, Total Load `945.80 kW`, Losses `8.56 kW`, Plant PF `0.9672`

## 1. Bus Voltage & IEC 60909 Short-Circuit Summary

| Bus | Vnom (kV) | V (p.u.) | Drop (%) | Ik3 max (kA) | Ik2 (kA) | Ik1 (kA) | ip (kA) | R/X | PPE Cat | E (cal/cm²) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 20kV MV Incoming Cubicle | 20.00 | 1.0000 | 0.00% | 7.22 | 6.25 | 7.19 | 17.28 | 0.125 | CAT 0 | 0.89 |
| 400V DC Main MSB-A | 0.40 | 0.9906 | 0.94% | 51.60 | 44.69 | 55.14 | 122.93 | 0.130 | CAT 3 | 12.13 |
| CRAC Chiller MCC-A | 0.40 | 0.9866 | 1.34% | 37.47 | 32.45 | 31.78 | 73.26 | 0.332 | CAT 0 | 0.25 |
| UPS-01 500kVA Output | 0.40 | 0.9847 | 1.53% | 35.58 | 30.81 | 29.34 | 68.14 | 0.359 | CAT 0 | 0.21 |
| IT Rack PDU-A1/A2 | 0.40 | 0.9831 | 1.69% | 32.81 | 28.41 | 25.65 | 58.40 | 0.471 | CAT 0 | 0.20 |
| BMS & NOC Control | 0.40 | 0.9841 | 1.59% | 17.93 | 15.53 | 11.04 | 26.26 | 1.379 | CAT 0 | 0.17 |

## 2. PUIL 2020 Feeder Loading & Losses

| Branch | Type | P (kW) | I (A) | Iz / Ir (A) | Loading (%) | Loss (kW) | Min PE (mm²) | Status |
|---|---|---:|---:|---:|---:|---:|---:|---|
| TX-DC1 2500kVA | TRANSFORMER | 954.4 | 1424.2 | 3608.4 | 39.5% | 3.27 | 0 | PASS |
| Feeder MCC-01 | CABLE | 229.4 | 391.7 | 1080.1 | 36.3% | 0.86 | 120 | PASS |
| Feeder SDP-02 CNC | CABLE | 346.2 | 525.9 | 1080.1 | 48.7% | 1.83 | 120 | PASS |
| Feeder SDP-03 Welding | CABLE | 298.5 | 458.1 | 913.3 | 50.2% | 2.08 | 95 | PASS |
| Feeder DB-04 Light/UPS | CABLE | 77.0 | 118.1 | 192.8 | 61.3% | 0.52 | 35 | PASS |

## 3. Protection Coordination (TCC Selectivity Matrix)

| Downstream | Upstream | Ik3 (kA) | Margin (ms) | Status | Detail |
|---|---|---:|---:|---|---|
| ACB-DC 4000A | MV Relay 50/51 | 51.60 | +321 | `PASS_TOTAL` | Full selectivity up to 51.60 kA (min margin +321 ms) |
| MCCB-01 CRAC 800A | ACB-DC 4000A | 37.47 | +230 | `PASS_TOTAL` | Full selectivity up to 37.47 kA (min margin +230 ms) |
| MCCB-02 UPS 1000A | ACB-DC 4000A | 35.58 | +230 | `PASS_TOTAL` | Full selectivity up to 35.58 kA (min margin +230 ms) |
| MCCB-03 PDU 800A | ACB-DC 4000A | 32.81 | +230 | `PASS_TOTAL` | Full selectivity up to 32.81 kA (min margin +230 ms) |
| MCCB-04 BMS 250A | ACB-DC 4000A | 17.93 | +230 | `PASS_TOTAL` | Full selectivity up to 17.93 kA (min margin +230 ms) |

## 4. Motor Starting Voltage Dip & IEEE 519 Harmonics

- **160kW Centrifugal Chiller** (`VFD`): Terminal Dip `0.07%` (`V_start=0.986 p.u.`), Main Bus Dip `0.01%`, Starting Torque `100.0%` -> `PASS`
- **90kW CRAC Fan Array** (`VFD`): Terminal Dip `0.07%` (`V_start=0.986 p.u.`), Main Bus Dip `0.02%`, Starting Torque `100.0%` -> `PASS`
- **Harmonics @ 400V DC Main MSB-A**: `THD_V = 2.11%` (limit `8.0%`), `TDD_I = 6.72%`, `h_r = 3.68` (`184 Hz`, `p=7%`) -> IEEE 519 COMPLIANT: THD_V 2.11% <= 8.0%, resonance safe at h_r=3.68 (184 Hz, p=7%).

## 5. Switchroom 3D Equipment & Cable Tray Z-Zone Checks

- `[PASS]` **SR-BOUNDS**: All 6 switchgear/panel enclosures sit within 10000x5600 mm switchroom envelope (>=200 mm wall clearance).
- `[PASS]` **SR-CLASH**: 0 hard 3D equipment footprint clashes verified.
- `[PASS]` **SR-AISLE**: Front maintenance aisle 4000 mm vs IEC 61439 minimum 1500 mm.
- `[PASS]` **SR-TRAY-Z**: Overhead Power vs Control cable tray Z-separation 450 mm (Control Z=+2200 mm, min 300 mm).
