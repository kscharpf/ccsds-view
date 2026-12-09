export interface LinkConfig {
  forward_loss_pct: number;
  forward_corrupt_pct: number;
  forward_dup_pct: number;
  forward_delay_ms: number;
  return_loss_pct: number;
  return_delay_ms: number;
  clcw_period_ms: number;
  auto_send_ad: boolean;
  auto_send_period_ms: number;
}

export interface OneShotFaults {
  drop_next_tc: boolean;
  corrupt_next_tc: boolean;
  dup_next_tc: boolean;
  drop_next_clcw: boolean;
}

export interface InFlightItem {
  id: number;
  direction: 'FWD' | 'RET';
  sent_ms: number;
  arrive_ms: number;
  progress: number;
  label: string;
  frame_kind: 'AD' | 'BD' | 'BC' | 'CLCW';
  seq_num?: number | null;
  retransmission: boolean;
  corrupted: boolean;
  dropped: boolean;
  bytes: number[];
}

export interface ObsEvent {
  id: number;
  time_ms: number;
  actor: 'FOP-1' | 'FARM-1' | 'LINK-FWD' | 'LINK-RET' | 'APP';
  kind: string;
  summary: string;
  detail: string;
  severity: 'info' | 'success' | 'warn' | 'error';
  frame_bytes?: number[] | null;
  frame_protocol?: 'TC_FRAME' | 'CLCW' | null;
}

export interface Fop1Snapshot {
  state_code: string;
  state_name: string;
  v_s: number;
  nn_r: number;
  k: number;
  t1_initial_ms: number;
  t1_remaining_ms?: number | null;
  transmission_count: number;
  transmission_limit: number;
  timeout_type: string;
  suspend_state: number;
  sent_queue_len: number;
  wait_queue_occupied: boolean;
  ad_out_ready: boolean;
  bd_out_ready: boolean;
  bc_out_ready: boolean;
  confirmed_count: number;
  negative_count: number;
  retransmit_count: number;
  alert_count: number;
}

export interface Farm1Snapshot {
  state_code: string;
  state_name: string;
  v_r: number;
  window_w: number;
  pw: number;
  nw: number;
  lockout: boolean;
  wait: boolean;
  retransmit: boolean;
  farm_b_counter: number;
  buffer_available: boolean;
  clcw_bytes: number[];
  delivered_ad: number;
  delivered_bd: number;
  discarded: number;
}

export interface ObservatorySnapshot {
  now_ms: number;
  scid: number;
  vcid: number;
  scenario: string;
  fop1: Fop1Snapshot;
  farm1: Farm1Snapshot;
  link: LinkConfig;
  one_shot_faults: OneShotFaults;
  in_flight: InFlightItem[];
  events: ObsEvent[];
}

export interface DissectedField {
  id: string;
  name: string;
  bit_start: number;
  bit_len: number;
  raw_bits: string;
  raw_hex: string;
  value: string;
  clause: string;
  status: 'ok' | 'warn' | 'error';
}

export interface DissectedSection {
  id: string;
  name: string;
  standard: string;
  color: 'cyan' | 'emerald' | 'amber' | 'violet' | 'rose' | 'slate';
  bit_start: number;
  bit_len: number;
  fields: DissectedField[];
}

export interface DissectedPacket {
  protocol: string;
  summary: string;
  valid: boolean;
  validation_notes: string[];
  raw_hex: string;
  bytes: number[];
  sections: DissectedSection[];
}

export interface SelectedCapture {
  title: string;
  bytes: number[];
  protocolHint?: 'TC_FRAME' | 'CLCW';
}
