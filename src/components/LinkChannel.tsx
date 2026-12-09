import { ArrowLeft, ArrowRight, Flame, HardDrive, RadioTower, Skull, Zap } from 'lucide-react';
import type { InFlightItem, LinkConfig, OneShotFaults, SelectedCapture } from '../types/ccsds';

interface LinkChannelProps {
  inFlight: InFlightItem[];
  link: LinkConfig;
  faults: OneShotFaults;
  bufferAvailable: boolean;
  showAdvanced: boolean;
  hoverPaused: boolean;
  onHoverPause: (paused: boolean) => void;
  onInspect: (capture: SelectedCapture) => void;
  onArmFault: (fault: 'drop_tc' | 'corrupt_tc' | 'dup_tc' | 'drop_clcw') => void;
  onToggleBuffer: () => void;
  onLockoutProbe: () => void;
  onUpdateLink: (next: LinkConfig) => void;
}

function chipClass(item: InFlightItem): string {
  const classes = ['packet-chip'];
  if (item.corrupted) {
    classes.push('chip-corrupt');
  } else if (item.frame_kind === 'AD') {
    classes.push('chip-ad');
  } else if (item.frame_kind === 'BD') {
    classes.push('chip-bd');
  } else if (item.frame_kind === 'BC') {
    classes.push('chip-bc');
  } else {
    classes.push('chip-clcw');
  }
  if (item.dropped) {
    classes.push('chip-dropped');
  }
  return classes.join(' ');
}

