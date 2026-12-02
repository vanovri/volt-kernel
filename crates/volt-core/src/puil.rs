use crate::complex::Complex64;
use crate::model::{Cable, ConductorMaterial, InstallMethod, InsulationType};

/// Standard IEC 60228 / PUIL 2020 conductor cross-sections (mm²).
pub const STANDARD_AREAS_MM2: [f64; 18] = [
    1.5, 2.5, 4.0, 6.0, 10.0, 16.0, 25.0, 35.0, 50.0, 70.0, 95.0, 120.0, 150.0, 185.0, 240.0,
    300.0, 400.0, 500.0,
];

/// Conductor AC impedance and thermal parameters per PUIL 2020 / IEC 60364-5-52 / IEC 60228.
#[derive(Debug, Clone)]
pub struct CableElectricalParams {
    pub r1_ohm_per_km: f64,
    pub x1_ohm_per_km: f64,
    pub r0_ohm_per_km: f64,
    pub x0_ohm_per_km: f64,
    /// Total effective positive-sequence impedance (Ohm) accounting for length & parallel runs
    pub z1_ohm: Complex64,
    /// Total effective zero-sequence impedance (Ohm)
    pub z0_ohm: Complex64,
    /// Base ampacity I0 per conductor (A) at reference temperature (30C air / 20C soil)
    pub base_ampacity_a: f64,
    /// Temperature correction factor kt
    pub kt_factor: f64,
    /// Total derated ampacity Iz (A) including parallel runs
    pub derated_ampacity_a: f64,
    /// Adiabatic thermal constant k (A·s^0.5 / mm²) per IEC 60364-4-43 Table 43A
    pub thermal_k: f64,
    /// Adiabatic I²t withstand energy (A²·s) for all parallel runs combined
    pub i2t_withstand_a2s: f64,
    /// Minimum protective earth (PE) conductor area (mm²) per IEC 60364-5-54 Table 54.2
    pub min_pe_mm2: f64,
}

/// Reference copper XLPE-90C 3-loaded-conductors base ampacity I0 (A) per IEC 60364-5-52 Table B.52.3/B.52.5.
/// Indexed identically to STANDARD_AREAS_MM2.
const CU_XLPE_E: [f64; 18] = [
    26.0, 36.0, 49.0, 63.0, 86.0, 115.0, 149.0, 185.0, 225.0, 289.0, 352.0, 410.0, 473.0, 542.0,
    641.0, 741.0, 868.0, 990.0,
];

/// Reference copper PVC-70C Method E base ampacity I0 (A).
const CU_PVC_E: [f64; 18] = [
    22.0, 30.0, 40.0, 52.0, 71.0, 96.0, 119.0, 147.0, 179.0, 229.0, 278.0, 322.0, 371.0, 424.0,
    500.0, 576.0, 668.0, 760.0,
];

/// Lookup nearest standard table index for a given conductor area.
fn area_index(area_mm2: f64) -> usize {
    let mut best_i = 0usize;
    let mut best_d = f64::INFINITY;
    for (i, &a) in STANDARD_AREAS_MM2.iter().enumerate() {
        let d = (a - area_mm2).abs();
        if d < best_d {
            best_d = d;
            best_i = i;
        }
    }
    best_i
}

/// IEC 60228 Class 2 DC resistance at 20°C (Ohm/km).
fn r20_ohm_per_km(area_mm2: f64, mat: ConductorMaterial) -> f64 {
    // Copper standard resistivity rho_20 = 0.0178 Ohm·mm²/m (Class 2 stranded IEC 60228)
    // Aluminum standard resistivity rho_20 = 0.0290 Ohm·mm²/m
    let rho = match mat {
        ConductorMaterial::Copper => 18.1,
        ConductorMaterial::Aluminum => 29.4,
    };
    rho / area_mm2.max(1.0)
}

/// Typical 50 Hz LV/MV cable inductive reactance X1 (Ohm/km).
fn x1_ohm_per_km(area_mm2: f64, freq_hz: f64) -> f64 {
    let x50 = if area_mm2 <= 16.0 {
        0.100
    } else if area_mm2 <= 50.0 {
        0.088
    } else if area_mm2 <= 150.0 {
        0.082
    } else {
        0.078
    };
    x50 * (freq_hz / 50.0)
}

/// Method scaling relative to Method E (perforated tray, multi-core, IEC 60364-5-52).
fn method_multiplier(method: InstallMethod) -> f64 {
    match method {
        InstallMethod::B1 => 0.78,
        InstallMethod::B2 => 0.73,
        InstallMethod::C => 0.94,
        InstallMethod::D => 0.88, // Direct buried / duct in soil (20C ground ref)
        InstallMethod::E => 1.00,
        InstallMethod::F => 1.06, // Trefoil single-core in free air / ladder
    }
}

/// Ambient temperature correction factor kt per IEC 60364-5-52 Table B.52.14/15.
pub fn temp_correction_kt(insulation: InsulationType, method: InstallMethod, ambient_c: f64) -> f64 {
    let t_max = match insulation {
        InsulationType::Xlpe90 => 90.0,
        InsulationType::Pvc70 => 70.0,
    };
    let t_ref = match method {
        InstallMethod::D => 20.0, // Ground reference temperature 20C per IEC/PUIL Method D
        _ => 30.0,                // Air reference temperature 30C
    };
    if ambient_c >= t_max - 2.0 {
        return 0.1;
    }
    ((t_max - ambient_c) / (t_max - t_ref)).sqrt().clamp(0.25, 1.25)
}

