import { Cpu, Eye } from 'lucide-react';
import type { Farm1Snapshot, SelectedCapture } from '../types/ccsds';

interface Farm1PanelProps {
  farm1: Farm1Snapshot;
  showAdvanced: boolean;
  onSetBuffer: (available: boolean) => void;
  onInspect: (capture: SelectedCapture) => void;
}

const FARM_STATES = [
  { code: 'S1', name: 'Open' },
  { code: 'S2', name: 'Wait' },
  { code: 'S3', name: 'Lockout' },
];

function farmStateClass(code: string): string {
  if (code === 'S1') return 'state-ok';
  if (code === 'S2') return 'state-warn';
  return 'state-error';
}

function farmNodeClass(code: string, active: string): string {
  if (code !== active) return 'fsm-node';
  if (code === 'S1') return 'fsm-node active-ok';
  if (code === 'S2') return 'fsm-node active-warn';
  return 'fsm-node active-error';
}

export function Farm1Panel({
  farm1,
  showAdvanced,
  onSetBuffer,
  onInspect,
}: Farm1PanelProps) {
  const clcwHex = farm1.clcw_bytes
    .map((b) => b.toString(16).toUpperCase().padStart(2, '0'))
    .join(' ');

  const nwStart = (farm1.v_r - farm1.nw + 256) % 256;
  const pwEnd = (farm1.v_r + farm1.pw - 1) % 256;
  const anyFlag = farm1.lockout || farm1.wait || farm1.retransmit;

  return (
    <section className="panel">
      <div className="panel-header">
        <div className="panel-title">
          <Cpu size={14} color="var(--emerald)" />
          Spacecraft · FARM-1
        </div>
        <span className={`state-pill ${farmStateClass(farm1.state_code)}`}>
          {farm1.state_code} · {farm1.state_name}
        </span>
      </div>

      <div className="panel-body">
        {/* Core 3 metrics */}
        <div className="stat-grid">
          <div className="stat-card">
            <div className="stat-label">Expecting V(R)</div>
            <div className="stat-value" style={{ color: 'var(--emerald)' }}>
              {farm1.v_r}
            </div>
          </div>
          <div className="stat-card">
            <div className="stat-label">Delivered</div>
            <div className="stat-value">{farm1.delivered_ad}</div>
          </div>
          <div className="stat-card">
            <div className="stat-label">Discarded</div>
            <div
              className="stat-value"
              style={{ color: farm1.discarded > 0 ? 'var(--rose)' : 'var(--text-muted)' }}
            >
              {farm1.discarded}
            </div>
          </div>
        </div>

        {/* Clean status / active flags */}
        <div className="stat-card" style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}>
          <div>
            <div className="stat-label">Receiver Status</div>
            <div style={{ marginTop: 3, display: 'flex', gap: 5, flexWrap: 'wrap' }}>
              {!anyFlag && (
                <span style={{ color: 'var(--emerald)', fontSize: 12, fontWeight: 500 }}>
                  Accepting commands in order
                </span>
              )}
              {farm1.lockout && <span className="state-pill state-error">LOCKOUT</span>}
              {farm1.wait && <span className="state-pill state-warn">WAIT (Buffer Full)</span>}
              {farm1.retransmit && <span className="state-pill state-warn">RETRANSMIT REQ</span>}
            </div>
          </div>
          {!farm1.buffer_available && (
            <button
              className="btn btn-emerald btn-sm"
              onClick={() => onSetBuffer(true)}
            >
              Release Buffer
            </button>
          )}
        </div>

        {/* Live CLCW inspect */}
        <button
          className="btn btn-violet"
          style={{ justifyContent: 'center', padding: '7px 12px' }}
          onClick={() =>
            onInspect({
              title: `Live Spacecraft CLCW (N(R)=${farm1.v_r})`,
              bytes: farm1.clcw_bytes,
              protocolHint: 'CLCW',
            })
          }
        >
          <Eye size={13} />
          Inspect Live CLCW ({clcwHex})
        </button>

        {/* Progressive disclosure: Advanced FARM-1 details */}
        {showAdvanced && (
          <div className="advanced-block">
            <div className="section-label">FARM-1 States (232.1 §6.1)</div>
            <div className="fsm-strip">
              {FARM_STATES.map((s) => (
                <div key={s.code} className={farmNodeClass(s.code, farm1.state_code)}>
                  <div>{s.code}</div>
                  <div style={{ fontSize: 9, opacity: 0.85 }}>{s.name}</div>
                </div>
              ))}
            </div>

            <div className="section-label" style={{ marginTop: 8 }}>
              Sliding Window (W={farm1.window_w}) · NW [{nwStart}..{(farm1.v_r + 255) % 256}] · PW [{(farm1.v_r + 1) % 256}..{pwEnd}] · FARM-B={farm1.farm_b_counter}
            </div>
            <div className="window-bar">
              <div className="win-nw" style={{ width: '24%' }}>
                NW ({farm1.nw})
              </div>
              <div className="win-vr">V(R)={farm1.v_r}</div>
              <div className="win-pw" style={{ width: '24%' }}>
                PW ({farm1.pw})
              </div>
              <div className="win-lock">Lockout ({256 - farm1.window_w})</div>
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
