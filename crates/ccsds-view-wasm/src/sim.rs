use std::num::NonZeroU8;

use metal_ccsds::cop1::{
    Directive, Farm1, Farm1Config, Farm1Input, Farm1Notify, Farm1Output, Farm1State, Farm1Window,
    FduKind, Fop1, Fop1Config, Fop1Input, Fop1Output, Fop1State, Fop1Target, FrameKind,
    Notification, SuspendState, TimeoutType, fop1_max_actions,
};
use metal_ccsds::core::SecuritySlices;
use metal_ccsds::core::ids::{Apid, FrameSeqNum, SeqCount};
use metal_ccsds::core::security::{NoSecurity, SecurityLayout};
use metal_ccsds::core::time::{Duration, Instant};
use metal_ccsds::spp::{PacketFields, PacketType, SequenceFlags, SppConfig};
use metal_ccsds::tc::{
    Clcw, ClcwStatus, PhysicalChannelConfig, SegmentHeaderUse, TcSpacecraftId, TcVcId, VcConfig,
    VcTable, check_frame,
};
use serde::{Deserialize, Serialize};

pub const SCID: u16 = 0x155;
pub const VCID: u8 = 3;
const Q: usize = 16;
const F: usize = 128;
const N: usize = fop1_max_actions(Q);
const MAX_EVENTS: usize = 250;

type GroundFop = Fop1<Q, F, N>;

