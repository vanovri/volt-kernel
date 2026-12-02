//! Zero-dependency recursive-descent JSON parser & PowerNetwork deserializer
//! enabling full arbitrary custom topology editing from WASM Studio and CLI.

use crate::model::*;

#[derive(Debug, Clone)]
pub enum JsonVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<JsonVal>),
    Obj(Vec<(String, JsonVal)>),
}

impl JsonVal {
    pub fn get(&self, key: &str) -> Option<&JsonVal> {
        if let JsonVal::Obj(entries) = self {
            entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
        } else {
            None
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        if let JsonVal::Str(s) = self { Some(s.as_str()) } else { None }
    }

    pub fn as_f64(&self) -> Option<f64> {
        if let JsonVal::Num(n) = self { Some(*n) } else { None }
    }

    pub fn as_bool(&self) -> Option<bool> {
        if let JsonVal::Bool(b) = self { Some(*b) } else { None }
    }

    pub fn as_arr(&self) -> Option<&[JsonVal]> {
        if let JsonVal::Arr(a) = self { Some(a.as_slice()) } else { None }
    }

    fn str_or(&self, key: &str, default: &str) -> String {
        self.get(key)
            .and_then(|v| v.as_str())
            .unwrap_or(default)
            .to_string()
    }

    fn f64_or(&self, key: &str, default: f64) -> f64 {
        self.get(key)
            .and_then(|v| v.as_f64())
            .filter(|v| v.is_finite())
            .unwrap_or(default)
    }

    fn u32_or(&self, key: &str, default: u32) -> u32 {
        self.get(key)
            .and_then(|v| v.as_f64())
            .map(|n| n.max(0.0).round() as u32)
            .unwrap_or(default)
    }

    fn bool_or(&self, key: &str, default: bool) -> bool {
        self.get(key).and_then(|v| v.as_bool()).unwrap_or(default)
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            bytes: src.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_val(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        if self.depth > 32 {
            return Err("JSON nesting depth limit exceeded".into());
        }
        match self.peek() {
            Some(b'{') => self.parse_obj(),
            Some(b'[') => self.parse_arr(),
            Some(b'"') => self.parse_str().map(JsonVal::Str),
            Some(b't') => self.expect_lit(b"true", JsonVal::Bool(true)),
            Some(b'f') => self.expect_lit(b"false", JsonVal::Bool(false)),
            Some(b'n') => self.expect_lit(b"null", JsonVal::Null),
            Some(c) if c == b'-' || c.is_ascii_digit() => self.parse_num(),
            Some(c) => Err(format!("Unexpected char '{}' at byte {}", c as char, self.pos)),
            None => Err("Unexpected EOF in JSON".into()),
        }
    }

    fn expect_lit(&mut self, lit: &[u8], val: JsonVal) -> Result<JsonVal, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("Invalid literal at byte {}", self.pos))
        }
    }

    fn parse_str(&mut self) -> Result<String, String> {
        if self.peek() != Some(b'"') {
            return Err(format!("Expected '\"' at byte {}", self.pos));
        }
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                if self.pos >= self.bytes.len() {
                    return Err("Unterminated escape in JSON string".into());
                }
                match self.bytes[self.pos] {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.pos + 4 >= self.bytes.len() {
                            return Err("Invalid \\u escape".into());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos + 1..self.pos + 5])
                            .map_err(|_| "Invalid UTF-8 in \\u escape".to_string())?;
                        let code = u32::from_str_radix(hex, 16)
                            .map_err(|_| "Invalid hex in \\u escape".to_string())?;
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                        self.pos += 4;
                    }
                    other => out.push(other as char),
                }
                self.pos += 1;
            } else {
                // Safe UTF-8 multi-byte decode
                let rest = std::str::from_utf8(&self.bytes[self.pos..])
                    .map_err(|_| "Invalid UTF-8 in JSON string".to_string())?;
                let ch = rest.chars().next().ok_or_else(|| "EOF".to_string())?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("Unterminated JSON string".into())
    }

    fn parse_num(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-') {
                self.pos += 1;
            } else {
                break;
            }
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| "Invalid UTF-8 in number".to_string())?;
        let n = s
            .parse::<f64>()
            .map_err(|_| format!("Invalid number '{}' at byte {}", s, start))?;
        Ok(JsonVal::Num(n))
    }

    fn parse_arr(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '['
        self.depth += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonVal::Arr(items));
        }
        loop {
            items.push(self.parse_val()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JsonVal::Arr(items));
                }
                _ => return Err(format!("Expected ',' or ']' at byte {}", self.pos)),
            }
        }
    }

    fn parse_obj(&mut self) -> Result<JsonVal, String> {
        self.pos += 1; // '{'
        self.depth += 1;
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Ok(JsonVal::Obj(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_str()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(format!("Expected ':' after key '{}' at byte {}", key, self.pos));
            }
            self.pos += 1;
            let val = self.parse_val()?;
            entries.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Ok(JsonVal::Obj(entries));
                }
                _ => return Err(format!("Expected ',' or '}}' at byte {}", self.pos)),
            }
        }
    }
}

