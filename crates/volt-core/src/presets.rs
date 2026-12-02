use crate::model::*;

pub fn list_preset_ids() -> [&'static str; 3] {
    [
        "industrial-plant-1600",
        "datacenter-tier3-2500",
        "hospital-essential-1000",
    ]
}

pub fn load_preset(id: &str) -> PowerNetwork {
    match id {
        "datacenter-tier3-2500" => preset_datacenter_tier3(),
        "hospital-essential-1000" => preset_hospital_essential(),
        _ => preset_industrial_plant_1600(),
    }
}

/// Preset 1: 1600 kVA Industrial Manufacturing Plant (20 kV / 400 V Dyn11 + 500 kVA Genset/ATS +
/// 300 kVAR Cap Bank + 110 kW Chiller MCC + 90 kW CNC VFD + Welding + Factory Lighting/UPS).
fn preset_industrial_plant_1600() -> PowerNetwork {
    PowerNetwork {
        id: "industrial-plant-1600".into(),
        title: "1600 kVA Industrial Manufacturing Plant".into(),
        standard: "PUIL 2020 / IEC 60909 / IEEE 1584".into(),
        frequency_hz: 50.0,
        s_base_mva: 10.0,
        lv_c_max: 1.05,
        buses: vec![
            Bus {
                id: "BUS_MV".into(),
                name: "20kV MV Incoming Cubicle".into(),
                nominal_kv: 20.0,
                kind: BusKind::Slack,
                zone: "MV_ROOM".into(),
                sld_x: 500.0,
                sld_y: 80.0,
                room_x_mm: 600.0,
                room_y_mm: 500.0,
                room_z_mm: 0.0,
                width_mm: 1800.0,
                depth_mm: 1100.0,
                height_mm: 2200.0,
                enclosure: EnclosureConfig::Vcb,
                gap_mm: 152.0,
                working_distance_mm: 910.0,
                box_height_mm: 1143.0,
                box_width_mm: 762.0,
                box_depth_mm: 762.0,
                max_vdrop_pct: 1.0,
            },
            Bus {
                id: "BUS_LVMDP".into(),
                name: "400V Main LVMDP Bus".into(),
                nominal_kv: 0.4,
                kind: BusKind::Pq,
                zone: "LV_SWITCHROOM".into(),
                sld_x: 500.0,
                sld_y: 265.0,
                room_x_mm: 3200.0,
                room_y_mm: 500.0,
                room_z_mm: 0.0,
                width_mm: 4200.0,
                depth_mm: 1000.0,
                height_mm: 2200.0,
                enclosure: EnclosureConfig::Vcb,
                gap_mm: 32.0,
                working_distance_mm: 610.0,
                box_height_mm: 508.0,
                box_width_mm: 508.0,
                box_depth_mm: 508.0,
                max_vdrop_pct: 2.5,
            },
            Bus {
                id: "BUS_MCC_CHILLER".into(),
                name: "MCC-01 Chiller & Compressor".into(),
                nominal_kv: 0.4,
                kind: BusKind::Pq,
                zone: "UTILITY_BAY".into(),
                sld_x: 150.0,
                sld_y: 470.0,
                room_x_mm: 800.0,
                room_y_mm: 4100.0,
                room_z_mm: 0.0,
                width_mm: 1800.0,
                depth_mm: 800.0,
                height_mm: 2100.0,
                enclosure: EnclosureConfig::Vcbb,
                gap_mm: 25.0,
                working_distance_mm: 455.0,
                box_height_mm: 508.0,
                box_width_mm: 508.0,
                box_depth_mm: 508.0,
                max_vdrop_pct: 5.0,
            },
            Bus {
                id: "BUS_SDP_CNC".into(),
                name: "SDP-02 CNC & VFD Line".into(),
                nominal_kv: 0.4,
                kind: BusKind::Pq,
                zone: "PRODUCTION_A".into(),
                sld_x: 385.0,
                sld_y: 470.0,
                room_x_mm: 3100.0,
                room_y_mm: 4100.0,
                room_z_mm: 0.0,
                width_mm: 1600.0,
                depth_mm: 700.0,
                height_mm: 2000.0,
                enclosure: EnclosureConfig::Vcb,
                gap_mm: 25.0,
                working_distance_mm: 455.0,
                box_height_mm: 508.0,
                box_width_mm: 508.0,
                box_depth_mm: 508.0,
                max_vdrop_pct: 5.0,
            },
            Bus {
                id: "BUS_SDP_WELD".into(),
                name: "SDP-03 Welding & Press".into(),
                nominal_kv: 0.4,
                kind: BusKind::Pq,
                zone: "PRODUCTION_B".into(),
                sld_x: 615.0,
                sld_y: 470.0,
                room_x_mm: 5300.0,
                room_y_mm: 4100.0,
                room_z_mm: 0.0,
                width_mm: 1600.0,
                depth_mm: 700.0,
                height_mm: 2000.0,
                enclosure: EnclosureConfig::Vcb,
                gap_mm: 25.0,
                working_distance_mm: 455.0,
                box_height_mm: 508.0,
                box_width_mm: 508.0,
                box_depth_mm: 508.0,
                max_vdrop_pct: 5.0,
            },
            Bus {
                id: "BUS_DB_LIGHT".into(),
                name: "DB-04 Lighting & UPS".into(),
                nominal_kv: 0.4,
                kind: BusKind::Pq,
                zone: "OFFICE_ADMIN".into(),
                sld_x: 850.0,
                sld_y: 470.0,
                room_x_mm: 7600.0,
                room_y_mm: 4100.0,
                room_z_mm: 0.0,
                width_mm: 1200.0,
                depth_mm: 500.0,
                height_mm: 1800.0,
                enclosure: EnclosureConfig::Hcb,
                gap_mm: 25.0,
                working_distance_mm: 455.0,
                box_height_mm: 356.0,
                box_width_mm: 305.0,
                box_depth_mm: 203.0,
                max_vdrop_pct: 3.0,
            },
        ],
        utilities: vec![UtilitySource {
            id: "UTIL_PLN".into(),
            name: "PLN 20kV Grid".into(),
            bus_id: "BUS_MV".into(),
            sc_mva_max: 250.0,
            sc_mva_min: 150.0,
            xr_ratio: 8.0,
            x0_x1_ratio: 1.0,
            r0_x0_ratio: 0.2,
            voltage_pu: 1.0,
            online: true,
        }],
        generators: vec![Generator {
            id: "GEN_STBY".into(),
            name: "Standby Genset".into(),
            bus_id: "BUS_LVMDP".into(),
            rated_kva: 500.0,
            rated_kv: 0.4,
            pf: 0.8,
            xd_subtransient_pu: 0.14,
            x2_pu: 0.16,
            x0_pu: 0.07,
            ra_pu: 0.015,
            online: false, // Toggled live via ATS button in Studio!
        }],
        transformers: vec![Transformer {
            id: "TX_1600".into(),
            name: "TX-01 20/0.4kV".into(),
            from_bus: "BUS_MV".into(),
            to_bus: "BUS_LVMDP".into(),
            rated_kva: 1600.0,
            hv_kv: 20.0,
            lv_kv: 0.4,
            uk_pct: 6.0,
            p_cu_kw: 14.5,
            vector_group: VectorGroup::Dyn11,
            tap_pu: 1.0,
            neutral_grounding_ohm: 0.0,
            online: true,
        }],
        cables: vec![
            Cable {
                id: "CBL_MCC1".into(),
                name: "Feeder MCC-01".into(),
                from_bus: "BUS_LVMDP".into(),
                to_bus: "BUS_MCC_CHILLER".into(),
                material: ConductorMaterial::Copper,
                insulation: InsulationType::Xlpe90,
                method: InstallMethod::E,
                area_mm2: 185.0,
                parallel_runs: 2,
                length_m: 38.0,
                ambient_c: 35.0,
                grouping_factor: 0.88,
                soil_factor: 1.0,
                tray_z_mm: 2700.0,
                is_control_tray: false,
                online: true,
            },
            Cable {
                id: "CBL_CNC".into(),
                name: "Feeder SDP-02 CNC".into(),
                from_bus: "BUS_LVMDP".into(),
                to_bus: "BUS_SDP_CNC".into(),
                material: ConductorMaterial::Copper,
                insulation: InsulationType::Xlpe90,
                method: InstallMethod::E,
                area_mm2: 150.0,
                parallel_runs: 1,
                length_m: 45.0,
                ambient_c: 35.0,
                grouping_factor: 0.88,
                soil_factor: 1.0,
                tray_z_mm: 2700.0,
                is_control_tray: false,
                online: true,
            },
            Cable {
                id: "CBL_WELD".into(),
                name: "Feeder SDP-03 Welding".into(),
                from_bus: "BUS_LVMDP".into(),
                to_bus: "BUS_SDP_WELD".into(),
                material: ConductorMaterial::Copper,
                insulation: InsulationType::Xlpe90,
                method: InstallMethod::E,
                area_mm2: 120.0,
                parallel_runs: 1,
                length_m: 52.0,
                ambient_c: 35.0,
                grouping_factor: 0.88,
                soil_factor: 1.0,
                tray_z_mm: 2700.0,
                is_control_tray: false,
                online: true,
            },
            Cable {
                id: "CBL_LIGHT".into(),
                name: "Feeder DB-04 Light/UPS".into(),
                from_bus: "BUS_LVMDP".into(),
                to_bus: "BUS_DB_LIGHT".into(),
                material: ConductorMaterial::Copper,
                insulation: InsulationType::Pvc70,
                method: InstallMethod::E,
                area_mm2: 50.0,
                parallel_runs: 1,
                length_m: 40.0,
                ambient_c: 35.0,
                grouping_factor: 0.90,
                soil_factor: 1.0,
                tray_z_mm: 2650.0,
                is_control_tray: false,
                online: true,
            },
        ],
        loads: vec![
            Load {
                id: "LD_CHILLER".into(),
                name: "110kW Screw Chiller".into(),
                bus_id: "BUS_MCC_CHILLER".into(),
                kind: LoadKind::Motor,
                p_kw: 110.0,
                pf: 0.86,
                demand_factor: 0.95,
                harmonic_profile: HarmonicProfile::Linear,
                motor: Some(MotorParams {
                    rated_kw: 110.0,
                    efficiency: 0.945,
                    dol_lrc_mult: 6.5,
                    start_method: MotorStartMethod::StarDelta,
                }),
            },
            Load {
                id: "LD_COMP".into(),
                name: "75kW Air Compressor".into(),
                bus_id: "BUS_MCC_CHILLER".into(),
                kind: LoadKind::Motor,
                p_kw: 75.0,
                pf: 0.84,
                demand_factor: 0.85,
                harmonic_profile: HarmonicProfile::Linear,
                motor: Some(MotorParams {
                    rated_kw: 75.0,
                    efficiency: 0.935,
                    dol_lrc_mult: 6.4,
                    start_method: MotorStartMethod::SoftStarter,
                }),
            },
            Load {
                id: "LD_CNC_VFD".into(),
                name: "CNC Machining VFDs".into(),
                bus_id: "BUS_SDP_CNC".into(),
                kind: LoadKind::NonLinearVfd,
                p_kw: 185.0,
                pf: 0.91,
                demand_factor: 0.82,
                harmonic_profile: HarmonicProfile::SixPulse,
                motor: None,
            },
            Load {
                id: "LD_WELD".into(),
                name: "Robotic Welding Bay".into(),
                bus_id: "BUS_SDP_WELD".into(),
                kind: LoadKind::Static,
                p_kw: 165.0,
                pf: 0.78,
                demand_factor: 0.78,
                harmonic_profile: HarmonicProfile::SixPulse,
                motor: None,
            },
            Load {
                id: "LD_LIGHT_UPS".into(),
                name: "LED High-Bay & 40kVA UPS".into(),
                bus_id: "BUS_DB_LIGHT".into(),
                kind: LoadKind::Ups,
                p_kw: 68.0,
                pf: 0.94,
                demand_factor: 0.90,
                harmonic_profile: HarmonicProfile::TwelvePulse,
                motor: None,
            },
        ],
        capacitors: vec![CapacitorBank {
            id: "CAP_LVMDP".into(),
            name: "300 kVAR Detuned Cap Bank".into(),
            bus_id: "BUS_LVMDP".into(),
            rated_kvar: 300.0,
            steps_total: 6,
            steps_active: 4, // 200 kVAR active -> PF ~ 0.97
            detuning_pct: 7.0, // 7% 189Hz detuning reactor avoids 5th harmonic resonance
        }],
        breakers: vec![
            Breaker {
                id: "BRK_MV_51".into(),
                name: "MV Relay 50/51".into(),
                branch_id: "TX_1600".into(),
                bus_id: "BUS_MV".into(),
                downstream_bus_id: "BUS_LVMDP".into(),
                kind: DeviceKind::IdmtEi,
                rated_a: 63.0,
                icu_ka: 20.0,
                settings: TripSettings {
                    ir_mult: 1.00,
                    tr_s: 10.0,
                    isd_mult: 6.0,
                    tsd_s: 0.50,
                    i2t_on: false,
                    ii_mult: 15.0,
                    tms: 0.90,
                },
                closed: true,
            },
            Breaker {
                id: "BRK_ACB_MAIN".into(),
                name: "ACB-01 Main 2500A".into(),
                branch_id: "TX_1600".into(),
                bus_id: "BUS_LVMDP".into(),
                downstream_bus_id: "BUS_LVMDP".into(),
                kind: DeviceKind::AcbLsig,
                rated_a: 2500.0,
                icu_ka: 65.0,
                settings: TripSettings {
                    ir_mult: 0.90,
                    tr_s: 2.0,
                    isd_mult: 4.5,
                    tsd_s: 0.30,
                    i2t_on: false,
                    ii_mult: 0.0, // Instantaneous OFF for full LV selectivity
                    tms: 0.20,
                },
                closed: true,
            },
            Breaker {
                id: "BRK_MCC1".into(),
                name: "MCCB-01 Chiller 630A".into(),
                branch_id: "CBL_MCC1".into(),
                bus_id: "BUS_LVMDP".into(),
                downstream_bus_id: "BUS_MCC_CHILLER".into(),
                kind: DeviceKind::MccbLsig,
                rated_a: 630.0,
                icu_ka: 50.0,
                settings: TripSettings {
                    ir_mult: 0.85,
                    tr_s: 8.0,
                    isd_mult: 6.0,
                    tsd_s: 0.10,
                    i2t_on: true,
                    ii_mult: 12.0,
                    tms: 0.10,
                },
                closed: true,
            },
            Breaker {
                id: "BRK_CNC".into(),
                name: "MCCB-02 CNC 400A".into(),
                branch_id: "CBL_CNC".into(),
                bus_id: "BUS_LVMDP".into(),
                downstream_bus_id: "BUS_SDP_CNC".into(),
                kind: DeviceKind::MccbLsig,
                rated_a: 400.0,
                icu_ka: 50.0,
                settings: TripSettings {
                    ir_mult: 0.85,
                    tr_s: 6.0,
                    isd_mult: 6.0,
                    tsd_s: 0.08,
                    i2t_on: true,
                    ii_mult: 12.0,
                    tms: 0.10,
                },
                closed: true,
            },
            Breaker {
                id: "BRK_WELD".into(),
                name: "MCCB-03 Weld 400A".into(),
                branch_id: "CBL_WELD".into(),
                bus_id: "BUS_LVMDP".into(),
                downstream_bus_id: "BUS_SDP_WELD".into(),
                kind: DeviceKind::MccbLsig,
                rated_a: 400.0,
                icu_ka: 50.0,
                settings: TripSettings {
                    ir_mult: 0.80,
                    tr_s: 6.0,
                    isd_mult: 6.0,
                    tsd_s: 0.08,
                    i2t_on: true,
                    ii_mult: 12.0,
                    tms: 0.10,
                },
                closed: true,
            },
            Breaker {
                id: "BRK_LIGHT".into(),
                name: "MCCB-04 Light 160A".into(),
                branch_id: "CBL_LIGHT".into(),
                bus_id: "BUS_LVMDP".into(),
                downstream_bus_id: "BUS_DB_LIGHT".into(),
                kind: DeviceKind::MccbLsig,
                rated_a: 160.0,
                icu_ka: 50.0,
                settings: TripSettings {
                    ir_mult: 0.85,
                    tr_s: 4.0,
                    isd_mult: 5.0,
                    tsd_s: 0.05,
                    i2t_on: false,
                    ii_mult: 10.0,
                    tms: 0.10,
                },
                closed: true,
            },
        ],
        switchroom: SwitchroomSpec {
            name: "Main Electrical Substation & LV Switchroom".into(),
            length_mm: 10000.0,
            width_mm: 5600.0,
            height_mm: 3600.0,
            min_aisle_mm: 1500.0,
            min_tray_z_sep_mm: 300.0,
            control_tray_z_mm: 2200.0,
        },
    }
}

