import { useState } from 'react';
import { Search } from 'lucide-react';
import type { ObsEvent, SelectedCapture } from '../types/ccsds';

interface EventLogProps {
  events: ObsEvent[];
  selectedEventId: number | null;
  onSelectEvent: (ev: ObsEvent, capture: SelectedCapture) => void;
  embedded?: boolean;
}

type FilterMode = 'all' | 'wire' | 'faults';

function actorClass(actor: ObsEvent['actor']): string {
  if (actor === 'FOP-1') return 'ev-actor actor-fop';
  if (actor === 'FARM-1') return 'ev-actor actor-farm';
  if (actor === 'LINK-FWD' || actor === 'LINK-RET') return 'ev-actor actor-link';
  return 'ev-actor actor-app';
}

export function EventLog({
  events,
  selectedEventId,
  onSelectEvent,
}: EventLogProps) {
  const [filter, setFilter] = useState<FilterMode>('all');

  const filtered = [...events]
    .reverse()
    .filter((ev) => {
      if (filter === 'wire') return Boolean(ev.frame_bytes && ev.frame_bytes.length > 0);
      if (filter === 'faults') return ev.severity === 'warn' || ev.severity === 'error';
      return true;
    });

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%', minHeight: 0 }}>
      <div className="subtoolbar">
        <div className="btn-row">
          <button
            className={`btn btn-sm ${filter === 'all' ? 'btn-primary' : ''}`}
            onClick={() => setFilter('all')}
          >
            All ({events.length})
          </button>
          <button
            className={`btn btn-sm ${filter === 'wire' ? 'btn-primary' : ''}`}
            onClick={() => setFilter('wire')}
          >
            Frames & CLCWs
          </button>
          <button
            className={`btn btn-sm ${filter === 'faults' ? 'btn-rose' : ''}`}
            onClick={() => setFilter('faults')}
          >
            Faults & Alerts
          </button>
        </div>
        <span style={{ fontSize: 11, color: 'var(--text-muted)' }}>
          Click any row with a byte badge to inspect it in the Frame Dissector
        </span>
      </div>

      <div className="panel-body" style={{ padding: '8px 12px' }}>
        <div className="event-list">
          {filtered.map((ev) => {
            const hasBytes = Boolean(ev.frame_bytes && ev.frame_bytes.length > 0);
            const isSelected = selectedEventId === ev.id;
            const secStr = `${(ev.time_ms / 1000).toFixed(2)}s`;

            return (
              <div
                key={ev.id}
                className={`event-row sev-${ev.severity} ${hasBytes ? 'clickable' : ''} ${isSelected ? 'selected' : ''}`}
                onClick={() => {
                  if (hasBytes && ev.frame_bytes) {
                    onSelectEvent(ev, {
                      title: `${ev.actor} @ T+${secStr} · ${ev.summary}`,
                      bytes: ev.frame_bytes,
                      protocolHint: ev.frame_protocol ?? undefined,
                    });
                  }
                }}
              >
                <span className="ev-time">T+{secStr}</span>
                <span className={actorClass(ev.actor)}>{ev.actor}</span>
                <div style={{ minWidth: 0 }}>
                  <div className="ev-summary">{ev.summary}</div>
                  <div className="ev-detail">{ev.detail}</div>
                </div>
                {hasBytes ? (
                  <span className="inspect-tag" title="Click to dissect raw octets">
                    <Search size={9} style={{ marginRight: 3, verticalAlign: 'middle' }} />
                    Inspect {ev.frame_bytes!.length}B
                  </span>
                ) : (
                  <span />
                )}
              </div>
            );
          })}
          {filtered.length === 0 && (
            <div style={{ color: 'var(--text-muted)', padding: 20, textAlign: 'center' }}>
              No events match this filter yet.
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
