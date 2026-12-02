# Changelog

## [1.0.0-verified-live] - 2026-12-02

### Added
- **Zero-Dependency Safe Rust Core (`volt-core`, `#![forbid(unsafe_code)]`, 0 external crates)**:
  - Polar Newton-Raphson AC Power Flow with analytical Jacobian ($J_1..J_4$) and LU partial pivoting
  - IEC 60909-0:2016 positive/negative/zero-sequence $Z_{\text{bus}}$ short-circuit solver with $K_T$, $K_G$, `Dyn11` zero-sequence isolation, peak $i_p$, and live fault-injection voltage-collapse / branch-current distribution
  - IEC 60255-151 / IEC 60947-2 / IEC 60898-1 protection coordination (TCC) curves, cable adiabatic $I^2t$ thermal withstand, pairwise selectivity matrix, and millisecond fault-clearing sequencer
  - PUIL 2020 / IEC 60364-5-52 ampacity, derating, and minimum PE Table 54.2 sizer
  - IEEE 1584-2018 Arc-Flash hazard engine (`100% I_arc` + `85% I_arc_min` coupled directly to TCC clearing time)
  - Motor starting transient voltage dip (locked-rotor admittance injection into Newton-Raphson) & IEEE 519-2022 harmonic resonance detector
  - Single-source-of-truth AutoCAD R2000 `.dxf` IEC 60617 Single-Line Diagram compiler & 3D switchroom Z-zone clash validator
  - Zero-dependency recursive-descent JSON parser (`custom_json.rs`) supporting full custom network editing & JSON import/export
- **WebAssembly Bridge (`volt-wasm`, `wasm32-unknown-unknown`)**: Raw C-ABI linear memory bridge (`vk_run_study`, `vk_run_custom_study`, `vk_export_dxf`, `vk_export_custom_dxf`) with zero `wasm-bindgen` runtime overhead.
- **Interactive Studio (`studio/`)**: Zero-CDN Light Drafting Vellum & Dark Substation Control Room workbench with live SLD canvas, Log-Log TCC plotter, orbitable 3D switchroom cutaway, and full inline Custom Topology Editor.
- **Verification**: 6/6 Rust unit tests, `cargo clippy -- -D warnings` (0 warnings), `1,000/1,000` randomized physical invariants PASS, `12/12` independent Python numerical oracle checks PASS (`rel <= 1.9e-10`), CADCraft `roundtrip` 0-drift PASS, and 5-state Playwright browser QA (`0` console errors).
