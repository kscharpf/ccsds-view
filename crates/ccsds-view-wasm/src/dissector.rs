use metal_ccsds::core::crc::{self, Crc16};
use metal_ccsds::core::security::SecurityLayout;
use metal_ccsds::spp::SpacePacket;
use metal_ccsds::tc::{
    Clcw, ControlCommand, PhysicalChannelConfig, SegmentHeaderUse, TcSpacecraftId, TcVcId,
    VcConfig, VcTable, check_frame,
};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct DissectedField {
    pub id: String,
    pub name: String,
    pub bit_start: usize,
    pub bit_len: usize,
    pub raw_bits: String,
    pub raw_hex: String,
    pub value: String,
    pub clause: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DissectedSection {
    pub id: String,
    pub name: String,
    pub standard: String,
    pub color: String,
    pub bit_start: usize,
    pub bit_len: usize,
    pub fields: Vec<DissectedField>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DissectedPacket {
    pub protocol: String,
    pub summary: String,
    pub valid: bool,
    pub validation_notes: Vec<String>,
    pub raw_hex: String,
    pub bytes: Vec<u8>,
    pub sections: Vec<DissectedSection>,
}

fn to_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn extract_bits_u64(bytes: &[u8], bit_start: usize, bit_len: usize) -> u64 {
    let mut val = 0_u64;
    for i in 0..bit_len {
        let bit_idx = bit_start + i;
        let byte_idx = bit_idx / 8;
        let bit_in_byte = 7 - (bit_idx % 8);
        let bit = if byte_idx < bytes.len() {
            u64::from((bytes[byte_idx] >> bit_in_byte) & 1)
        } else {
            0
        };
        val = (val << 1) | bit;
    }
    val
}

fn format_bits(bytes: &[u8], bit_start: usize, bit_len: usize) -> String {
    if bit_len > 32 {
        let start_byte = bit_start / 8;
        let end_byte = (bit_start + bit_len).div_ceil(8).min(bytes.len());
        return format!("{} bytes", end_byte.saturating_sub(start_byte));
    }
    let mut s = String::with_capacity(bit_len);
    for i in 0..bit_len {
        let bit_idx = bit_start + i;
        let byte_idx = bit_idx / 8;
        let bit_in_byte = 7 - (bit_idx % 8);
        let bit = if byte_idx < bytes.len() {
            (bytes[byte_idx] >> bit_in_byte) & 1
        } else {
            0
        };
        s.push(if bit == 1 { '1' } else { '0' });
    }
    s
}

fn field_hex(bytes: &[u8], bit_start: usize, bit_len: usize) -> String {
    if bit_len <= 16 {
        let v = extract_bits_u64(bytes, bit_start, bit_len);
        let digits = bit_len.div_ceil(4).max(1);
        format!("0x{v:0>digits$X}")
    } else {
        let start_byte = bit_start / 8;
        let end_byte = (bit_start + bit_len).div_ceil(8).min(bytes.len());
        to_hex(&bytes[start_byte..end_byte])
    }
}

pub fn dissect_clcw(bytes: &[u8]) -> DissectedPacket {
    if bytes.len() != 4 {
        return DissectedPacket {
            protocol: "CLCW".into(),
            summary: format!("Invalid CLCW length ({} bytes, expected 4)", bytes.len()),
            valid: false,
            validation_notes: vec![format!("CLCW must be exactly 4 octets (got {})", bytes.len())],
            raw_hex: to_hex(bytes),
            bytes: bytes.to_vec(),
            sections: vec![],
        };
    }

    let arr: [u8; 4] = [bytes[0], bytes[1], bytes[2], bytes[3]];
    let decode_res = Clcw::decode(arr);
    let mut notes = Vec::new();
    let valid = match &decode_res {
        Ok(_) => {
            notes.push("metal-ccsds Clcw::decode(Strict) passed".into());
            true
        }
        Err(e) => {
            notes.push(format!("metal-ccsds Clcw::decode error: {e:?}"));
            false
        }
    };

    let cwt = extract_bits_u64(bytes, 0, 1);
    let ver = extract_bits_u64(bytes, 1, 2);
    let status = extract_bits_u64(bytes, 3, 3);
    let cop = extract_bits_u64(bytes, 6, 2);
    let vcid = extract_bits_u64(bytes, 8, 6);
    let spare1 = extract_bits_u64(bytes, 14, 2);
    let no_rf = extract_bits_u64(bytes, 16, 1) == 1;
    let no_bit_lock = extract_bits_u64(bytes, 17, 1) == 1;
    let lockout = extract_bits_u64(bytes, 18, 1) == 1;
    let wait = extract_bits_u64(bytes, 19, 1) == 1;
    let retransmit = extract_bits_u64(bytes, 20, 1) == 1;
    let farm_b = extract_bits_u64(bytes, 21, 2);
    let spare2 = extract_bits_u64(bytes, 23, 1);
    let report_value = extract_bits_u64(bytes, 24, 8);

    let cop_label = match cop {
        0 => "00 (No COP in effect)",
        1 => "01 (COP-1)",
        _ => "Reserved",
    };

    let fields = vec![
        DissectedField {
            id: "clcw.cwt".into(),
            name: "Control Word Type".into(),
            bit_start: 0,
            bit_len: 1,
            raw_bits: format_bits(bytes, 0, 1),
            raw_hex: field_hex(bytes, 0, 1),
            value: if cwt == 0 {
                "0 (CLCW / Type-1 Report)".into()
            } else {
                "1 (Invalid for CLCW)".into()
            },
            clause: "232.0 §4.2.1.2".into(),
            status: if cwt == 0 { "ok" } else { "error" }.into(),
        },
        DissectedField {
            id: "clcw.version".into(),
            name: "CLCW Version Number".into(),
            bit_start: 1,
            bit_len: 2,
            raw_bits: format_bits(bytes, 1, 2),
            raw_hex: field_hex(bytes, 1, 2),
            value: format!("Version {ver}"),
            clause: "232.0 §4.2.1.3".into(),
            status: if ver == 0 { "ok" } else { "error" }.into(),
        },
        DissectedField {
            id: "clcw.status".into(),
            name: "Status Field".into(),
            bit_start: 3,
            bit_len: 3,
            raw_bits: format_bits(bytes, 3, 3),
            raw_hex: field_hex(bytes, 3, 3),
            value: format!("{status} (mission-specific)"),
            clause: "232.0 §4.2.1.4".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "clcw.cop".into(),
            name: "COP in Effect".into(),
            bit_start: 6,
            bit_len: 2,
            raw_bits: format_bits(bytes, 6, 2),
            raw_hex: field_hex(bytes, 6, 2),
            value: cop_label.into(),
            clause: "232.0 §4.2.1.5".into(),
            status: if cop == 1 { "ok" } else { "warn" }.into(),
        },
        DissectedField {
            id: "clcw.vcid".into(),
            name: "Virtual Channel ID (VCID)".into(),
            bit_start: 8,
            bit_len: 6,
            raw_bits: format_bits(bytes, 8, 6),
            raw_hex: field_hex(bytes, 8, 6),
            value: format!("VC {vcid}"),
            clause: "232.0 §4.2.1.6".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "clcw.spare1".into(),
            name: "Reserved Spare".into(),
            bit_start: 14,
            bit_len: 2,
            raw_bits: format_bits(bytes, 14, 2),
            raw_hex: field_hex(bytes, 14, 2),
            value: format!("{spare1}"),
            clause: "232.0 §4.2.1.7".into(),
            status: if spare1 == 0 { "ok" } else { "warn" }.into(),
        },
        DissectedField {
            id: "clcw.no_rf".into(),
            name: "No RF Available Flag".into(),
            bit_start: 16,
            bit_len: 1,
            raw_bits: format_bits(bytes, 16, 1),
            raw_hex: field_hex(bytes, 16, 1),
            value: if no_rf { "1 (No RF)" } else { "0 (RF Available)" }.into(),
            clause: "232.0 §4.2.1.8.2".into(),
            status: if no_rf { "warn" } else { "ok" }.into(),
        },
        DissectedField {
            id: "clcw.no_bit_lock".into(),
            name: "No Bit Lock Flag".into(),
            bit_start: 17,
            bit_len: 1,
            raw_bits: format_bits(bytes, 17, 1),
            raw_hex: field_hex(bytes, 17, 1),
            value: if no_bit_lock {
                "1 (No Bit Lock)"
            } else {
                "0 (Bit Lock OK)"
            }
            .into(),
            clause: "232.0 §4.2.1.8.3".into(),
            status: if no_bit_lock { "warn" } else { "ok" }.into(),
        },
        DissectedField {
            id: "clcw.lockout".into(),
            name: "Lockout Flag".into(),
            bit_start: 18,
            bit_len: 1,
            raw_bits: format_bits(bytes, 18, 1),
            raw_hex: field_hex(bytes, 18, 1),
            value: if lockout {
                "1 (FARM-1 LOCKOUT — S3)"
            } else {
                "0 (Clear)"
            }
            .into(),
            clause: "232.0 §4.2.1.8.4".into(),
            status: if lockout { "error" } else { "ok" }.into(),
        },
        DissectedField {
            id: "clcw.wait".into(),
            name: "Wait Flag".into(),
            bit_start: 19,
            bit_len: 1,
            raw_bits: format_bits(bytes, 19, 1),
            raw_hex: field_hex(bytes, 19, 1),
            value: if wait {
                "1 (FARM-1 WAIT — S2)"
            } else {
                "0 (Clear)"
            }
            .into(),
            clause: "232.0 §4.2.1.8.5".into(),
            status: if wait { "warn" } else { "ok" }.into(),
        },
        DissectedField {
            id: "clcw.retransmit".into(),
            name: "Retransmit Flag".into(),
            bit_start: 20,
            bit_len: 1,
            raw_bits: format_bits(bytes, 20, 1),
            raw_hex: field_hex(bytes, 20, 1),
            value: if retransmit {
                "1 (Retransmit Requested)"
            } else {
                "0 (Clear)"
            }
            .into(),
            clause: "232.0 §4.2.1.8.6".into(),
            status: if retransmit { "warn" } else { "ok" }.into(),
        },
        DissectedField {
            id: "clcw.farm_b".into(),
            name: "FARM-B Counter".into(),
            bit_start: 21,
            bit_len: 2,
            raw_bits: format_bits(bytes, 21, 2),
            raw_hex: field_hex(bytes, 21, 2),
            value: format!("{farm_b} (mod 4)"),
            clause: "232.0 §4.2.1.9".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "clcw.spare2".into(),
            name: "Reserved Spare".into(),
            bit_start: 23,
            bit_len: 1,
            raw_bits: format_bits(bytes, 23, 1),
            raw_hex: field_hex(bytes, 23, 1),
            value: format!("{spare2}"),
            clause: "232.0 §4.2.1.10".into(),
            status: if spare2 == 0 { "ok" } else { "warn" }.into(),
        },
        DissectedField {
            id: "clcw.report_value".into(),
            name: "Report Value N(R)".into(),
            bit_start: 24,
            bit_len: 8,
            raw_bits: format_bits(bytes, 24, 8),
            raw_hex: field_hex(bytes, 24, 8),
            value: format!("N(R) = {report_value} (FARM-1 V(R))"),
            clause: "232.0 §4.2.1.11".into(),
            status: "ok".into(),
        },
    ];

    let mut flag_tags = Vec::new();
    if lockout {
        flag_tags.push("LOCKOUT");
    }
    if wait {
        flag_tags.push("WAIT");
    }
    if retransmit {
        flag_tags.push("RETX");
    }
    let flags_str = if flag_tags.is_empty() {
        "OK".to_string()
    } else {
        flag_tags.join("|")
    };

    DissectedPacket {
        protocol: "CLCW".into(),
        summary: format!(
            "CLCW · VC {vcid} · N(R)={report_value} · FARM-B={farm_b} · [{flags_str}]"
        ),
        valid,
        validation_notes: notes,
        raw_hex: to_hex(bytes),
        bytes: bytes.to_vec(),
        sections: vec![DissectedSection {
            id: "clcw".into(),
            name: "Communications Link Control Word (CLCW)".into(),
            standard: "CCSDS 232.0-B-4 §4.2.1".into(),
            color: "violet".into(),
            bit_start: 0,
            bit_len: 32,
            fields,
        }],
    }
}

fn dissect_spp_section(bytes: &[u8], byte_offset: usize) -> Option<DissectedSection> {
    let slice = bytes.get(byte_offset..)?;
    let pkt = SpacePacket::decode_exact(slice).ok()?;
    let base_bit = byte_offset * 8;
    let total_bits = slice.len() * 8;

    let version = extract_bits_u64(bytes, base_bit, 3);
    let pkt_type = extract_bits_u64(bytes, base_bit + 3, 1);
    let sec_hdr = extract_bits_u64(bytes, base_bit + 4, 1) == 1;
    let apid = pkt.apid().get();
    let seq_flags = extract_bits_u64(bytes, base_bit + 16, 2);
    let seq_count = pkt.sequence_count().get();
    let data_len_wire = extract_bits_u64(bytes, base_bit + 32, 16);
    let data_len = pkt.data_field().len();

    let seq_flag_str = match seq_flags {
        0 => "00 (Continuation segment)",
        1 => "01 (First segment)",
        2 => "10 (Last segment)",
        3 => "11 (Unsegmented user data)",
        _ => "Unknown",
    };

    let mut fields = vec![
        DissectedField {
            id: "spp.version".into(),
            name: "Packet Version Number".into(),
            bit_start: base_bit,
            bit_len: 3,
            raw_bits: format_bits(bytes, base_bit, 3),
            raw_hex: field_hex(bytes, base_bit, 3),
            value: format!("{version} (CCSDS Space Packet)"),
            clause: "133.0 §4.1.3.2".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "spp.type".into(),
            name: "Packet Type".into(),
            bit_start: base_bit + 3,
            bit_len: 1,
            raw_bits: format_bits(bytes, base_bit + 3, 1),
            raw_hex: field_hex(bytes, base_bit + 3, 1),
            value: if pkt_type == 1 {
                "1 (Telecommand)"
            } else {
                "0 (Telemetry)"
            }
            .into(),
            clause: "133.0 §4.1.3.3.2".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "spp.sec_hdr".into(),
            name: "Secondary Header Flag".into(),
            bit_start: base_bit + 4,
            bit_len: 1,
            raw_bits: format_bits(bytes, base_bit + 4, 1),
            raw_hex: field_hex(bytes, base_bit + 4, 1),
            value: if sec_hdr { "1 (Present)" } else { "0 (Absent)" }.into(),
            clause: "133.0 §4.1.3.3.3".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "spp.apid".into(),
            name: "Application Process ID (APID)".into(),
            bit_start: base_bit + 5,
            bit_len: 11,
            raw_bits: format_bits(bytes, base_bit + 5, 11),
            raw_hex: format!("0x{apid:03X}"),
            value: format!("0x{apid:03X} ({apid})"),
            clause: "133.0 §4.1.3.3.4".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "spp.seq_flags".into(),
            name: "Sequence Flags".into(),
            bit_start: base_bit + 16,
            bit_len: 2,
            raw_bits: format_bits(bytes, base_bit + 16, 2),
            raw_hex: field_hex(bytes, base_bit + 16, 2),
            value: seq_flag_str.into(),
            clause: "133.0 §4.1.3.4.2".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "spp.seq_count".into(),
            name: "Packet Sequence Count".into(),
            bit_start: base_bit + 18,
            bit_len: 14,
            raw_bits: format_bits(bytes, base_bit + 18, 14),
            raw_hex: format!("0x{seq_count:04X}"),
            value: format!("{seq_count}"),
            clause: "133.0 §4.1.3.4.3".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "spp.data_len".into(),
            name: "Packet Data Length (C = len - 1)".into(),
            bit_start: base_bit + 32,
            bit_len: 16,
            raw_bits: format_bits(bytes, base_bit + 32, 16),
            raw_hex: format!("0x{data_len_wire:04X}"),
            value: format!("{data_len_wire} (data field = {data_len} B)"),
            clause: "133.0 §4.1.3.5".into(),
            status: "ok".into(),
        },
    ];

    if data_len > 0 {
        fields.push(DissectedField {
            id: "spp.user_data".into(),
            name: "Packet Data Field".into(),
            bit_start: base_bit + 48,
            bit_len: data_len * 8,
            raw_bits: format_bits(bytes, base_bit + 48, data_len * 8),
            raw_hex: to_hex(pkt.data_field()),
            value: format!("{data_len} bytes: {}", to_hex(pkt.data_field())),
            clause: "133.0 §4.1.4".into(),
            status: "ok".into(),
        });
    }

    Some(DissectedSection {
        id: "spp".into(),
        name: format!("Nested Space Packet (APID 0x{apid:03X}, Seq #{seq_count})"),
        standard: "CCSDS 133.0-B-2 §4.1".into(),
        color: "emerald".into(),
        bit_start: base_bit,
        bit_len: total_bits,
        fields,
    })
}

pub fn dissect_tc_frame(bytes: &[u8], expected_scid: u16, expected_vcid: u8) -> DissectedPacket {
    if bytes.len() < 7 {
        return DissectedPacket {
            protocol: "TC_FRAME".into(),
            summary: format!("Truncated TC Frame ({} bytes, min 7 with FECF)", bytes.len()),
            valid: false,
            validation_notes: vec![format!(
                "TC Transfer Frame with FECF requires at least 7 octets (got {})",
                bytes.len()
            )],
            raw_hex: to_hex(bytes),
            bytes: bytes.to_vec(),
            sections: vec![],
        };
    }

    let version = extract_bits_u64(bytes, 0, 2);
    let bypass = extract_bits_u64(bytes, 2, 1) == 1;
    let ctrl_cmd = extract_bits_u64(bytes, 3, 1) == 1;
    let spare = extract_bits_u64(bytes, 4, 2);
    let scid = extract_bits_u64(bytes, 6, 10) as u16;
    let vcid = extract_bits_u64(bytes, 16, 6) as u8;
    let frame_len_wire = extract_bits_u64(bytes, 22, 10) as usize;
    let frame_len = frame_len_wire + 1;
    let seq_num = extract_bits_u64(bytes, 32, 8) as u8;

    let frame_type_str = match (bypass, ctrl_cmd) {
        (false, false) => "Type-AD (Sequence-Controlled Data)",
        (true, false) => "Type-BD (Expedited Data)",
        (true, true) => "Type-BC (COP-1 Control Command)",
        (false, true) => "Reserved (Bypass=0, Ctrl=1 — INVALID)",
    };

    let short_type = match (bypass, ctrl_cmd) {
        (false, false) => "Type-AD",
        (true, false) => "Type-BD",
        (true, true) => "Type-BC",
        (false, true) => "RESERVED",
    };

    // Validate with metal-ccsds `check_frame`
    let mut notes = Vec::new();
    let mut valid = false;
    if let (Some(scid_t), Some(vc_t), Ok(pc)) = (
        TcSpacecraftId::new(expected_scid),
        TcVcId::new(expected_vcid),
        PhysicalChannelConfig::new(1024, true),
    ) && let Ok(vcc) = VcConfig::new(scid_t, vc_t, 1024, SegmentHeaderUse::Absent(SecurityLayout::NONE))
        && let Ok(table) = VcTable::<1, 0>::new(pc, &[vcc], &[])
    {
        match check_frame(bytes, &table) {
            Ok(_) => {
                valid = true;
                notes.push("metal-ccsds check_frame(Strict) PASSED — Frame Validation Checks OK".into());
            }
            Err(rej) => {
                notes.push(format!(
                    "metal-ccsds check_frame REJECTED: reason={:?}, error={:?}",
                    rej.reason(),
                    rej.error().kind()
                ));
            }
        }
    }

    // Compute FECF CRC-16 directly using ccsds_core::crc
    let wire_fecf = Crc16::from_be_bytes([bytes[bytes.len() - 2], bytes[bytes.len() - 1]]);
    let computed_fecf = crc::crc16_update_bitwise(crc::PRESET, &bytes[..bytes.len() - 2]);
    let fecf_ok = wire_fecf == computed_fecf;
    if fecf_ok {
        notes.push(format!(
            "FECF CRC-16/IBM-3740 verified: 0x{:04X}",
            wire_fecf.get()
        ));
    } else {
        notes.push(format!(
            "FECF CRC-16 MISMATCH: wire 0x{:04X} != computed 0x{:04X} (corrupted frame)",
            wire_fecf.get(),
            computed_fecf.get()
        ));
    }

    let len_ok = frame_len == bytes.len();
    if !len_ok {
        notes.push(format!(
            "Length mismatch: header declares {frame_len} B, buffer has {} B",
            bytes.len()
        ));
    }

    let primary_fields = vec![
        DissectedField {
            id: "tc.version".into(),
            name: "Transfer Frame Version".into(),
            bit_start: 0,
            bit_len: 2,
            raw_bits: format_bits(bytes, 0, 2),
            raw_hex: field_hex(bytes, 0, 2),
            value: format!("{version} (Version 1 TC)"),
            clause: "232.0 §4.1.2.2".into(),
            status: if version == 0 { "ok" } else { "error" }.into(),
        },
        DissectedField {
            id: "tc.bypass".into(),
            name: "Bypass Flag".into(),
            bit_start: 2,
            bit_len: 1,
            raw_bits: format_bits(bytes, 2, 1),
            raw_hex: field_hex(bytes, 2, 1),
            value: if bypass {
                "1 (Type-B: Bypass FARM checks)"
            } else {
                "0 (Type-A: Sequence-Controlled)"
            }
            .into(),
            clause: "232.0 §4.1.2.3.2".into(),
            status: "ok".into(),
        },
        DissectedField {
            id: "tc.ctrl".into(),
            name: "Control Command Flag".into(),
            bit_start: 3,
            bit_len: 1,
            raw_bits: format_bits(bytes, 3, 1),
            raw_hex: field_hex(bytes, 3, 1),
            value: if ctrl_cmd {
                "1 (Type-C: Control Command)"
            } else {
                "0 (Type-D: User Data)"
            }
            .into(),
            clause: "232.0 §4.1.2.3.3".into(),
            status: if !bypass && ctrl_cmd { "error" } else { "ok" }.into(),
        },
        DissectedField {
            id: "tc.spare".into(),
            name: "Reserved Spare".into(),
            bit_start: 4,
            bit_len: 2,
            raw_bits: format_bits(bytes, 4, 2),
            raw_hex: field_hex(bytes, 4, 2),
            value: format!("{spare}"),
            clause: "232.0 §4.1.2.4".into(),
            status: if spare == 0 { "ok" } else { "error" }.into(),
        },
        DissectedField {
            id: "tc.scid".into(),
            name: "Spacecraft ID (SCID)".into(),
            bit_start: 6,
            bit_len: 10,
            raw_bits: format_bits(bytes, 6, 10),
            raw_hex: format!("0x{scid:03X}"),
            value: format!("0x{scid:03X} ({scid})"),
            clause: "232.0 §4.1.2.5".into(),
            status: if scid == expected_scid { "ok" } else { "warn" }.into(),
        },
        DissectedField {
            id: "tc.vcid".into(),
            name: "Virtual Channel ID (VCID)".into(),
            bit_start: 16,
            bit_len: 6,
            raw_bits: format_bits(bytes, 16, 6),
            raw_hex: format!("0x{vcid:02X}"),
            value: format!("VC {vcid}"),
            clause: "232.0 §4.1.2.6".into(),
            status: if vcid == expected_vcid { "ok" } else { "warn" }.into(),
        },
        DissectedField {
            id: "tc.length".into(),
            name: "Frame Length (C = total - 1)".into(),
            bit_start: 22,
            bit_len: 10,
            raw_bits: format_bits(bytes, 22, 10),
            raw_hex: format!("0x{frame_len_wire:03X}"),
            value: format!("{frame_len_wire} (total = {frame_len} B)"),
            clause: "232.0 §4.1.2.7".into(),
            status: if len_ok { "ok" } else { "error" }.into(),
        },
        DissectedField {
            id: "tc.seq".into(),
            name: "Frame Sequence Number N(S)".into(),
            bit_start: 32,
            bit_len: 8,
            raw_bits: format_bits(bytes, 32, 8),
            raw_hex: format!("0x{seq_num:02X}"),
            value: if !bypass && !ctrl_cmd {
                format!("N(S) = {seq_num}")
            } else {
                format!("{seq_num} (0 for Type-B)")
            },
            clause: "232.0 §4.1.2.8".into(),
            status: "ok".into(),
        },
    ];

    let mut sections = vec![DissectedSection {
        id: "tc_primary".into(),
        name: format!("TC Transfer Frame Primary Header — {frame_type_str}"),
        standard: "CCSDS 232.0-B-4 §4.1.2".into(),
        color: "cyan".into(),
        bit_start: 0,
        bit_len: 40,
        fields: primary_fields,
    }];

    // Data field (bytes 5 .. len-2)
    let data_start = 5;
    let data_end = bytes.len().saturating_sub(2);
    if data_end > data_start {
        let data_slice = &bytes[data_start..data_end];
        if bypass && ctrl_cmd {
            // Type-BC Control Command
            let cmd_desc = match ControlCommand::parse(data_slice) {
                Some(ControlCommand::Unlock) => "Unlock (0x00) — Resets FARM-1 Lockout/Wait/Retransmit".to_string(),
                Some(ControlCommand::SetVr(vr)) => {
                    format!("Set V(R) to V*(R) = {} (0x82 0x00 0x{:02X})", vr.get(), vr.get())
                }
                None => format!("Unrecognized Control Command ({})", to_hex(data_slice)),
            };
            let cmd_ok = ControlCommand::parse(data_slice).is_some();
            sections.push(DissectedSection {
                id: "tc_bc".into(),
                name: "COP-1 Control Command".into(),
                standard: "CCSDS 232.0-B-4 §4.1.3.3".into(),
                color: "amber".into(),
                bit_start: data_start * 8,
                bit_len: data_slice.len() * 8,
                fields: vec![DissectedField {
                    id: "tc.control_cmd".into(),
                    name: "Control Command Octets".into(),
                    bit_start: data_start * 8,
                    bit_len: data_slice.len() * 8,
                    raw_bits: format_bits(bytes, data_start * 8, data_slice.len() * 8),
                    raw_hex: to_hex(data_slice),
                    value: cmd_desc,
                    clause: "232.0 §4.1.3.3".into(),
                    status: if cmd_ok { "ok" } else { "error" }.into(),
                }],
            });
        } else if let Some(spp_sec) = dissect_spp_section(&bytes[..data_end], data_start) {
            sections.push(spp_sec);
        } else {
            sections.push(DissectedSection {
                id: "tc_fdu".into(),
                name: "Transfer Frame Data Field (FDU)".into(),
                standard: "CCSDS 232.0-B-4 §4.1.3".into(),
                color: "emerald".into(),
                bit_start: data_start * 8,
                bit_len: data_slice.len() * 8,
                fields: vec![DissectedField {
                    id: "tc.fdu".into(),
                    name: "Frame Data Unit (Raw Octets)".into(),
                    bit_start: data_start * 8,
                    bit_len: data_slice.len() * 8,
                    raw_bits: format_bits(bytes, data_start * 8, data_slice.len() * 8),
                    raw_hex: to_hex(data_slice),
                    value: format!("{} bytes", data_slice.len()),
                    clause: "232.0 §4.1.3".into(),
                    status: "ok".into(),
                }],
            });
        }
    }

    // FECF (last 2 bytes)
    let fecf_bit_start = (bytes.len() - 2) * 8;
    sections.push(DissectedSection {
        id: "tc_fecf".into(),
        name: "Frame Error Control Field (FECF)".into(),
        standard: "CCSDS 232.0-B-4 §4.1.4".into(),
        color: if fecf_ok { "slate" } else { "rose" }.into(),
        bit_start: fecf_bit_start,
        bit_len: 16,
        fields: vec![DissectedField {
            id: "tc.fecf".into(),
            name: "CRC-16-CCITT (G=0x1021, Init=0xFFFF)".into(),
            bit_start: fecf_bit_start,
            bit_len: 16,
            raw_bits: format_bits(bytes, fecf_bit_start, 16),
            raw_hex: format!("0x{:04X}", wire_fecf.get()),
            value: if fecf_ok {
                format!("0x{:04X} (VALID)", wire_fecf.get())
            } else {
                format!(
                    "0x{:04X} (INVALID — expected 0x{:04X})",
                    wire_fecf.get(),
                    computed_fecf.get()
                )
            },
            clause: "232.0 §4.1.4".into(),
            status: if fecf_ok { "ok" } else { "error" }.into(),
        }],
    });

    let fecf_tag = if fecf_ok { "FECF OK" } else { "FECF ERR" };
    DissectedPacket {
        protocol: "TC_FRAME".into(),
        summary: format!(
            "TC {short_type} · SCID 0x{scid:03X} · VC {vcid} · N(S)={seq_num} · {} B · {fecf_tag}",
            bytes.len()
        ),
        valid,
        validation_notes: notes,
        raw_hex: to_hex(bytes),
        bytes: bytes.to_vec(),
        sections,
    }
}

pub fn dissect_auto(bytes: &[u8], expected_scid: u16, expected_vcid: u8) -> DissectedPacket {
    if bytes.len() == 4 {
        dissect_clcw(bytes)
    } else {
        dissect_tc_frame(bytes, expected_scid, expected_vcid)
    }
}
