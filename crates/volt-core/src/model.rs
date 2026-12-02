/// Single-source-of-truth industrial electrical power network model.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BusKind {
    Slack,
    Pv,
    Pq,
}

impl BusKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Slack => "SLACK",
            Self::Pv => "PV",
            Self::Pq => "PQ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnclosureConfig {
    /// Vertical conductors inside a metal box/enclosure (standard switchgear/MCC).
    Vcb,
    /// Vertical conductors terminated in an insulating barrier inside a metal box.
    Vcbb,
    /// Horizontal conductors inside a metal box/enclosure.
    Hcb,
    /// Vertical conductors in open air.
    Voa,
    /// Horizontal conductors in open air.
    Hoa,
}

impl EnclosureConfig {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Vcb => "VCB",
            Self::Vcbb => "VCBB",
            Self::Hcb => "HCB",
            Self::Voa => "VOA",
            Self::Hoa => "HOA",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Bus {
    pub id: String,
    pub name: String,
    pub nominal_kv: f64,
    pub kind: BusKind,
    pub zone: String,
    /// Visual SLD schematic coordinate (normalized 0..1000 x 0..600)
    pub sld_x: f64,
    pub sld_y: f64,
    /// Physical switchroom 3D coordinate in millimeters (origin at room SW corner)
    pub room_x_mm: f64,
    pub room_y_mm: f64,
    pub room_z_mm: f64,
    pub width_mm: f64,
    pub depth_mm: f64,
    pub height_mm: f64,
    /// IEEE 1584 enclosure & working distance parameters
    pub enclosure: EnclosureConfig,
    pub gap_mm: f64,
    pub working_distance_mm: f64,
    pub box_height_mm: f64,
    pub box_width_mm: f64,
    pub box_depth_mm: f64,
    /// Voltage tolerance limit from origin (%) per PUIL 2020
    pub max_vdrop_pct: f64,
}

#[derive(Debug, Clone)]
pub struct UtilitySource {
    pub id: String,
    pub name: String,
    pub bus_id: String,
    pub sc_mva_max: f64,
    pub sc_mva_min: f64,
    pub xr_ratio: f64,
    pub x0_x1_ratio: f64,
    pub r0_x0_ratio: f64,
    pub voltage_pu: f64,
    pub online: bool,
}

#[derive(Debug, Clone)]
pub struct Generator {
    pub id: String,
    pub name: String,
    pub bus_id: String,
    pub rated_kva: f64,
    pub rated_kv: f64,
    pub pf: f64,
    pub xd_subtransient_pu: f64,
    pub x2_pu: f64,
    pub x0_pu: f64,
    pub ra_pu: f64,
    pub online: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VectorGroup {
    /// Delta HV, Grounded Wye LV (blocks HV zero-sequence, local LV ground source)
    Dyn11,
    /// Grounded Wye HV, Grounded Wye LV (passes zero-sequence)
    Ynyn0,
    /// Delta HV, Delta LV (isolated zero-sequence both sides)
    Dd0,
}

impl VectorGroup {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dyn11 => "Dyn11",
            Self::Ynyn0 => "YNyn0",
            Self::Dd0 => "Dd0",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Transformer {
    pub id: String,
    pub name: String,
    pub from_bus: String,
    pub to_bus: String,
    pub rated_kva: f64,
    pub hv_kv: f64,
    pub lv_kv: f64,
    /// Short-circuit impedance voltage uk (%)
    pub uk_pct: f64,
    /// Full-load copper loss Pcu (kW)
    pub p_cu_kw: f64,
    pub vector_group: VectorGroup,
    /// Off-nominal tap ratio on HV side (e.g. 1.00, 0.975, 1.025)
    pub tap_pu: f64,
    /// LV neutral grounding resistance (Ohm, 0.0 = solidly grounded)
    pub neutral_grounding_ohm: f64,
    pub online: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConductorMaterial {
    Copper,
    Aluminum,
}

impl ConductorMaterial {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Copper => "Cu",
            Self::Aluminum => "Al",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsulationType {
    /// XLPE 90 deg C (e.g., N2XY / NYFGbY XLPE)
    Xlpe90,
    /// PVC 70 deg C (e.g., NYY / NYM)
    Pvc70,
}

impl InsulationType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Xlpe90 => "XLPE-90C",
            Self::Pvc70 => "PVC-70C",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMethod {
    /// Enclosed in conduit on wall (single cores)
    B1,
    /// Multi-core cable in conduit on wall
    B2,
    /// Clipped direct on wall / surface
    C,
    /// Direct buried in ground / duct in soil (PUIL 2020 Method D, 20C soil ref)
    D,
    /// Free air / perforated cable tray (multi-core)
    E,
    /// Free air / cable ladder touching (single-core trefoil)
    F,
}

impl InstallMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::B1 => "B1",
            Self::B2 => "B2",
            Self::C => "C",
            Self::D => "D",
            Self::E => "E",
            Self::F => "F",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Cable {
    pub id: String,
    pub name: String,
    pub from_bus: String,
    pub to_bus: String,
    pub material: ConductorMaterial,
    pub insulation: InsulationType,
    pub method: InstallMethod,
    pub area_mm2: f64,
    pub parallel_runs: u32,
    pub length_m: f64,
    pub ambient_c: f64,
    pub grouping_factor: f64,
    pub soil_factor: f64,
    /// Elevation of overhead cable tray or underground trench in mm
    pub tray_z_mm: f64,
    pub is_control_tray: bool,
    pub online: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadKind {
    Static,
    Motor,
    NonLinearVfd,
    Ups,
    Lighting,
}

impl LoadKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Static => "STATIC",
            Self::Motor => "MOTOR",
            Self::NonLinearVfd => "VFD_NONLINEAR",
            Self::Ups => "UPS",
            Self::Lighting => "LIGHTING",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotorStartMethod {
    Dol,
    StarDelta,
    SoftStarter,
    Vfd,
}

impl MotorStartMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dol => "DOL",
            Self::StarDelta => "STAR_DELTA",
            Self::SoftStarter => "SOFT_STARTER",
            Self::Vfd => "VFD",
        }
    }

    pub fn from_str_loose(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "STAR_DELTA" | "YD" | "Y-D" => Self::StarDelta,
            "SOFT_STARTER" | "SOFT" => Self::SoftStarter,
            "VFD" | "INVERTER" => Self::Vfd,
            _ => Self::Dol,
        }
    }

