import { Send, ShieldAlert, Terminal, Zap } from 'lucide-react';
import type { Fop1Snapshot } from '../types/ccsds';

interface Fop1PanelProps {
  fop1: Fop1Snapshot;
  showAdvanced: boolean;
  onSendAd: () => void;
  onSendBd: () => void;
  onDirective: (name: string, arg?: number) => void;
}

const FOP_STATES = [
  { code: 'S1', short: 'Active' },
  { code: 'S2', short: 'Retx' },
  { code: 'S3', short: 'Wait' },
  { code: 'S4', short: 'Init' },
  { code: 'S5', short: 'InitBC' },
  { code: 'S6', short: 'Idle' },
];

function fopStateClass(code: string): string {
  if (code === 'S1') return 'state-ok';
  if (code === 'S2' || code === 'S3') return 'state-warn';
  if (code === 'S4' || code === 'S5') return 'state-info';
  return 'state-idle';
}

function fopNodeClass(code: string, active: string): string {
  if (code !== active) return 'fsm-node';
  if (code === 'S1') return 'fsm-node active-ok';
  if (code === 'S2' || code === 'S3') return 'fsm-node active-warn';
  if (code === 'S4' || code === 'S5') return 'fsm-node active-info';
  return 'fsm-node active-error';
}

export function Fop1Panel({
  fop1,
  showAdvanced,
  onSendAd,
  onSendBd,
  onDirective,
}: Fop1PanelProps) {
  const t1Pct =
    fop1.t1_remaining_ms != null && fop1.t1_initial_ms > 0
      ? Math.max(0, Math.min(100, (fop1.t1_remaining_ms / fop1.t1_initial_ms) * 100))
      : 0;

  return (
    <section className="panel">
      <div className="panel-header">
        <div className="panel-title">
          <Terminal size={14} color="var(--cyan)" />
          Ground · FOP-1
        </div>
        <span className={`state-pill ${fopStateClass(fop1.state_code)}`}>
          {fop1.state_code} · {fop1.state_name}
        </span>
      </div>

      <div className="panel-body">
        {/* Core 3 metrics */}
        <div className="stat-grid">
          <div className="stat-card">
            <div className="stat-label">Next Send V(S)</div>
            <div className="stat-value" style={{ color: 'var(--cyan)' }}>
              {fop1.v_s}
            </div>
          </div>
          <div className="stat-card">
            <div className="stat-label">Acked NN(R)</div>
            <div className="stat-value" style={{ color: 'var(--emerald)' }}>
              {fop1.nn_r}
            </div>
          </div>
          <div className="stat-card">
            <div className="stat-label">Unacked Queue</div>
            <div className="stat-value">
              {fop1.sent_queue_len}
              <span style={{ fontSize: 11, color: 'var(--text-muted)', fontWeight: 400 }}>
                {' '}
                / {fop1.k}
              </span>
            </div>
          </div>
        </div>

        {/* Timer T1 */}
        <div>
          <div
            style={{
              display: 'flex',
              justifyContent: 'space-between',
              fontSize: 11,
              fontFamily: 'var(--font-mono)',
              color: 'var(--text-secondary)',
              marginBottom: 4,
            }}
          >
            <span>Retransmit Timer T1</span>
            <span>
              {fop1.t1_remaining_ms != null
                ? `${(fop1.t1_remaining_ms / 1000).toFixed(1)}s left (try ${fop1.transmission_count}/${fop1.transmission_limit})`
                : 'Idle'}
            </span>
          </div>
          <div className="bar-track">
            <div
              className="bar-fill"
              style={{
                width: `${t1Pct}%`,
                background:
                  t1Pct > 35
                    ? 'var(--cyan)'
                    : t1Pct > 0
                      ? 'var(--rose)'
                      : 'transparent',
              }}
            />
          </div>
        </div>

        {/* Primary Action */}
        <div className="btn-row" style={{ alignItems: 'center' }}>
          <button
            className="btn btn-primary"
            style={{ flex: 1, justifyContent: 'center', padding: '7px 12px' }}
            onClick={onSendAd}
            disabled={fop1.state_code === 'S6'}
            title="Send one Sequence-Controlled Type-AD telecommand"
          >
            <Send size={13} />
            Send Command (AD)
          </button>
          {fop1.state_code === 'S6' && (
            <button
              className="btn btn-emerald"
              onClick={() => onDirective('init_no_clcw')}
            >
              Start Link
            </button>
          )}
        </div>

        {fop1.alert_count > 0 && (
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 6 }}>
            <span className="state-pill state-error">
              <ShieldAlert size={11} />
              {fop1.alert_count} Protocol Alert{fop1.alert_count > 1 ? 's' : ''}
            </span>
            <button
              className="btn btn-amber btn-sm"
              onClick={() => onDirective('init_unlock')}
            >
              Recover (Init + Unlock)
            </button>
          </div>
        )}

        {/* Progressive disclosure: Advanced FOP-1 controls */}
        {showAdvanced && (
          <div className="advanced-block">
            <div className="section-label">FOP-1 States (232.1 §5.1)</div>
            <div className="fsm-strip">
              {FOP_STATES.map((s) => (
                <div key={s.code} className={fopNodeClass(s.code, fop1.state_code)}>
                  <div>{s.code}</div>
                  <div style={{ fontSize: 9, opacity: 0.8 }}>{s.short}</div>
                </div>
              ))}
            </div>

            <div className="section-label" style={{ marginTop: 8 }}>
              Expedited & Management Directives
            </div>
            <div className="btn-row">
              <button className="btn btn-emerald btn-sm" onClick={onSendBd}>
                <Zap size={11} />
                Send BD
              </button>
              <button className="btn btn-sm" onClick={() => onDirective('init_no_clcw')}>
                Init
              </button>
              <button className="btn btn-sm" onClick={() => onDirective('init_clcw')}>
                Init (CLCW)
              </button>
              <button className="btn btn-amber btn-sm" onClick={() => onDirective('init_unlock')}>
                Init + Unlock
              </button>
              <button
                className="btn btn-amber btn-sm"
                onClick={() => onDirective('init_set_vr', 0)}
              >
                Set V(R)=0
              </button>
              <button className="btn btn-rose btn-sm" onClick={() => onDirective('terminate')}>
                Terminate
              </button>
              {fop1.suspend_state > 0 && (
                <button className="btn btn-emerald btn-sm" onClick={() => onDirective('resume')}>
                  Resume
                </button>
              )}
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