/// Deterministic splitmix64 PRNG so scenarios are reproducible.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn chance_pct(&mut self, pct: u8) -> bool {
        if pct == 0 {
            return false;
        }
        if pct >= 100 {
            return true;
        }
        (self.next() % 100) < u64::from(pct)
    }

    fn range(&mut self, max_exclusive: usize) -> usize {
        if max_exclusive == 0 {
            return 0;
        }
        (self.next() as usize) % max_exclusive
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LinkConfig {
    pub forward_loss_pct: u8,
    pub forward_corrupt_pct: u8,
    pub forward_dup_pct: u8,
    pub forward_delay_ms: u64,
    pub return_loss_pct: u8,
    pub return_delay_ms: u64,
    pub clcw_period_ms: u64,
    pub auto_send_ad: bool,
    pub auto_send_period_ms: u64,
}

impl Default for LinkConfig {
    fn default() -> Self {
        Self {
            forward_loss_pct: 0,
            forward_corrupt_pct: 0,
            forward_dup_pct: 0,
            forward_delay_ms: 2400,
            return_loss_pct: 0,
            return_delay_ms: 2400,
            clcw_period_ms: 2200,
            auto_send_ad: false,
            auto_send_period_ms: 3200,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct OneShotFaults {
    pub drop_next_tc: bool,
    pub corrupt_next_tc: bool,
    pub dup_next_tc: bool,
    pub drop_next_clcw: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InFlightItem {
    pub id: u64,
    pub direction: String, // "FWD" or "RET"
    pub sent_ms: u64,
    pub arrive_ms: u64,
    pub progress: f64,
    pub label: String,
    pub frame_kind: String, // "AD" | "BD" | "BC" | "CLCW"
    pub seq_num: Option<u8>,
    pub retransmission: bool,
    pub corrupted: bool,
    pub dropped: bool,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ObsEvent {
    pub id: u64,
    pub time_ms: u64,
    pub actor: String,    // "FOP-1" | "FARM-1" | "LINK-FWD" | "LINK-RET" | "APP"
    pub kind: String,     // "TX" | "RX" | "CLCW" | "DIRECTIVE" | "CONFIRM" | "ALERT" | "STATE" | "FAULT" | "DELIVER"
    pub summary: String,
    pub detail: String,
    pub severity: String, // "info" | "success" | "warn" | "error"
    pub frame_bytes: Option<Vec<u8>>,
    pub frame_protocol: Option<String>, // "TC_FRAME" | "CLCW"
}

#[derive(Debug, Clone, Serialize)]
pub struct Fop1Snapshot {
    pub state_code: String,
    pub state_name: String,
    pub v_s: u8,
    pub nn_r: u8,
    pub k: u8,
    pub t1_initial_ms: u64,
    pub t1_remaining_ms: Option<u64>,
    pub transmission_count: u8,
    pub transmission_limit: u8,
    pub timeout_type: String,
    pub suspend_state: u8,
    pub sent_queue_len: usize,
    pub wait_queue_occupied: bool,
    pub ad_out_ready: bool,
    pub bd_out_ready: bool,
    pub bc_out_ready: bool,
    pub confirmed_count: u64,
    pub negative_count: u64,
    pub retransmit_count: u64,
    pub alert_count: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Farm1Snapshot {
    pub state_code: String,
    pub state_name: String,
    pub v_r: u8,
    pub window_w: u16,
    pub pw: u16,
    pub nw: u16,
    pub lockout: bool,
    pub wait: bool,
    pub retransmit: bool,
    pub farm_b_counter: u8,
    pub buffer_available: bool,
    pub clcw_bytes: Vec<u8>,
    pub delivered_ad: u64,
    pub delivered_bd: u64,
    pub discarded: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ObservatorySnapshot {
    pub now_ms: u64,
    pub scid: u16,
    pub vcid: u8,
    pub scenario: String,
    pub fop1: Fop1Snapshot,
    pub farm1: Farm1Snapshot,
    pub link: LinkConfig,
    pub one_shot_faults: OneShotFaults,
    pub in_flight: Vec<InFlightItem>,
    pub events: Vec<ObsEvent>,
}

struct WireEntry {
    id: u64,
    sent_ms: u64,
    arrive_ms: u64,
    label: String,
    frame_kind: String,
    seq_num: Option<u8>,
    retransmission: bool,
    corrupted: bool,
    dropped: bool,
    bytes: Vec<u8>,
}

pub struct Cop1Observatory {
    scenario: String,
    now_ms: u64,
    rng: Rng,
    fop1: GroundFop,
    farm1: Farm1,
    channels: VcTable<1, 0>,
    link: LinkConfig,
    faults: OneShotFaults,
    forward_wire: Vec<WireEntry>,
    return_wire: Vec<WireEntry>,
    events: Vec<ObsEvent>,
    out_buf: [u8; F],
    buffer_available: bool,
    next_event_id: u64,
    next_wire_id: u64,
    next_handle: u32,
    next_spp_seq: u16,
    last_clcw_ms: u64,
    last_auto_ad_ms: u64,
    confirmed_count: u64,
    negative_count: u64,
    retransmit_count: u64,
    alert_count: u64,
    delivered_ad: u64,
    delivered_bd: u64,
    discarded: u64,
    last_logged_clcw: Option<[u8; 4]>,
}

fn fop_state_info(s: Fop1State) -> (&'static str, &'static str) {
    match s {
        Fop1State::Active => ("S1", "Active"),
        Fop1State::RetransmitWithoutWait => ("S2", "Retransmit w/o Wait"),
        Fop1State::RetransmitWithWait => ("S3", "Retransmit w/ Wait"),
        Fop1State::InitializingWithoutBcFrame => ("S4", "Init w/o BC Frame"),
        Fop1State::InitializingWithBcFrame => ("S5", "Init w/ BC Frame"),
        Fop1State::Initial => ("S6", "Initial"),
    }
}

fn farm_state_info(s: Farm1State) -> (&'static str, &'static str) {
    match s {
        Farm1State::Open => ("S1", "Open"),
        Farm1State::Wait => ("S2", "Wait"),
        Farm1State::Lockout => ("S3", "Lockout"),
    }
}

fn suspend_state_num(s: SuspendState) -> u8 {
    match s {
        SuspendState::NotSuspended => 0,
        SuspendState::Active => 1,
        SuspendState::RetransmitWithoutWait => 2,
        SuspendState::RetransmitWithWait => 3,
        SuspendState::InitializingWithoutBcFrame => 4,
    }
}

impl Cop1Observatory {
    pub fn new(scenario_name: &str) -> Self {
        let scid = TcSpacecraftId::new(SCID).expect("valid SCID");
        let vc = TcVcId::new(VCID).expect("valid VCID");
        let pc = PhysicalChannelConfig::new(F, true).expect("valid PC");
        let vcc = VcConfig::new(scid, vc, F, SegmentHeaderUse::Absent(SecurityLayout::NONE))
            .expect("valid VC");
        let channels = VcTable::<1, 0>::new(pc, &[vcc], &[]).expect("valid VcTable");
        let target = Fop1Target::tc(scid, vc, pc).expect("valid target");

        let (link, k, w, t1_ms, tx_limit, auto_init) = match scenario_name {
            "noisy" => (
                LinkConfig {
                    forward_loss_pct: 15,
                    forward_corrupt_pct: 12,
                    forward_dup_pct: 5,
                    forward_delay_ms: 850,
                    return_loss_pct: 5,
                    return_delay_ms: 850,
                    clcw_period_ms: 600,
                    auto_send_ad: true,
                    auto_send_period_ms: 1200,
                },
                6_u8,
                16_u16,
                2600_u64,
                4_u8,
                true,
            ),
            "backpressure" => (
                LinkConfig {
                    forward_loss_pct: 0,
                    forward_corrupt_pct: 0,
                    forward_dup_pct: 0,
                    forward_delay_ms: 700,
                    return_loss_pct: 0,
                    return_delay_ms: 700,
                    clcw_period_ms: 500,
                    auto_send_ad: true,
                    auto_send_period_ms: 900,
                },
                6_u8,
                16_u16,
                2800_u64,
                4_u8,
                true,
            ),
            "deep_space" => (
                LinkConfig {
                    forward_loss_pct: 8,
                    forward_corrupt_pct: 5,
                    forward_dup_pct: 0,
                    forward_delay_ms: 2200,
                    return_loss_pct: 0,
                    return_delay_ms: 2200,
                    clcw_period_ms: 1000,
                    auto_send_ad: true,
                    auto_send_period_ms: 1400,
                },
                8_u8,
                16_u16,
                6000_u64,
                4_u8,
                true,
            ),
            "manual" => (
                LinkConfig {
                    forward_loss_pct: 0,
                    forward_corrupt_pct: 0,
                    forward_dup_pct: 0,
                    forward_delay_ms: 900,
                    return_loss_pct: 0,
                    return_delay_ms: 900,
                    clcw_period_ms: 1000,
                    auto_send_ad: false,
                    auto_send_period_ms: 1500,
                },
                4_u8,
                16_u16,
                3000_u64,
                3_u8,
                false,
            ),
            _ => (
                LinkConfig::default(),
                5_u8,
                16_u16,
                6500_u64,
                3_u8,
                true,
            ),
        };

        let fop1 = GroundFop::new(Fop1Config {
            target,
            t1_initial: Duration::from_micros(t1_ms * 1000),
            transmission_limit: NonZeroU8::new(tx_limit).expect("nonzero"),
            timeout_type: TimeoutType::Tt0,
            sliding_window_k: NonZeroU8::new(k).expect("nonzero"),
            ad_repetitions: NonZeroU8::MIN,
            bc_repetitions: NonZeroU8::MIN,
        })
        .expect("valid FOP-1 config");

        let farm1 = Farm1::new(
            Farm1Config {
                vc_id: vc,
                status: ClcwStatus::new(0).expect("valid status"),
                window: Farm1Window::retransmission_allowed(w).expect("valid window"),
            },
            FrameSeqNum::new(0),
        );

        let mut obs = Self {
            scenario: scenario_name.to_string(),
            now_ms: 0,
            rng: Rng(0xC0DE_2321_0001),
            fop1,
            farm1,
            channels,
            link,
            faults: OneShotFaults::default(),
            forward_wire: Vec::new(),
            return_wire: Vec::new(),
            events: Vec::new(),
            out_buf: [0; F],
            buffer_available: true,
            next_event_id: 1,
            next_wire_id: 1,
            next_handle: 1,
            next_spp_seq: 0,
            last_clcw_ms: 0,
            last_auto_ad_ms: 0,
            confirmed_count: 0,
            negative_count: 0,
            retransmit_count: 0,
            alert_count: 0,
            delivered_ad: 0,
            delivered_bd: 0,
            discarded: 0,
            last_logged_clcw: None,
        };

        obs.push_event(
            "APP",
            "STATE",
            format!("Observatory initialized ({scenario_name})"),
            format!("SCID=0x{SCID:03X}, VCID={VCID}, K={k}, W={w}, T1={t1_ms}ms"),
            "info",
            None,
            None,
        );

        if auto_init {
            obs.issue_directive("init_no_clcw", None);
            if scenario_name == "backpressure" {
                obs.buffer_available = false;
                obs.push_event(
                    "FARM-1",
                    "STATE",
                    "FARM-1 delivery buffer stalled (backpressure scenario)".into(),
                    "Incoming AD frame will trigger FARM-1 S2 Wait state; release buffer to recover.".into(),
                    "warn",
                    None,
                    None,
                );
            }
            obs.send_ad_command(0x01, "PING_TELECOMMAND");
        }

        obs
    }

    fn instant(&self) -> Instant {
        Instant::from_micros(self.now_ms * 1000)
    }

    fn alloc_handle(&mut self) -> u32 {
        let h = self.next_handle;
        self.next_handle = self.next_handle.wrapping_add(1).max(1);
        h
    }

    #[allow(clippy::too_many_arguments)]
    fn push_event(
        &mut self,
        actor: &str,
        kind: &str,
        summary: String,
        detail: String,
        severity: &str,
        frame_bytes: Option<Vec<u8>>,
        frame_protocol: Option<&str>,
    ) {
        let id = self.next_event_id;
        self.next_event_id += 1;
        self.events.push(ObsEvent {
            id,
            time_ms: self.now_ms,
            actor: actor.to_string(),
            kind: kind.to_string(),
            summary,
            detail,
            severity: severity.to_string(),
            frame_bytes,
            frame_protocol: frame_protocol.map(ToString::to_string),
        });
        if self.events.len() > MAX_EVENTS {
            let excess = self.events.len() - MAX_EVENTS;
            self.events.drain(0..excess);
        }
    }

    fn build_spp_fdu(&mut self, apid_val: u16, opcode: u8, tag: &str) -> Vec<u8> {
        let seq = self.next_spp_seq & 0x3FFF;
        self.next_spp_seq = self.next_spp_seq.wrapping_add(1);
        let apid = Apid::new(apid_val).expect("valid APID");
        let seq_count = SeqCount::new(seq).expect("valid SeqCount");
        let fields = PacketFields {
            packet_type: PacketType::Telecommand,
            apid,
            sequence_flags: SequenceFlags::Unsegmented,
            sequence_count: seq_count,
        };
        let mut user = vec![opcode, (seq >> 8) as u8, (seq & 0xFF) as u8, 0xA5];
        for b in tag.as_bytes().iter().take(6) {
            user.push(*b);
        }
        let cfg = SppConfig::DEFAULT;
        let mut buf = [0_u8; 64];
        let n = metal_ccsds::spp::encode(&cfg, fields, &[], &user, &mut buf).expect("encode SPP");
        buf[..n].to_vec()
    }

    pub fn send_ad_command(&mut self, opcode: u8, tag: &str) {
        let fdu = self.build_spp_fdu(0x101, opcode, tag);
        let handle = self.alloc_handle();
        self.push_event(
            "APP",
            "DIRECTIVE",
            format!("Request AD #{handle} ({tag})"),
            format!("SPP APID=0x101, {} B FDU", fdu.len()),
            "info",
            None,
            None,
        );
        self.drive_fop1(Fop1Input::RequestAd { handle, fdu: &fdu });
    }

    pub fn send_bd_command(&mut self, opcode: u8, tag: &str) {
        let fdu = self.build_spp_fdu(0x102, opcode, tag);
        let handle = self.alloc_handle();
        self.push_event(
            "APP",
            "DIRECTIVE",
            format!("Request BD #{handle} ({tag})"),
            format!("Expedited SPP APID=0x102, {} B FDU", fdu.len()),
            "info",
            None,
            None,
        );
        self.drive_fop1(Fop1Input::RequestBd { handle, fdu: &fdu });
    }

    pub fn issue_directive(&mut self, name: &str, arg: Option<u64>) {
        let directive = match name {
            "init_no_clcw" => Directive::InitiateAdWithoutClcwCheck,
            "init_clcw" => Directive::InitiateAdWithClcwCheck,
            "init_unlock" => Directive::InitiateAdWithUnlock,
            "init_set_vr" => Directive::InitiateAdWithSetVr {
                v_r: FrameSeqNum::new(arg.unwrap_or(0) as u8),
            },
            "terminate" => Directive::TerminateAd,
            "resume" => Directive::ResumeAd,
            "set_vs" => Directive::SetVs {
                v_s: FrameSeqNum::new(arg.unwrap_or(0) as u8),
            },
            "set_k" => {
                let k = (arg.unwrap_or(4).clamp(1, Q as u64)) as u8;
                Directive::SetSlidingWindowWidth {
                    width: NonZeroU8::new(k).expect("clamped >= 1"),
                }
            }
            "set_t1" => {
                let ms = arg.unwrap_or(3000).max(100);
                Directive::SetT1Initial {
                    duration: Duration::from_micros(ms * 1000),
                }
            }
            "set_tx_limit" => {
                let lim = (arg.unwrap_or(3).clamp(1, 10)) as u8;
                Directive::SetTransmissionLimit {
                    limit: NonZeroU8::new(lim).expect("clamped >= 1"),
                }
            }
            "set_tt" => Directive::SetTimeoutType {
                timeout_type: if arg.unwrap_or(0) == 1 {
                    TimeoutType::Tt1
                } else {
                    TimeoutType::Tt0
                },
            },
            _ => return,
        };

        let handle = self.alloc_handle();
        self.push_event(
            "FOP-1",
            "DIRECTIVE",
            format!("Directive: {directive:?}"),
            format!("Handle #{handle}"),
            "info",
            None,
            None,
        );
        self.drive_fop1(Fop1Input::Directive { handle, directive });
    }

    pub fn set_farm_buffer(&mut self, available: bool) {
        let was = self.buffer_available;
        self.buffer_available = available;
        if !was && available {
            self.push_event(
                "FARM-1",
                "STATE",
                "Buffer Release Signal (E10)".into(),
                "Delivery buffer freed — FARM-1 exiting Wait if active".into(),
                "success",
                None,
                None,
            );
            self.drive_farm1(Farm1Input::BufferReleased);
        } else if was && !available {
            self.push_event(
                "FARM-1",
                "STATE",
                "Delivery buffer full (stalled)".into(),
                "Next in-sequence Type-AD frame will trigger E2 → S2 Wait".into(),
                "warn",
                None,
                None,
            );
        }
    }

    pub fn trigger_lockout_probe(&mut self) {
        // Inject a synthetic valid TC Type-AD frame whose N(S) is V(R) + 100 (outside W=16)
        // directly onto the forward link to demonstrate FARM-1 S3 Lockout & Unlock recovery!
        let bad_ns = FrameSeqNum::new(self.farm1.v_r().get().wrapping_add(100));
        let fdu = self.build_spp_fdu(0x101, 0xEE, "OUT_OF_WIN");
        let scid = TcSpacecraftId::new(SCID).expect("valid");
        let vc = TcVcId::new(VCID).expect("valid");
        let mut wire = [0_u8; F];
        if let Ok(n) = metal_ccsds::tc::encode(
            &self.channels,
            metal_ccsds::tc::FrameFields {
                frame_type: metal_ccsds::tc::FrameType::Ad,
                spacecraft_id: scid,
                vc_id: vc,
                sequence_number: bad_ns,
            },
            metal_ccsds::tc::FrameData::Fdu {
                segment_header: None,
                user_data: &fdu,
            },
            &mut wire,
        ) {
            let bytes = wire[..n].to_vec();
            let id = self.next_wire_id;
            self.next_wire_id += 1;
            self.forward_wire.push(WireEntry {
                id,
                sent_ms: self.now_ms,
                arrive_ms: self.now_ms + self.link.forward_delay_ms.max(100),
                label: format!("AD N(S)={} [LOCKOUT PROBE]", bad_ns.get()),
                frame_kind: "AD".into(),
                seq_num: Some(bad_ns.get()),
                retransmission: false,
                corrupted: false,
                dropped: false,
                bytes: bytes.clone(),
            });
            self.push_event(
                "LINK-FWD",
                "FAULT",
                format!("Injected out-of-window Type-AD N(S)={}", bad_ns.get()),
                format!(
                    "FARM-1 V(R)={} — N(S)={} lies in lockout area (triggers E5 → S3 Lockout)",
                    self.farm1.v_r().get(),
                    bad_ns.get()
                ),
                "error",
                Some(bytes),
                Some("TC_FRAME"),
            );
        }
    }

    pub fn set_link_config(&mut self, cfg: LinkConfig) {
        self.link = cfg;
    }

    pub fn arm_fault(&mut self, fault: &str) {
        match fault {
            "drop_tc" => self.faults.drop_next_tc = true,
            "corrupt_tc" => self.faults.corrupt_next_tc = true,
            "dup_tc" => self.faults.dup_next_tc = true,
            "drop_clcw" => self.faults.drop_next_clcw = true,
            _ => {}
        }
    }

    fn drive_fop1(&mut self, input: Fop1Input<'_>) {
        let mut responses = Vec::new();
        self.drive_fop1_once(input, &mut responses);
        let mut guard = 0;
        while let Some(kind) = responses.pop() {
            guard += 1;
            if guard > 64 {
                break;
            }
            self.drive_fop1_once(
                Fop1Input::TransmitDone {
                    kind,
                    accepted: true,
                },
                &mut responses,
            );
        }
    }

    fn drive_fop1_once(&mut self, input: Fop1Input<'_>, responses: &mut Vec<FrameKind>) {
        let prior_state = self.fop1.state();
        let now = self.instant();
        let actions = match self.fop1.step(input, now, &mut self.out_buf) {
            Ok(a) => a,
            Err(e) => {
                self.push_event(
                    "FOP-1",
                    "ALERT",
                    format!("FOP-1 refused input: {:?}", e.kind()),
                    format!("{e:?}"),
                    "warn",
                    None,
                    None,
                );
                return;
            }
        };
        let next_state = self.fop1.state();
        if next_state != prior_state {
            let (p_code, p_name) = fop_state_info(prior_state);
            let (n_code, n_name) = fop_state_info(next_state);
            self.push_event(
                "FOP-1",
                "STATE",
                format!("FOP-1 {p_code} → {n_code} ({n_name})"),
                format!("Transitioned from {p_code} ({p_name})"),
                if next_state == Fop1State::Active {
                    "success"
                } else {
                    "warn"
                },
                None,
                None,
            );
        }

        for action in actions.iter() {
            match *action {
                Fop1Output::Transmit {
                    kind,
                    retransmission,
                    frame,
                    ..
                } => {
                    if let Some(slice) = frame.slice(&self.out_buf) {
                        let bytes = slice.to_vec();
                        if retransmission {
                            self.retransmit_count += 1;
                        }
                        self.enqueue_forward_frame(kind, retransmission, bytes);
                        responses.push(kind);
                    }
                }
                Fop1Output::Transfer(n) => match n.status {
                    Notification::PositiveConfirm => {
                        self.confirmed_count += 1;
                        self.push_event(
                            "FOP-1",
                            "CONFIRM",
                            format!("Positive Confirm FDU #{}", n.handle),
                            format!("Acknowledged by FARM-1 (NN(R)={})", self.fop1.nn_r().get()),
                            "success",
                            None,
                            None,
                        );
                    }
                    Notification::NegativeConfirm => {
                        self.negative_count += 1;
                        self.push_event(
                            "FOP-1",
                            "ALERT",
                            format!("Negative Confirm FDU #{}", n.handle),
                            "Frame purged from Sent_Queue".into(),
                            "error",
                            None,
                            None,
                        );
                    }
                    Notification::Reject => {
                        self.push_event(
                            "FOP-1",
                            "ALERT",
                            format!("Transfer Request #{} Rejected", n.handle),
                            "Wait_Queue full or FOP-1 not in AD Active state".into(),
                            "warn",
                            None,
                            None,
                        );
                    }
                    Notification::Accept => {}
                },
                Fop1Output::Directive(d) => match d.status {
                    Notification::PositiveConfirm => {
                        self.push_event(
                            "FOP-1",
                            "CONFIRM",
                            format!("Directive #{} Positive Confirm", d.handle),
                            format!("FOP-1 now in {}", fop_state_info(self.fop1.state()).0),
                            "success",
                            None,
                            None,
                        );
                    }
                    Notification::NegativeConfirm => {
                        self.push_event(
                            "FOP-1",
                            "ALERT",
                            format!("Directive #{} Negative Confirm", d.handle),
                            "Directive aborted".into(),
                            "error",
                            None,
                            None,
                        );
                    }
                    Notification::Reject => {
                        self.push_event(
                            "FOP-1",
                            "ALERT",
                            format!("Directive #{} Rejected", d.handle),
                            "Invalid in current FOP-1 state or out-of-range parameter".into(),
                            "warn",
                            None,
                            None,
                        );
                    }
                    Notification::Accept => {}
                },
                Fop1Output::Alert(a) => {
                    self.alert_count += 1;
                    self.push_event(
                        "FOP-1",
                        "ALERT",
                        format!("ALERT[{:?}] (Event {:?})", a.reason, a.event),
                        format!(
                            "Prior state {:?} → S6 Initial. Re-initiate AD service to recover.",
                            a.prior_state
                        ),
                        "error",
                        None,
                        None,
                    );
                }
                Fop1Output::Suspend => {
                    self.push_event(
                        "FOP-1",
                        "STATE",
                        "AD Service Suspended (TT1)".into(),
                        format!(
                            "Suspend_State = {}",
                            suspend_state_num(self.fop1.suspend_state())
                        ),
                        "warn",
                        None,
                        None,
                    );
                }
                Fop1Output::Abort => {}
            }
        }
    }

    fn enqueue_forward_frame(&mut self, kind: FrameKind, retransmission: bool, raw: Vec<u8>) {
        let kind_str = match kind {
            FrameKind::Ad => "AD",
            FrameKind::Bd => "BD",
            FrameKind::Bc => "BC",
        };
        let seq_num = if kind == FrameKind::Ad && raw.len() >= 5 {
            Some(raw[4])
        } else {
            None
        };

        let label = match (kind, seq_num, retransmission) {
            (FrameKind::Ad, Some(ns), true) => format!("AD #{ns} ↻"),
            (FrameKind::Ad, Some(ns), false) => format!("AD #{ns}"),
            (FrameKind::Bd, _, _) => "BD".into(),
            (FrameKind::Bc, _, true) => "BC ↻".into(),
            (FrameKind::Bc, _, false) => "BC".into(),
            _ => kind_str.into(),
        };

        let dropped = if self.faults.drop_next_tc {
            self.faults.drop_next_tc = false;
            true
        } else {
            self.rng.chance_pct(self.link.forward_loss_pct)
        };

        let copies = if !dropped && (self.faults.dup_next_tc || self.rng.chance_pct(self.link.forward_dup_pct)) {
            self.faults.dup_next_tc = false;
            2
        } else {
            1
        };

        let delay = self.link.forward_delay_ms.max(100);

        for copy_idx in 0..copies {
            let mut bytes = raw.clone();
            let corrupted = if !dropped
                && copy_idx == 0
                && (self.faults.corrupt_next_tc || self.rng.chance_pct(self.link.forward_corrupt_pct))
            {
                self.faults.corrupt_next_tc = false;
                if bytes.len() > 6 {
                    // Flip a bit in the data field so header stays legible and FECF catches it!
                    let byte_idx = 5 + self.rng.range(bytes.len() - 5);
                    let bit_idx = self.rng.range(8);
                    bytes[byte_idx] ^= 1 << bit_idx;
                }
                true
            } else {
                false
            };

            let id = self.next_wire_id;
            self.next_wire_id += 1;
            let extra_delay = if copy_idx > 0 { 180 } else { 0 };
            self.forward_wire.push(WireEntry {
                id,
                sent_ms: self.now_ms,
                arrive_ms: self.now_ms + delay + extra_delay,
                label: if copy_idx > 0 {
                    format!("{label} [DUP]")
                } else {
                    label.clone()
                },
                frame_kind: kind_str.into(),
                seq_num,
                retransmission,
                corrupted,
                dropped,
                bytes: bytes.clone(),
            });

            if copy_idx == 0 {
                let (sev, suffix) = if dropped {
                    ("error", " — DROPPED ON LINK")
                } else if corrupted {
                    ("error", " — BIT-FLIP CORRUPTED")
                } else if retransmission {
                    ("warn", " (retransmission)")
                } else {
                    ("info", "")
                };
                self.push_event(
                    "FOP-1",
                    "TX",
                    format!("TX {label}{suffix}"),
                    format!("{} B · V(S)={} NN(R)={}", bytes.len(), self.fop1.v_s().get(), self.fop1.nn_r().get()),
                    sev,
                    Some(bytes),
                    Some("TC_FRAME"),
                );
            }
        }
    }

    fn drive_farm1(&mut self, input: Farm1Input<'_>) {
        let (next, actions) = match self.farm1.step(input, &mut self.out_buf) {
            Ok(res) => res,
            Err(e) => {
                self.push_event(
                    "FARM-1",
                    "ALERT",
                    format!("FARM-1 error: {:?}", e.kind()),
                    format!("{e:?}"),
                    "error",
                    None,
                    None,
                );
                return;
            }
        };
        self.farm1 = next;

        for action in actions.iter() {
            match *action {
                Farm1Output::Deliver {
                    kind,
                    sequence_number,
                    data,
                } => {
                    let len = data.slice(&self.out_buf).map_or(0, <[u8]>::len);
                    match kind {
                        FduKind::Ad => {
                            self.delivered_ad += 1;
                            self.push_event(
                                "FARM-1",
                                "DELIVER",
                                format!("Delivered AD N(S)={}", sequence_number.get()),
                                format!("{len} B FDU delivered · V(R) → {}", self.farm1.v_r().get()),
                                "success",
                                None,
                                None,
                            );
                        }
                        FduKind::Bd => {
                            self.delivered_bd += 1;
                            self.push_event(
                                "FARM-1",
                                "DELIVER",
                                format!("Delivered BD Expedited ({len} B)"),
                                format!("FARM-B Counter → {}", self.farm1.farm_b_counter().get()),
                                "success",
                                None,
                                None,
                            );
                        }
                    }
                }
                Farm1Output::Notify(Farm1Notify::FrameDiscarded { event, state }) => {
                    self.discarded += 1;
                    self.push_event(
                        "FARM-1",
                        "FAULT",
                        format!("FARM-1 Discarded frame ({event:?} in {state:?})"),
                        format!(
                            "V(R)={}, Retransmit={}, Wait={}, Lockout={}",
                            self.farm1.v_r().get(),
                            self.farm1.retransmit_flag(),
                            self.farm1.wait_flag(),
                            self.farm1.lockout_flag()
                        ),
                        "warn",
                        None,
                        None,
                    );
                }
                Farm1Output::Notify(Farm1Notify::StateChanged { event, from, to }) => {
                    let (fc, _) = farm_state_info(from);
                    let (tc, tn) = farm_state_info(to);
                    self.push_event(
                        "FARM-1",
                        "STATE",
                        format!("FARM-1 {fc} → {tc} ({tn}) on {event:?}"),
                        format!("V(R)={}", self.farm1.v_r().get()),
                        if to == Farm1State::Open {
                            "success"
                        } else {
                            "error"
                        },
                        None,
                        None,
                    );
                }
                Farm1Output::Notify(Farm1Notify::Unlocked) => {
                    self.push_event(
                        "FARM-1",
                        "STATE",
                        "FARM-1 Unlocked (BC Unlock Command E7)".into(),
                        format!("Lockout/Wait/Retransmit cleared; V(R)={}", self.farm1.v_r().get()),
                        "success",
                        None,
                        None,
                    );
                }
            }
        }
    }

    fn emit_clcw(&mut self) {
        let clcw = self.farm1.clcw();
        let bytes = clcw.to_octets().to_vec();
        let dropped = if self.faults.drop_next_clcw {
            self.faults.drop_next_clcw = false;
            true
        } else {
            self.rng.chance_pct(self.link.return_loss_pct)
        };
        let id = self.next_wire_id;
        self.next_wire_id += 1;
        let delay = self.link.return_delay_ms.max(100);
        let mut flags = Vec::new();
        if clcw.lockout {
            flags.push("L");
        }
        if clcw.wait {
            flags.push("W");
        }
        if clcw.retransmit {
            flags.push("R");
        }
        let f_str = if flags.is_empty() {
            String::new()
        } else {
            format!(" [{}]", flags.join(""))
        };
        let label = format!("CLCW N(R)={}{f_str}", clcw.report_value.get());

        self.return_wire.push(WireEntry {
            id,
            sent_ms: self.now_ms,
            arrive_ms: self.now_ms + delay,
            label: label.clone(),
            frame_kind: "CLCW".into(),
            seq_num: Some(clcw.report_value.get()),
            retransmission: false,
            corrupted: false,
            dropped,
            bytes: bytes.clone(),
        });

        if dropped {
            self.push_event(
                "LINK-RET",
                "FAULT",
                format!("{label} — DROPPED ON RETURN LINK"),
                "CLCW lost before reaching FOP-1".into(),
                "warn",
                Some(bytes),
                Some("CLCW"),
            );
        }
    }

    pub fn tick(&mut self, delta_ms: u64) {
        let step = delta_ms.clamp(1, 2000);
        self.now_ms += step;

        // 1. Forward link arrivals → FARM-1
        let mut arrived_fwd = Vec::new();
        let mut remaining_fwd = Vec::new();
        for item in self.forward_wire.drain(..) {
            if item.arrive_ms <= self.now_ms {
                arrived_fwd.push(item);
            } else {
                remaining_fwd.push(item);
            }
        }
        self.forward_wire = remaining_fwd;

        for item in arrived_fwd {
            if item.dropped {
                continue;
            }
            match check_frame(&item.bytes, &self.channels) {
                Ok(valid) => {
                    if let Ok(plain) = valid.into_plain(NoSecurity) {
                        let input = Farm1Input::from_tc(&plain, self.buffer_available);
                        self.drive_farm1(input);
                    }
                }
                Err(rej) => {
                    self.push_event(
                        "FARM-1",
                        "FAULT",
                        format!("FVC Rejected {} ({:?}) → E9", item.label, rej.reason()),
                        "Frame Validation Check failed (FECF/header); fed to FARM-1 as InvalidFrame".into(),
                        "error",
                        Some(item.bytes),
                        Some("TC_FRAME"),
                    );
                    self.drive_farm1(Farm1Input::InvalidFrame);
                }
            }
        }

        // 2. Return link arrivals → FOP-1
        let mut arrived_ret = Vec::new();
        let mut remaining_ret = Vec::new();
        for item in self.return_wire.drain(..) {
            if item.arrive_ms <= self.now_ms {
                arrived_ret.push(item);
            } else {
                remaining_ret.push(item);
            }
        }
        self.return_wire = remaining_ret;

        for item in arrived_ret {
            if item.dropped {
                continue;
            }
            if item.bytes.len() == 4 {
                let arr: [u8; 4] = [item.bytes[0], item.bytes[1], item.bytes[2], item.bytes[3]];
                let input = match Clcw::decode(arr) {
                    Ok(clcw) => {
                        let changed = self.last_logged_clcw != Some(arr);
                        if changed {
                            self.last_logged_clcw = Some(arr);
                            self.push_event(
                                "FOP-1",
                                "CLCW",
                                format!("RX {}", item.label),
                                format!(
                                    "N(R)={} L={} W={} R={} FARM-B={}",
                                    clcw.report_value.get(),
                                    u8::from(clcw.lockout),
                                    u8::from(clcw.wait),
                                    u8::from(clcw.retransmit),
                                    clcw.farm_b_counter.get()
                                ),
                                if clcw.lockout {
                                    "error"
                                } else if clcw.wait || clcw.retransmit {
                                    "warn"
                                } else {
                                    "info"
                                },
                                Some(item.bytes),
                                Some("CLCW"),
                            );
                        }
                        Fop1Input::Clcw(clcw)
                    }
                    Err(_) => Fop1Input::InvalidClcw,
                };
                self.drive_fop1(input);
            }
        }

        // 3. Periodic CLCW emission from FARM-1
        if self.link.clcw_period_ms > 0
            && self.now_ms.saturating_sub(self.last_clcw_ms) >= self.link.clcw_period_ms
        {
            self.last_clcw_ms = self.now_ms;
            self.emit_clcw();
        }

        // 4. FOP-1 Timer T1 expiry check
        if let Some(deadline) = self.fop1.next_deadline()
            && deadline.as_micros() <= self.now_ms * 1000
        {
            self.push_event(
                "FOP-1",
                "FAULT",
                format!(
                    "Timer T1 Expired (tx_count={}/{})",
                    self.fop1.transmission_count(),
                    self.fop1.transmission_limit().get()
                ),
                format!("State = {}", fop_state_info(self.fop1.state()).0),
                "warn",
                None,
                None,
            );
            self.drive_fop1(Fop1Input::Timeout);
        }

        // 5. Optional auto-send Type-AD stream
        if self.link.auto_send_ad
            && self.fop1.state() == Fop1State::Active
            && !self.fop1.wait_queue_occupied()
            && self.now_ms.saturating_sub(self.last_auto_ad_ms) >= self.link.auto_send_period_ms
        {
            self.last_auto_ad_ms = self.now_ms;
            let op = ((self.next_spp_seq % 4) + 1) as u8;
            let tag = match op {
                1 => "HK_REQ",
                2 => "ADCS_SET",
                3 => "PWR_CHK",
                _ => "MEM_SCRUB",
            };
            self.send_ad_command(op, tag);
        }
    }

    pub fn snapshot(&self) -> ObservatorySnapshot {
        let (fop_code, fop_name) = fop_state_info(self.fop1.state());
        let (farm_code, farm_name) = farm_state_info(self.farm1.state());

        let t1_remaining_ms = self.fop1.next_deadline().map(|d| {
            let d_ms = d.as_micros() / 1000;
            d_ms.saturating_sub(self.now_ms)
        });

        let mut in_flight = Vec::with_capacity(self.forward_wire.len() + self.return_wire.len());
        for item in &self.forward_wire {
            let span = item.arrive_ms.saturating_sub(item.sent_ms).max(1) as f64;
            let elapsed = self.now_ms.saturating_sub(item.sent_ms) as f64;
            in_flight.push(InFlightItem {
                id: item.id,
                direction: "FWD".into(),
                sent_ms: item.sent_ms,
                arrive_ms: item.arrive_ms,
                progress: (elapsed / span).clamp(0.0, 1.0),
                label: item.label.clone(),
                frame_kind: item.frame_kind.clone(),
                seq_num: item.seq_num,
                retransmission: item.retransmission,
                corrupted: item.corrupted,
                dropped: item.dropped,
                bytes: item.bytes.clone(),
            });
        }
        for item in &self.return_wire {
            let span = item.arrive_ms.saturating_sub(item.sent_ms).max(1) as f64;
            let elapsed = self.now_ms.saturating_sub(item.sent_ms) as f64;
            in_flight.push(InFlightItem {
                id: item.id,
                direction: "RET".into(),
                sent_ms: item.sent_ms,
                arrive_ms: item.arrive_ms,
                progress: (elapsed / span).clamp(0.0, 1.0),
                label: item.label.clone(),
                frame_kind: item.frame_kind.clone(),
                seq_num: item.seq_num,
                retransmission: false,
                corrupted: false,
                dropped: item.dropped,
                bytes: item.bytes.clone(),
            });
        }

        let cfg = self.farm1.config();
        ObservatorySnapshot {
            now_ms: self.now_ms,
            scid: SCID,
            vcid: VCID,
            scenario: self.scenario.clone(),
            fop1: Fop1Snapshot {
                state_code: fop_code.into(),
                state_name: fop_name.into(),
                v_s: self.fop1.v_s().get(),
                nn_r: self.fop1.nn_r().get(),
                k: self.fop1.sliding_window_k().get(),
                t1_initial_ms: self.fop1.t1_initial().as_micros() / 1000,
                t1_remaining_ms,
                transmission_count: self.fop1.transmission_count(),
                transmission_limit: self.fop1.transmission_limit().get(),
                timeout_type: match self.fop1.timeout_type() {
                    TimeoutType::Tt0 => "TT0 (Alert)".into(),
                    TimeoutType::Tt1 => "TT1 (Suspend)".into(),
                },
                suspend_state: suspend_state_num(self.fop1.suspend_state()),
                sent_queue_len: self.fop1.sent_queue_len(),
                wait_queue_occupied: self.fop1.wait_queue_occupied(),
                ad_out_ready: self.fop1.out_flag_ready(FrameKind::Ad),
                bd_out_ready: self.fop1.out_flag_ready(FrameKind::Bd),
                bc_out_ready: self.fop1.out_flag_ready(FrameKind::Bc),
                confirmed_count: self.confirmed_count,
                negative_count: self.negative_count,
                retransmit_count: self.retransmit_count,
                alert_count: self.alert_count,
            },
            farm1: Farm1Snapshot {
                state_code: farm_code.into(),
                state_name: farm_name.into(),
                v_r: self.farm1.v_r().get(),
                window_w: cfg.window.width(),
                pw: cfg.window.positive(),
                nw: cfg.window.negative(),
                lockout: self.farm1.lockout_flag(),
                wait: self.farm1.wait_flag(),
                retransmit: self.farm1.retransmit_flag(),
                farm_b_counter: self.farm1.farm_b_counter().get(),
                buffer_available: self.buffer_available,
                clcw_bytes: self.farm1.clcw().to_octets().to_vec(),
                delivered_ad: self.delivered_ad,
                delivered_bd: self.delivered_bd,
                discarded: self.discarded,
            },
            link: self.link.clone(),
            one_shot_faults: self.faults.clone(),
            in_flight,
            events: self.events.clone(),
        }
    }
}