    /// Locked-rotor current multiplier relative to motor rated current In.
    pub fn lrc_factor(self, dol_lrc: f64) -> f64 {
        match self {
            Self::Dol => dol_lrc,
            Self::StarDelta => (dol_lrc / 3.0).max(1.8),
            Self::SoftStarter => (dol_lrc * 0.50).clamp(2.5, 4.0),
            Self::Vfd => 1.15,
        }
    }

    pub fn start_pf(self) -> f64 {
        match self {
            Self::Dol => 0.25,
            Self::StarDelta => 0.28,
            Self::SoftStarter => 0.35,
            Self::Vfd => 0.92,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarmonicProfile {
    Linear,
    SixPulse,
    TwelvePulse,
}

impl HarmonicProfile {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Linear => "LINEAR",
            Self::SixPulse => "6_PULSE",
            Self::TwelvePulse => "12_PULSE",
        }
    }
}

#[derive(Debug, Clone)]
pub struct MotorParams {
    pub rated_kw: f64,
    pub efficiency: f64,
    pub dol_lrc_mult: f64,
    pub start_method: MotorStartMethod,
}

#[derive(Debug, Clone)]
pub struct Load {
    pub id: String,
    pub name: String,
    pub bus_id: String,
    pub kind: LoadKind,
    pub p_kw: f64,
    pub pf: f64,
    pub demand_factor: f64,
    pub harmonic_profile: HarmonicProfile,
    pub motor: Option<MotorParams>,
}

#[derive(Debug, Clone)]
pub struct CapacitorBank {
    pub id: String,
    pub name: String,
    pub bus_id: String,
    pub rated_kvar: f64,
    pub steps_total: u32,
    pub steps_active: u32,
    /// Detuning reactor percentage (0.0 = undetuned, 7.0 = 189Hz detuned, 14.0 = 134Hz)
    pub detuning_pct: f64,
}

impl CapacitorBank {
    pub fn active_kvar(&self) -> f64 {
        if self.steps_total == 0 {
            return 0.0;
        }
        let clamped = self.steps_active.min(self.steps_total);
        self.rated_kvar * (clamped as f64 / self.steps_total as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    McbB,
    McbC,
    McbD,
    MccbLsig,
    AcbLsig,
    IdmtSi,
    IdmtVi,
    IdmtEi,
}

impl DeviceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::McbB => "MCB-B",
            Self::McbC => "MCB-C",
            Self::McbD => "MCB-D",
            Self::MccbLsig => "MCCB-LSIG",
            Self::AcbLsig => "ACB-LSIG",
            Self::IdmtSi => "IDMT-SI",
            Self::IdmtVi => "IDMT-VI",
            Self::IdmtEi => "IDMT-EI",
        }
    }
}

#[derive(Debug, Clone)]
pub struct TripSettings {
    /// Long-time pickup multiplier Ir / In (typically 0.4..1.0)
    pub ir_mult: f64,
    /// Long-time delay tr at 6 * Ir (seconds)
    pub tr_s: f64,
    /// Short-time pickup multiplier Isd / Ir (typically 2.0..10.0)
    pub isd_mult: f64,
    /// Short-time delay tsd (seconds, e.g. 0.05..0.40)
    pub tsd_s: f64,
    /// Short-time I²t ramp enabled
    pub i2t_on: bool,
    /// Instantaneous pickup multiplier Ii / In (0.0 = OFF for selective ACB)
    pub ii_mult: f64,
    /// IEC 60255 Time Multiplier Setting (for IDMT relays)
    pub tms: f64,
}

#[derive(Debug, Clone)]
pub struct Breaker {
    pub id: String,
    pub name: String,
    /// ID of the branch (cable or transformer) protected by this breaker
    pub branch_id: String,
    /// Bus where this breaker is mounted (upstream side of branch)
    pub bus_id: String,
    /// Downstream bus fed through this breaker
    pub downstream_bus_id: String,
    pub kind: DeviceKind,
    pub rated_a: f64,
    /// Ultimate short-circuit breaking capacity Icu (kA)
    pub icu_ka: f64,
    pub settings: TripSettings,
    pub closed: bool,
}

#[derive(Debug, Clone)]
pub struct SwitchroomSpec {
    pub name: String,
    pub length_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub min_aisle_mm: f64,
    pub min_tray_z_sep_mm: f64,
    pub control_tray_z_mm: f64,
}

#[derive(Debug, Clone)]
pub struct PowerNetwork {
    pub id: String,
    pub title: String,
    pub standard: String,
    pub frequency_hz: f64,
    pub s_base_mva: f64,
    /// IEC 60909 LV c_max factor (1.05 for +-6% tolerance or 1.10 for +-10%)
    pub lv_c_max: f64,
    pub buses: Vec<Bus>,
    pub utilities: Vec<UtilitySource>,
    pub generators: Vec<Generator>,
    pub transformers: Vec<Transformer>,
    pub cables: Vec<Cable>,
    pub loads: Vec<Load>,
    pub capacitors: Vec<CapacitorBank>,
    pub breakers: Vec<Breaker>,
    pub switchroom: SwitchroomSpec,
}

impl PowerNetwork {
    pub fn bus_index(&self, bus_id: &str) -> Option<usize> {
        self.buses.iter().position(|b| b.id == bus_id)
    }

    pub fn bus(&self, bus_id: &str) -> Option<&Bus> {
        self.buses.iter().find(|b| b.id == bus_id)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.buses.is_empty() {
            return Err("Network has no buses".into());
        }
        let slack_count = self.buses.iter().filter(|b| b.kind == BusKind::Slack).count();
        if slack_count == 0 {
            return Err("Network requires at least one SLACK bus".into());
        }
        for tx in &self.transformers {
            if self.bus_index(&tx.from_bus).is_none() || self.bus_index(&tx.to_bus).is_none() {
                return Err(format!("Transformer {} references unknown bus", tx.id));
            }
        }
        for c in &self.cables {
            if self.bus_index(&c.from_bus).is_none() || self.bus_index(&c.to_bus).is_none() {
                return Err(format!("Cable {} references unknown bus", c.id));
            }
        }
        Ok(())
    }
}