pub fn parse_json(src: &str) -> Result<JsonVal, String> {
    let mut p = Parser::new(src);
    p.parse_val()
}

fn parse_bus_kind(s: &str) -> BusKind {
    match s.to_ascii_uppercase().as_str() {
        "SLACK" => BusKind::Slack,
        "PV" => BusKind::Pv,
        _ => BusKind::Pq,
    }
}

fn parse_enclosure(s: &str) -> EnclosureConfig {
    match s.to_ascii_uppercase().as_str() {
        "VCBB" => EnclosureConfig::Vcbb,
        "HCB" => EnclosureConfig::Hcb,
        "VOA" => EnclosureConfig::Voa,
        "HOA" => EnclosureConfig::Hoa,
        _ => EnclosureConfig::Vcb,
    }
}

fn parse_vector_group(s: &str) -> VectorGroup {
    match s.to_ascii_uppercase().as_str() {
        "YNYN0" => VectorGroup::Ynyn0,
        "DD0" => VectorGroup::Dd0,
        _ => VectorGroup::Dyn11,
    }
}

fn parse_conductor(s: &str) -> ConductorMaterial {
    if s.eq_ignore_ascii_case("AL") || s.eq_ignore_ascii_case("ALUMINUM") {
        ConductorMaterial::Aluminum
    } else {
        ConductorMaterial::Copper
    }
}

fn parse_insulation(s: &str) -> InsulationType {
    if s.to_ascii_uppercase().contains("PVC") {
        InsulationType::Pvc70
    } else {
        InsulationType::Xlpe90
    }
}

fn parse_method(s: &str) -> InstallMethod {
    match s.to_ascii_uppercase().as_str() {
        "B1" => InstallMethod::B1,
        "B2" => InstallMethod::B2,
        "C" => InstallMethod::C,
        "D" => InstallMethod::D,
        "F" => InstallMethod::F,
        _ => InstallMethod::E,
    }
}

fn parse_load_kind(s: &str) -> LoadKind {
    match s.to_ascii_uppercase().as_str() {
        "MOTOR" => LoadKind::Motor,
        "VFD_NONLINEAR" | "VFD" => LoadKind::NonLinearVfd,
        "UPS" => LoadKind::Ups,
        "LIGHTING" => LoadKind::Lighting,
        _ => LoadKind::Static,
    }
}

fn parse_harmonic_profile(s: &str) -> HarmonicProfile {
    match s.to_ascii_uppercase().as_str() {
        "6_PULSE" | "SIXPULSE" => HarmonicProfile::SixPulse,
        "12_PULSE" | "TWELVEPULSE" => HarmonicProfile::TwelvePulse,
        _ => HarmonicProfile::Linear,
    }
}

fn parse_device_kind(s: &str) -> DeviceKind {
    match s.to_ascii_uppercase().as_str() {
        "MCB-B" => DeviceKind::McbB,
        "MCB-C" => DeviceKind::McbC,
        "MCB-D" => DeviceKind::McbD,
        "ACB-LSIG" => DeviceKind::AcbLsig,
        "IDMT-SI" => DeviceKind::IdmtSi,
        "IDMT-VI" => DeviceKind::IdmtVi,
        "IDMT-EI" => DeviceKind::IdmtEi,
        _ => DeviceKind::MccbLsig,
    }
}