export function LinkChannel({
  inFlight,
  link,
  faults,
  bufferAvailable,
  showAdvanced,
  hoverPaused,
  onHoverPause,
  onInspect,
  onArmFault,
  onToggleBuffer,
  onLockoutProbe,
  onUpdateLink,
}: LinkChannelProps) {
  const fwdItems = inFlight.filter((i) => i.direction === 'FWD');
  const retItems = inFlight.filter((i) => i.direction === 'RET');

  return (
    <section className="panel">
      <div className="panel-header">
        <div className="panel-title">
          <RadioTower size={14} color="var(--violet)" />
          RF Space Link
        </div>
        <span style={{ fontSize: 11, color: hoverPaused ? 'var(--amber)' : 'var(--text-muted)' }}>
          {hoverPaused ? 'Paused on hover — click to dissect' : 'Hover a frame to pause & read'}
        </span>
      </div>

      <div className="panel-body">
        <div
          className="link-lanes"
          onMouseEnter={() => onHoverPause(true)}
          onMouseLeave={() => onHoverPause(false)}
        >
          {/* Uplink */}
          <div className="lane-box">
            <div className="lane-header">
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--cyan)' }}>
                Uplink · Ground → Spacecraft (TC)
                <ArrowRight size={12} />
              </span>
              <span>{link.forward_delay_ms} ms</span>
            </div>
            <div className="lane-track">
              <div className="lane-centerline" />
              {fwdItems.map((item) => {
                const leftPct = 8 + item.progress * 84;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={chipClass(item)}
                    style={{ left: `${leftPct}%` }}
                    onClick={() =>
                      onInspect({
                        title: `In-Flight ${item.label}`,
                        bytes: item.bytes,
                        protocolHint: 'TC_FRAME',
                      })
                    }
                    title={`Click to inspect ${item.label} (${item.bytes.length} B)`}
                  >
                    {item.label}
                  </button>
                );
              })}
            </div>
          </div>

          {/* Downlink */}
          <div className="lane-box">
            <div className="lane-header">
              <span style={{ display: 'inline-flex', alignItems: 'center', gap: 5, color: 'var(--violet)' }}>
                <ArrowLeft size={12} />
                Downlink · Spacecraft → Ground (CLCW)
              </span>
              <span>{link.return_delay_ms} ms</span>
            </div>
            <div className="lane-track">
              <div className="lane-centerline ret" />
              {retItems.map((item) => {
                const leftPct = 92 - item.progress * 84;
                return (
                  <button
                    key={item.id}
                    type="button"
                    className={chipClass(item)}
                    style={{ left: `${leftPct}%` }}
                    onClick={() =>
                      onInspect({
                        title: `In-Flight ${item.label}`,
                        bytes: item.bytes,
                        protocolHint: 'CLCW',
                      })
                    }
                    title={`Click to inspect ${item.label} (4 B CLCW)`}
                  >
                    {item.label}
                  </button>
                );
              })}
            </div>
          </div>
        </div>

        {/* Simple, clear fault experiments */}
        <div>
          <div className="section-label">Inject a Fault (Next Frame)</div>
          <div className="btn-row">
            <button
              className={`btn btn-sm ${faults.drop_next_tc ? 'btn-armed' : 'btn-rose'}`}
              onClick={() => onArmFault('drop_tc')}
            >
              <Skull size={11} />
              {faults.drop_next_tc ? 'Armed: Drop' : 'Drop Next'}
            </button>
            <button
              className={`btn btn-sm ${faults.corrupt_next_tc ? 'btn-armed' : 'btn-amber'}`}
              onClick={() => onArmFault('corrupt_tc')}
            >
              <Flame size={11} />
              {faults.corrupt_next_tc ? 'Armed: Bit-Flip' : 'Corrupt Bit'}
            </button>
            <button
              className={`btn btn-sm ${!bufferAvailable ? 'btn-armed' : ''}`}
              onClick={onToggleBuffer}
            >
              <HardDrive size={11} />
              {bufferAvailable ? 'Stall Spacecraft' : 'Release Buffer'}
            </button>
            <button className="btn btn-rose btn-sm" onClick={onLockoutProbe}>
              <Zap size={11} />
              Trigger Lockout
            </button>
          </div>
        </div>

        {/* Progressive disclosure: continuous sliders & extra fault controls */}
        {showAdvanced && (
          <div className="advanced-block">
            <div
              style={{
                display: 'flex',
                justifyContent: 'space-between',
                alignItems: 'center',
                marginBottom: 8,
              }}
            >
              <label
                style={{
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 6,
                  fontSize: 11,
                  color: 'var(--text-secondary)',
                  cursor: 'pointer',
                }}
              >
                <input
                  type="checkbox"
                  checked={link.auto_send_ad}
                  onChange={(e) =>
                    onUpdateLink({ ...link, auto_send_ad: e.target.checked })
                  }
                />
                Auto-Stream AD Commands
              </label>
              <div className="btn-row">
                <button
                  className={`btn btn-sm ${faults.dup_next_tc ? 'btn-armed' : ''}`}
                  onClick={() => onArmFault('dup_tc')}
                >
                  Dup TC
                </button>
                <button
                  className={`btn btn-sm ${faults.drop_next_clcw ? 'btn-armed' : 'btn-violet'}`}
                  onClick={() => onArmFault('drop_clcw')}
                >
                  Drop CLCW
                </button>
              </div>
            </div>

            <div className="slider-grid">
              <div className="slider-item">
                <div className="slider-label">
                  <span>Fwd Loss</span>
                  <span>{link.forward_loss_pct}%</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={60}
                  value={link.forward_loss_pct}
                  onChange={(e) =>
                    onUpdateLink({ ...link, forward_loss_pct: Number(e.target.value) })
                  }
                />
              </div>
              <div className="slider-item">
                <div className="slider-label">
                  <span>Fwd Bit-Flip</span>
                  <span>{link.forward_corrupt_pct}%</span>
                </div>
                <input
                  type="range"
                  min={0}
                  max={60}
                  value={link.forward_corrupt_pct}
                  onChange={(e) =>
                    onUpdateLink({ ...link, forward_corrupt_pct: Number(e.target.value) })
                  }
                />
              </div>
              <div className="slider-item">
                <div className="slider-label">
                  <span>One-Way Delay</span>
                  <span>{link.forward_delay_ms} ms</span>
                </div>
                <input
                  type="range"
                  min={200}
                  max={3000}
                  step={100}
                  value={link.forward_delay_ms}
                  onChange={(e) => {
                    const ms = Number(e.target.value);
                    onUpdateLink({ ...link, forward_delay_ms: ms, return_delay_ms: ms });
                  }}
                />
              </div>
              <div className="slider-item">
                <div className="slider-label">
                  <span>CLCW Period</span>
                  <span>{link.clcw_period_ms} ms</span>
                </div>
                <input
                  type="range"
                  min={300}
                  max={2500}
                  step={100}
                  value={link.clcw_period_ms}
                  onChange={(e) =>
                    onUpdateLink({ ...link, clcw_period_ms: Number(e.target.value) })
                  }
                />
              </div>
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