/// Adiabatic short-circuit thermal constant k per IEC 60364-4-43 Table 43A.
pub fn adiabatic_k(mat: ConductorMaterial, ins: InsulationType) -> f64 {
    match (mat, ins) {
        (ConductorMaterial::Copper, InsulationType::Xlpe90) => 143.0,
        (ConductorMaterial::Copper, InsulationType::Pvc70) => 115.0,
        (ConductorMaterial::Aluminum, InsulationType::Xlpe90) => 94.0,
        (ConductorMaterial::Aluminum, InsulationType::Pvc70) => 76.0,
    }
}

/// Minimum protective earth conductor cross-section per IEC 60364-5-54 Table 54.2.
pub fn min_pe_conductor_mm2(phase_area_mm2: f64) -> f64 {
    if phase_area_mm2 <= 16.0 {
        phase_area_mm2
    } else if phase_area_mm2 <= 35.0 {
        16.0
    } else {
        let half = phase_area_mm2 * 0.5;
        *STANDARD_AREAS_MM2
            .iter()
            .find(|&&a| a >= half)
            .unwrap_or(&half)
    }
}

/// Compute full electrical & PUIL 2020 compliance parameters for a cable feeder.
pub fn compute_cable_params(cable: &Cable, freq_hz: f64) -> CableElectricalParams {
    let idx = area_index(cable.area_mm2);
    let cu_base = match cable.insulation {
        InsulationType::Xlpe90 => CU_XLPE_E[idx],
        InsulationType::Pvc70 => CU_PVC_E[idx],
    };
    let mat_scale = match cable.material {
        ConductorMaterial::Copper => 1.0,
        ConductorMaterial::Aluminum => 0.78,
    };
    let base_ampacity_a = (cu_base * mat_scale * method_multiplier(cable.method)).round();
    let kt_factor = temp_correction_kt(cable.insulation, cable.method, cable.ambient_c);
    let soil_f = if cable.method == InstallMethod::D {
        cable.soil_factor
    } else {
        1.0
    };
    let runs = cable.parallel_runs.max(1) as f64;
    let derated_ampacity_a = base_ampacity_a * kt_factor * cable.grouping_factor * soil_f * runs;

    // Operating temperature resistance correction (IEC 60909 / IEC 60364)
    let r20 = r20_ohm_per_km(cable.area_mm2, cable.material);
    let alpha = match cable.material {
        ConductorMaterial::Copper => 0.00393,
        ConductorMaterial::Aluminum => 0.00403,
    };
    let t_op = match cable.insulation {
        InsulationType::Xlpe90 => 90.0,
        InsulationType::Pvc70 => 70.0,
    };
    // Skin/proximity AC factor ~1.02 for large conductors >= 150 mm²
    let skin_factor = if cable.area_mm2 >= 150.0 { 1.02 } else { 1.00 };
    let r1_ohm_per_km = r20 * (1.0 + alpha * (t_op - 20.0)) * skin_factor;
    let x1_ohm_per_km = x1_ohm_per_km(cable.area_mm2, freq_hz);

    // Zero-sequence impedance ratios for 4-core/3C+N LV cables per IEC 60909-2
    let r0_ohm_per_km = r1_ohm_per_km * 3.5;
    let x0_ohm_per_km = x1_ohm_per_km * 3.2;

    let km = cable.length_m / 1000.0;
    let z1_ohm = Complex64::new(r1_ohm_per_km * km / runs, x1_ohm_per_km * km / runs);
    let z0_ohm = Complex64::new(r0_ohm_per_km * km / runs, x0_ohm_per_km * km / runs);

    let thermal_k = adiabatic_k(cable.material, cable.insulation);
    let ks_total = thermal_k * cable.area_mm2 * runs;
    let i2t_withstand_a2s = ks_total * ks_total;

    CableElectricalParams {
        r1_ohm_per_km,
        x1_ohm_per_km,
        r0_ohm_per_km,
        x0_ohm_per_km,
        z1_ohm,
        z0_ohm,
        base_ampacity_a,
        kt_factor,
        derated_ampacity_a,
        thermal_k,
        i2t_withstand_a2s,
        min_pe_mm2: min_pe_conductor_mm2(cable.area_mm2),
    }
}

/// Cable operating temperature resistance at 20°C (used for IEC 60909 MAX short-circuit current).
pub fn cable_z_at_20c(cable: &Cable, freq_hz: f64) -> (Complex64, Complex64) {
    let r20 = r20_ohm_per_km(cable.area_mm2, cable.material);
    let x1 = x1_ohm_per_km(cable.area_mm2, freq_hz);
    let runs = cable.parallel_runs.max(1) as f64;
    let km = cable.length_m / 1000.0;
    let z1 = Complex64::new(r20 * km / runs, x1 * km / runs);
    let z0 = Complex64::new(r20 * 3.5 * km / runs, x1 * 3.2 * km / runs);
    (z1, z0)
}