/// Deserialize a full PowerNetwork from custom topology JSON.
/// Supports both top-level network objects and `{ "network": { ... } }` envelopes.
pub fn parse_network_json(src: &str) -> Result<PowerNetwork, String> {
    let root = parse_json(src)?;
    let obj = root.get("network").unwrap_or(&root);

    let id = root.str_or("preset_id", &obj.str_or("id", "custom-plant"));
    let title = root.str_or("title", &obj.str_or("title", "Custom Industrial Power Network"));
    let standard = root.str_or("standard", &obj.str_or("standard", "PUIL 2020 / IEC 60909 / IEEE 1584"));
    let frequency_hz = root.f64_or("frequency_hz", obj.f64_or("frequency_hz", 50.0)).clamp(50.0, 60.0);
    let s_base_mva = obj.f64_or("s_base_mva", 10.0).clamp(0.1, 1000.0);
    let lv_c_max = obj.f64_or("lv_c_max", 1.05).clamp(1.05, 1.10);

    let mut buses = Vec::new();
    for b in obj.get("buses").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        let nominal_kv = b.f64_or("nominal_kv", 0.4).clamp(0.1, 150.0);
        let is_mv = nominal_kv > 1.0;
        buses.push(Bus {
            id: b.str_or("id", "BUS_X"),
            name: b.str_or("name", "Unnamed Bus"),
            nominal_kv,
            kind: parse_bus_kind(&b.str_or("kind", if is_mv { "SLACK" } else { "PQ" })),
            zone: b.str_or("zone", "LV_ZONE"),
            sld_x: b.f64_or("sld_x", 500.0),
            sld_y: b.f64_or("sld_y", 470.0),
            room_x_mm: b.f64_or("room_x_mm", 800.0),
            room_y_mm: b.f64_or("room_y_mm", 4100.0),
            room_z_mm: b.f64_or("room_z_mm", 0.0),
            width_mm: b.f64_or("width_mm", 1200.0).max(300.0),
            depth_mm: b.f64_or("depth_mm", 700.0).max(300.0),
            height_mm: b.f64_or("height_mm", 2000.0).max(800.0),
            enclosure: parse_enclosure(&b.str_or("enclosure", "VCB")),
            gap_mm: b.f64_or("gap_mm", if is_mv { 152.0 } else { 25.0 }),
            working_distance_mm: b.f64_or("working_distance_mm", if is_mv { 910.0 } else { 455.0 }),
            box_height_mm: b.f64_or("box_height_mm", if is_mv { 1143.0 } else { 508.0 }),
            box_width_mm: b.f64_or("box_width_mm", if is_mv { 762.0 } else { 508.0 }),
            box_depth_mm: b.f64_or("box_depth_mm", if is_mv { 762.0 } else { 508.0 }),
            max_vdrop_pct: b.f64_or("max_vdrop_pct", 5.0),
        });
    }

    let mut utilities = Vec::new();
    for u in obj.get("utilities").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        let sc_max = u.f64_or("sc_mva_max", 250.0).clamp(5.0, 5000.0);
        utilities.push(UtilitySource {
            id: u.str_or("id", "UTIL_1"),
            name: u.str_or("name", "Utility Grid"),
            bus_id: u.str_or("bus_id", "BUS_MV"),
            sc_mva_max: sc_max,
            sc_mva_min: u.f64_or("sc_mva_min", sc_max * 0.6).clamp(1.0, sc_max),
            xr_ratio: u.f64_or("xr_ratio", 8.0).clamp(1.0, 30.0),
            x0_x1_ratio: u.f64_or("x0_x1_ratio", 1.0).clamp(0.2, 5.0),
            r0_x0_ratio: u.f64_or("r0_x0_ratio", 0.2).clamp(0.05, 2.0),
            voltage_pu: u.f64_or("voltage_pu", 1.0).clamp(0.9, 1.1),
            online: u.bool_or("online", true),
        });
    }

    let mut generators = Vec::new();
    for g in obj.get("generators").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        generators.push(Generator {
            id: g.str_or("id", "GEN_1"),
            name: g.str_or("name", "Standby Genset"),
            bus_id: g.str_or("bus_id", "BUS_LVMDP"),
            rated_kva: g.f64_or("rated_kva", 500.0).clamp(20.0, 20000.0),
            rated_kv: g.f64_or("rated_kv", 0.4).clamp(0.1, 35.0),
            pf: g.f64_or("pf", 0.8).clamp(0.5, 1.0),
            xd_subtransient_pu: g.f64_or("xd_subtransient_pu", 0.14).clamp(0.05, 0.35),
            x2_pu: g.f64_or("x2_pu", 0.16).clamp(0.05, 0.40),
            x0_pu: g.f64_or("x0_pu", 0.07).clamp(0.02, 0.30),
            ra_pu: g.f64_or("ra_pu", 0.015).clamp(0.002, 0.08),
            online: g.bool_or("online", false),
        });
    }

    let mut transformers = Vec::new();
    for tx in obj.get("transformers").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        let rated_kva = tx.f64_or("rated_kva", 1600.0).clamp(50.0, 50000.0);
        transformers.push(Transformer {
            id: tx.str_or("id", "TX_1"),
            name: tx.str_or("name", "TX-01"),
            from_bus: tx.str_or("from_bus", "BUS_MV"),
            to_bus: tx.str_or("to_bus", "BUS_LVMDP"),
            rated_kva,
            hv_kv: tx.f64_or("hv_kv", 20.0).clamp(0.4, 150.0),
            lv_kv: tx.f64_or("lv_kv", 0.4).clamp(0.1, 35.0),
            uk_pct: tx.f64_or("uk_pct", 6.0).clamp(2.5, 15.0),
            p_cu_kw: tx.f64_or("p_cu_kw", rated_kva * 0.009).clamp(0.5, rated_kva * 0.05),
            vector_group: parse_vector_group(&tx.str_or("vector_group", "Dyn11")),
            tap_pu: tx.f64_or("tap_pu", 1.0).clamp(0.90, 1.10),
            neutral_grounding_ohm: tx.f64_or("neutral_grounding_ohm", 0.0).max(0.0),
            online: tx.bool_or("online", true),
        });
    }

    let mut cables = Vec::new();
    for c in obj.get("cables").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        cables.push(Cable {
            id: c.str_or("id", "CBL_X"),
            name: c.str_or("name", "Feeder"),
            from_bus: c.str_or("from_bus", "BUS_LVMDP"),
            to_bus: c.str_or("to_bus", "BUS_X"),
            material: parse_conductor(&c.str_or("material", "Cu")),
            insulation: parse_insulation(&c.str_or("insulation", "XLPE-90C")),
            method: parse_method(&c.str_or("method", "E")),
            area_mm2: c.f64_or("area_mm2", 95.0).clamp(1.5, 500.0),
            parallel_runs: c.u32_or("parallel_runs", 1).clamp(1, 8),
            length_m: c.f64_or("length_m", 35.0).clamp(1.0, 2000.0),
            ambient_c: c.f64_or("ambient_c", 35.0).clamp(10.0, 60.0),
            grouping_factor: c.f64_or("grouping_factor", 0.88).clamp(0.3, 1.0),
            soil_factor: c.f64_or("soil_factor", 1.0).clamp(0.5, 1.2),
            tray_z_mm: c.f64_or("tray_z_mm", 2700.0),
            is_control_tray: c.bool_or("is_control_tray", false),
            online: c.bool_or("online", true),
        });
    }

    let mut loads = Vec::new();
    for l in obj.get("loads").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        let p_kw = l.f64_or("p_kw", 50.0).clamp(0.1, 20000.0);
        let is_motor = l.bool_or("is_motor", false) || l.str_or("kind", "").eq_ignore_ascii_case("MOTOR");
        let motor = if is_motor {
            Some(MotorParams {
                rated_kw: p_kw,
                efficiency: l.f64_or("efficiency", 0.94).clamp(0.6, 0.99),
                dol_lrc_mult: l.f64_or("dol_lrc_mult", 6.5).clamp(2.0, 9.0),
                start_method: MotorStartMethod::from_str_loose(&l.str_or("start_method", "STAR_DELTA")),
            })
        } else {
            None
        };
        loads.push(Load {
            id: l.str_or("id", "LD_X"),
            name: l.str_or("name", "Industrial Load"),
            bus_id: l.str_or("bus_id", "BUS_X"),
            kind: parse_load_kind(&l.str_or("kind", if is_motor { "MOTOR" } else { "STATIC" })),
            p_kw,
            pf: l.f64_or("pf", 0.88).clamp(0.4, 1.0),
            demand_factor: l.f64_or("demand_factor", 0.85).clamp(0.1, 1.0),
            harmonic_profile: parse_harmonic_profile(&l.str_or("harmonic_profile", "LINEAR")),
            motor,
        });
    }

    let mut capacitors = Vec::new();
    for cap in obj.get("capacitors").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        capacitors.push(CapacitorBank {
            id: cap.str_or("id", "CAP_1"),
            name: cap.str_or("name", "Detuned Cap Bank"),
            bus_id: cap.str_or("bus_id", "BUS_LVMDP"),
            rated_kvar: cap.f64_or("rated_kvar", 300.0).clamp(0.0, 5000.0),
            steps_total: cap.u32_or("steps_total", 6).clamp(1, 16),
            steps_active: cap.u32_or("steps_active", 4),
            detuning_pct: cap.f64_or("detuning_pct", 7.0).clamp(0.0, 14.0),
        });
    }

    let mut breakers = Vec::new();
    for b in obj.get("breakers").and_then(|v| v.as_arr()).unwrap_or(&[]) {
        let s_obj = b.get("settings");
        let settings = TripSettings {
            ir_mult: s_obj.map(|x| x.f64_or("ir_mult", 0.85)).unwrap_or(0.85).clamp(0.4, 1.0),
            tr_s: s_obj.map(|x| x.f64_or("tr_s", 6.0)).unwrap_or(6.0).clamp(0.5, 24.0),
            isd_mult: s_obj.map(|x| x.f64_or("isd_mult", 6.0)).unwrap_or(6.0).clamp(1.5, 10.0),
            tsd_s: s_obj.map(|x| x.f64_or("tsd_s", 0.08)).unwrap_or(0.08).clamp(0.03, 0.80),
            i2t_on: s_obj.map(|x| x.bool_or("i2t_on", true)).unwrap_or(true),
            ii_mult: s_obj.map(|x| x.f64_or("ii_mult", 12.0)).unwrap_or(12.0).clamp(0.0, 20.0),
            tms: s_obj.map(|x| x.f64_or("tms", 0.35)).unwrap_or(0.35).clamp(0.05, 1.5),
        };
        breakers.push(Breaker {
            id: b.str_or("id", "BRK_X"),
            name: b.str_or("name", "Breaker"),
            branch_id: b.str_or("branch_id", ""),
            bus_id: b.str_or("bus_id", "BUS_LVMDP"),
            downstream_bus_id: b.str_or("downstream_bus_id", "BUS_X"),
            kind: parse_device_kind(&b.str_or("kind", "MCCB-LSIG")),
            rated_a: b.f64_or("rated_a", 250.0).clamp(6.0, 6300.0),
            icu_ka: b.f64_or("icu_ka", 50.0).clamp(4.5, 150.0),
            settings,
            closed: b.bool_or("closed", true),
        });
    }

    let sr = obj.get("switchroom");
    let switchroom = SwitchroomSpec {
        name: sr.map(|x| x.str_or("name", "Main Switchroom")).unwrap_or_else(|| "Main Switchroom".into()),
        length_mm: sr.map(|x| x.f64_or("length_mm", 10000.0)).unwrap_or(10000.0).max(3000.0),
        width_mm: sr.map(|x| x.f64_or("width_mm", 5600.0)).unwrap_or(5600.0).max(3000.0),
        height_mm: sr.map(|x| x.f64_or("height_mm", 3600.0)).unwrap_or(3600.0).max(2600.0),
        min_aisle_mm: sr.map(|x| x.f64_or("min_aisle_mm", 1500.0)).unwrap_or(1500.0),
        min_tray_z_sep_mm: sr.map(|x| x.f64_or("min_tray_z_sep_mm", 300.0)).unwrap_or(300.0),
        control_tray_z_mm: sr.map(|x| x.f64_or("control_tray_z_mm", 2200.0)).unwrap_or(2200.0),
    };

    let net = PowerNetwork {
        id,
        title,
        standard,
        frequency_hz,
        s_base_mva,
        lv_c_max,
        buses,
        utilities,
        generators,
        transformers,
        cables,
        loads,
        capacitors,
        breakers,
        switchroom,
    };
    net.validate()?;
    Ok(net)
}