/// Preset 2: 2500 kVA Tier-III Data Center Power Train.
fn preset_datacenter_tier3() -> PowerNetwork {
    let mut net = preset_industrial_plant_1600();
    net.id = "datacenter-tier3-2500".into();
    net.title = "2500 kVA Tier-III Data Center Power Train".into();
    net.transformers[0].name = "TX-DC1 2500kVA".into();
    net.transformers[0].rated_kva = 2500.0;
    net.transformers[0].uk_pct = 6.5;
    net.transformers[0].p_cu_kw = 21.0;
    net.generators[0].name = "2000kVA Prime Genset".into();
    net.generators[0].rated_kva = 2000.0;

    net.buses[1].name = "400V DC Main MSB-A".into();
    net.buses[2].name = "CRAC Chiller MCC-A".into();
    net.buses[3].name = "UPS-01 500kVA Output".into();
    net.buses[4].name = "IT Rack PDU-A1/A2".into();
    net.buses[5].name = "BMS & NOC Control".into();

    net.cables[0].area_mm2 = 240.0;
    net.cables[0].parallel_runs = 2;
    net.cables[1].area_mm2 = 240.0;
    net.cables[1].parallel_runs = 2;
    net.cables[2].area_mm2 = 185.0;
    net.cables[2].parallel_runs = 2;
    net.cables[3].area_mm2 = 70.0;

    net.loads[0].name = "160kW Centrifugal Chiller".into();
    net.loads[0].p_kw = 160.0;
    if let Some(m) = net.loads[0].motor.as_mut() {
        m.rated_kw = 160.0;
        m.start_method = MotorStartMethod::Vfd;
    }
    net.loads[1].name = "90kW CRAC Fan Array".into();
    net.loads[1].p_kw = 90.0;
    if let Some(m) = net.loads[1].motor.as_mut() {
        m.rated_kw = 90.0;
        m.start_method = MotorStartMethod::Vfd;
    }
    net.loads[2].name = "500kVA Static UPS Bank".into();
    net.loads[2].p_kw = 420.0;
    net.loads[2].pf = 0.96;
    net.loads[2].harmonic_profile = HarmonicProfile::TwelvePulse;

    net.loads[3].name = "White-Space IT Racks".into();
    net.loads[3].p_kw = 380.0;
    net.loads[3].pf = 0.95;
    net.loads[3].harmonic_profile = HarmonicProfile::TwelvePulse;

    net.loads[4].name = "NOC & Security Systems".into();
    net.loads[4].p_kw = 85.0;
    net.loads[4].pf = 0.95;

    net.capacitors[0].rated_kvar = 400.0;
    net.capacitors[0].steps_active = 2;
    net.capacitors[0].name = "400 kVAR Detuned Cap Bank".into();

    net.breakers[0].rated_a = 100.0;
    net.breakers[1].rated_a = 4000.0;
    net.breakers[1].icu_ka = 85.0;
    net.breakers[1].name = "ACB-DC 4000A".into();
    net.breakers[2].name = "MCCB-01 CRAC 800A".into();
    net.breakers[2].rated_a = 800.0;
    net.breakers[2].icu_ka = 65.0;
    net.breakers[3].name = "MCCB-02 UPS 1000A".into();
    net.breakers[3].rated_a = 1000.0;
    net.breakers[3].icu_ka = 65.0;
    net.breakers[4].name = "MCCB-03 PDU 800A".into();
    net.breakers[4].rated_a = 800.0;
    net.breakers[4].icu_ka = 65.0;
    net.breakers[5].name = "MCCB-04 BMS 250A".into();
    net.breakers[5].rated_a = 250.0;
    net.breakers[5].icu_ka = 65.0;
    net
}

