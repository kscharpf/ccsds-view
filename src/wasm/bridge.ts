import init, {
  Cop1Session,
  dissect_frame,
  dissect_hex,
} from './pkg/ccsds_view_wasm';
import type {
  DissectedPacket,
  LinkConfig,
  ObservatorySnapshot,
} from '../types/ccsds';

let initPromise: Promise<void> | null = null;

export function ensureWasm(): Promise<void> {
  if (!initPromise) {
    initPromise = init().then(() => undefined);
  }
  return initPromise;
}

export class ObservatoryBridge {
  private session: Cop1Session;

  constructor(scenario: string) {
    this.session = new Cop1Session(scenario);
  }

  free(): void {
    this.session.free();
  }

  reset(scenario: string): ObservatorySnapshot {
    this.session.reset(scenario);
    return this.snapshot();
  }

  snapshot(): ObservatorySnapshot {
    return this.session.snapshot() as ObservatorySnapshot;
  }

  tick(deltaMs: number): ObservatorySnapshot {
    return this.session.tick(deltaMs) as ObservatorySnapshot;
  }

  sendAd(opcode: number, tag: string): ObservatorySnapshot {
    return this.session.send_ad(opcode, tag) as ObservatorySnapshot;
  }

  sendBd(opcode: number, tag: string): ObservatorySnapshot {
    return this.session.send_bd(opcode, tag) as ObservatorySnapshot;
  }

  directive(name: string, arg?: number): ObservatorySnapshot {
    return this.session.directive(name, arg) as ObservatorySnapshot;
  }

  setFarmBuffer(available: boolean): ObservatorySnapshot {
    return this.session.set_farm_buffer(available) as ObservatorySnapshot;
  }

  triggerLockoutProbe(): ObservatorySnapshot {
    return this.session.trigger_lockout_probe() as ObservatorySnapshot;
  }

  armFault(fault: 'drop_tc' | 'corrupt_tc' | 'dup_tc' | 'drop_clcw'): ObservatorySnapshot {
    return this.session.arm_fault(fault) as ObservatorySnapshot;
  }

  setLinkConfig(cfg: LinkConfig): ObservatorySnapshot {
    return this.session.set_link_config(cfg) as ObservatorySnapshot;
  }
}

export function dissectBytes(
  bytes: number[] | Uint8Array,
  protocolHint?: 'TC_FRAME' | 'CLCW',
): DissectedPacket {
  const arr = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  return dissect_frame(arr, protocolHint) as DissectedPacket;
}

export function dissectHexString(
  hex: string,
  protocolHint?: 'TC_FRAME' | 'CLCW',
): DissectedPacket {
  return dissect_hex(hex, protocolHint) as DissectedPacket;
}