/// Preset 3: 1000 kVA Medical Center Normal & Essential ATS Power System.
fn preset_hospital_essential() -> PowerNetwork {
    let mut net = preset_industrial_plant_1600();
    net.id = "hospital-essential-1000".into();
    net.title = "1000 kVA Medical Center Essential ATS System".into();
    net.transformers[0].name = "TX-MED 1000kVA".into();
    net.transformers[0].rated_kva = 1000.0;
    net.transformers[0].uk_pct = 5.0;
    net.transformers[0].p_cu_kw = 10.2;
    net.generators[0].name = "800kVA Hospital ATS Genset".into();
    net.generators[0].rated_kva = 800.0;

    net.buses[1].name = "400V Main Essential ATS Bus".into();
    net.buses[2].name = "HVAC & Medical Chiller MCC".into();
    net.buses[3].name = "MRI & CT Imaging Panel".into();
    net.buses[4].name = "OT / ICU Isolation Panel".into();
    net.buses[5].name = "Ward Lighting & Nurse Call".into();

    net.cables[0].area_mm2 = 150.0;
    net.cables[0].parallel_runs = 1;
    net.cables[1].area_mm2 = 120.0;
    net.cables[1].parallel_runs = 1;
    net.cables[2].area_mm2 = 95.0;
    net.cables[2].parallel_runs = 1;
    net.cables[3].area_mm2 = 35.0;
    net.cables[3].length_m = 32.0;

    net.loads[0].name = "75kW Hospital Chiller".into();
    net.loads[0].p_kw = 75.0;
    if let Some(m) = net.loads[0].motor.as_mut() {
        m.rated_kw = 75.0;
        m.start_method = MotorStartMethod::SoftStarter;
    }
    net.loads[1].name = "45kW Cleanroom AHU".into();
    net.loads[1].p_kw = 45.0;
    if let Some(m) = net.loads[1].motor.as_mut() {
        m.rated_kw = 45.0;
        m.start_method = MotorStartMethod::Vfd;
    }
    net.loads[2].name = "3T MRI & CT Scanners".into();
    net.loads[2].p_kw = 135.0;
    net.loads[2].pf = 0.90;
    net.loads[2].harmonic_profile = HarmonicProfile::TwelvePulse;

    net.loads[3].name = "Operating Theater & ICU UPS".into();
    net.loads[3].p_kw = 110.0;
    net.loads[3].pf = 0.95;
    net.loads[3].harmonic_profile = HarmonicProfile::TwelvePulse;

    net.loads[4].name = "Clinical LED & Emergency".into();
    net.loads[4].p_kw = 48.0;
    net.loads[4].pf = 0.95;

    net.capacitors[0].rated_kvar = 200.0;
    net.capacitors[0].steps_active = 3;
    net.capacitors[0].name = "200 kVAR Detuned Cap Bank".into();

    net.breakers[0].rated_a = 40.0;
    net.breakers[1].rated_a = 1600.0;
    net.breakers[1].icu_ka = 50.0;
    net.breakers[1].name = "ACB-MED 1600A".into();
    net.breakers[2].name = "MCCB-01 HVAC 400A".into();
    net.breakers[2].rated_a = 400.0;
    net.breakers[2].icu_ka = 50.0;
    net.breakers[3].name = "MCCB-02 MRI 320A".into();
    net.breakers[3].rated_a = 320.0;
    net.breakers[3].icu_ka = 50.0;
    net.breakers[4].name = "MCCB-03 OT/ICU 250A".into();
    net.breakers[4].rated_a = 250.0;
    net.breakers[4].icu_ka = 50.0;
    net.breakers[5].name = "MCCB-04 Ward 125A".into();
    net.breakers[5].rated_a = 125.0;
    net.breakers[5].icu_ka = 36.0;
    net
}
