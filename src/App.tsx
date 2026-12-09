import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { Activity, Info, Microscope } from 'lucide-react';
import { TopBar } from './components/TopBar';
import { Fop1Panel } from './components/Fop1Panel';
import { LinkChannel } from './components/LinkChannel';
import { Farm1Panel } from './components/Farm1Panel';
import { EventLog } from './components/EventLog';
import { FrameDissector } from './components/FrameDissector';
import type {
  LinkConfig,
  ObsEvent,
  ObservatorySnapshot,
  SelectedCapture,
} from './types/ccsds';
import { ensureWasm, ObservatoryBridge } from './wasm/bridge';

const TICK_MS = 50;

function buildNarratorText(snap: ObservatorySnapshot): {
  tone: 'info' | 'ok' | 'warn' | 'error';
  text: string;
} {
  if (snap.farm1.lockout) {
    return {
      tone: 'error',
      text: 'Spacecraft FARM-1 is in LOCKOUT (received an out-of-window sequence number). Ground must send "Init + Unlock" to clear Lockout and resume.',
    };
  }
  if (snap.farm1.wait) {
    return {
      tone: 'warn',
      text: 'Spacecraft FARM-1 is in WAIT (delivery buffer full). Click "Release Buffer" on the spacecraft to let commands flow again.',
    };
  }
  if (snap.fop1.state_code === 'S6') {
    return {
      tone: 'warn',
      text: 'Ground FOP-1 is in S6 Initial (stopped). Click "Start Link" or "Recover (Init + Unlock)" to bring the AD link back online.',
    };
  }
  if (snap.fop1.state_code === 'S2' || snap.fop1.state_code === 'S3') {
    return {
      tone: 'warn',
      text: `Ground FOP-1 entered ${snap.fop1.state_code} (${snap.fop1.state_name}) — retransmitting unacknowledged frame(s) starting at NN(R)=${snap.fop1.nn_r}.`,
    };
  }
  const latest = snap.events[snap.events.length - 1];
  if (snap.in_flight.some((f) => f.direction === 'FWD')) {
    return {
      tone: 'info',
      text: 'Command frame is traveling across the Uplink to the Spacecraft. Click the moving chip to dissect its raw CCSDS octets.',
    };
  }
  if (snap.fop1.confirmed_count > 0 && snap.fop1.sent_queue_len === 0) {
    return {
      tone: 'ok',
      text: `All ${snap.fop1.confirmed_count} command(s) confirmed in order (V(S)=${snap.fop1.v_s}, V(R)=${snap.farm1.v_r}). Click "Send Command (AD)" or arm a fault to test COP-1 recovery.`,
    };
  }
  if (latest) {
    return {
      tone: latest.severity === 'error' ? 'error' : latest.severity === 'warn' ? 'warn' : 'info',
      text: `${latest.actor}: ${latest.summary} — ${latest.detail}`,
    };
  }
  return {
    tone: 'info',
    text: 'Link is active. Click "Send Command (AD)" to trace one frame from Ground to Spacecraft and back via CLCW.',
  };
}

export default function App() {
  const bridgeRef = useRef<ObservatoryBridge | null>(null);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [snapshot, setSnapshot] = useState<ObservatorySnapshot | null>(null);
  const [running, setRunning] = useState(true);
  const [hoverPaused, setHoverPaused] = useState(false);
  const [speed, setSpeed] = useState(1);
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [bottomTab, setBottomTab] = useState<'log' | 'dissector'>('dissector');
  const [selectedCapture, setSelectedCapture] = useState<SelectedCapture | null>(null);
  const [selectedEventId, setSelectedEventId] = useState<number | null>(null);

  const pickInitialCapture = useCallback((snap: ObservatorySnapshot) => {
    const firstFrame = [...snap.events]
      .reverse()
      .find((e) => Boolean(e.frame_bytes && e.frame_bytes.length > 0));
    if (firstFrame && firstFrame.frame_bytes) {
      setSelectedEventId(firstFrame.id);
      setSelectedCapture({
        title: `${firstFrame.actor} @ T+${(firstFrame.time_ms / 1000).toFixed(2)}s · ${firstFrame.summary}`,
        bytes: firstFrame.frame_bytes,
        protocolHint: firstFrame.frame_protocol ?? undefined,
      });
    } else {
      setSelectedEventId(null);
      setSelectedCapture(null);
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    ensureWasm()
      .then(() => {
        if (cancelled) return;
        const bridge = new ObservatoryBridge('nominal');
        bridgeRef.current = bridge;
        const initial = bridge.snapshot();
        setSnapshot(initial);
        pickInitialCapture(initial);
        setReady(true);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });

    return () => {
      cancelled = true;
      bridgeRef.current?.free();
      bridgeRef.current = null;
    };
  }, [pickInitialCapture]);

  useEffect(() => {
    if (!ready || !running || hoverPaused) return;
    const id = window.setInterval(() => {
      const bridge = bridgeRef.current;
      if (!bridge) return;
      const stepMs = Math.max(10, Math.round(TICK_MS * speed));
      setSnapshot(bridge.tick(stepMs));
    }, TICK_MS);
    return () => window.clearInterval(id);
  }, [ready, running, hoverPaused, speed]);

  const narrator = useMemo(
    () => (snapshot ? buildNarratorText(snapshot) : null),
    [snapshot],
  );

  const handleStep = () => {
    if (!bridgeRef.current) return;
    setSnapshot(bridgeRef.current.tick(100));
  };

  const handleReset = () => {
    if (!bridgeRef.current || !snapshot) return;
    const next = bridgeRef.current.reset(snapshot.scenario);
    setSnapshot(next);
    pickInitialCapture(next);
  };

  const handleChangeScenario = (scenario: string) => {
    if (!bridgeRef.current) return;
    const next = bridgeRef.current.reset(scenario);
    setSnapshot(next);
    pickInitialCapture(next);
  };

  const handleSendAd = () => {
    if (!bridgeRef.current) return;
    const next = bridgeRef.current.sendAd(0x10, 'CMD_AD');
    setSnapshot(next);
    const newestTx = [...next.events]
      .reverse()
      .find((e) => e.frame_protocol === 'TC_FRAME' && e.frame_bytes);
    if (newestTx && newestTx.frame_bytes) {
      setSelectedEventId(newestTx.id);
      setSelectedCapture({
        title: `${newestTx.actor} @ T+${(newestTx.time_ms / 1000).toFixed(2)}s · ${newestTx.summary}`,
        bytes: newestTx.frame_bytes,
        protocolHint: 'TC_FRAME',
      });
    }
  };

  const handleSendBd = () => {
    if (!bridgeRef.current) return;
    setSnapshot(bridgeRef.current.sendBd(0x20, 'EXPED_BD'));
  };

  const handleDirective = (name: string, arg?: number) => {
    if (!bridgeRef.current) return;
    setSnapshot(bridgeRef.current.directive(name, arg));
  };

  const handleSetBuffer = (available: boolean) => {
    if (!bridgeRef.current) return;
    setSnapshot(bridgeRef.current.setFarmBuffer(available));
  };

  const handleArmFault = (fault: 'drop_tc' | 'corrupt_tc' | 'dup_tc' | 'drop_clcw') => {
    if (!bridgeRef.current) return;
    setSnapshot(bridgeRef.current.armFault(fault));
  };

  const handleLockoutProbe = () => {
    if (!bridgeRef.current) return;
    setSnapshot(bridgeRef.current.triggerLockoutProbe());
  };

  const handleUpdateLink = (cfg: LinkConfig) => {
    if (!bridgeRef.current) return;
    setSnapshot(bridgeRef.current.setLinkConfig(cfg));
  };

  const handleInspect = (capture: SelectedCapture) => {
    setSelectedEventId(null);
    setSelectedCapture(capture);
    setBottomTab('dissector');
  };

  const handleSelectEvent = (ev: ObsEvent, capture: SelectedCapture) => {
    setSelectedEventId(ev.id);
    setSelectedCapture(capture);
    setBottomTab('dissector');
  };

  if (error) {
    return (
      <div style={{ padding: 32, color: 'var(--rose)', fontFamily: 'var(--font-mono)' }}>
        Failed to initialize metal-ccsds WASM engine: {error}
      </div>
    );
  }

  if (!ready || !snapshot) {
    return (
      <div style={{ padding: 32, color: 'var(--cyan)', fontFamily: 'var(--font-mono)' }}>
        Loading metal-ccsds WASM engine...
      </div>
    );
  }

  return (
    <div className="app-shell">
      <TopBar
        nowMs={snapshot.now_ms}
        scenario={snapshot.scenario}
        running={running}
        speed={speed}
        showAdvanced={showAdvanced}
        onToggleRun={() => setRunning((r) => !r)}
        onStep={handleStep}
        onReset={handleReset}
        onChangeScenario={handleChangeScenario}
        onChangeSpeed={setSpeed}
        onToggleAdvanced={() => setShowAdvanced((v) => !v)}
      />

      {narrator && (
        <div className={`narrator-bar narrator-${narrator.tone}`}>
          <Info size={14} style={{ flexShrink: 0 }} />
          <span style={{ flex: 1 }}>{narrator.text}</span>
          {snapshot.farm1.lockout && (
            <button
              className="btn btn-amber btn-sm"
              onClick={() => handleDirective('init_unlock')}
            >
              Recover (Init + Unlock)
            </button>
          )}
          {snapshot.farm1.wait && !snapshot.farm1.buffer_available && (
            <button
              className="btn btn-emerald btn-sm"
              onClick={() => handleSetBuffer(true)}
            >
              Release Buffer
            </button>
          )}
        </div>
      )}

      <main className="workspace-grid">
        <div className="observatory-row">
          <Fop1Panel
            fop1={snapshot.fop1}
            showAdvanced={showAdvanced}
            onSendAd={handleSendAd}
            onSendBd={handleSendBd}
            onDirective={handleDirective}
          />
          <LinkChannel
            inFlight={snapshot.in_flight}
            link={snapshot.link}
            faults={snapshot.one_shot_faults}
            bufferAvailable={snapshot.farm1.buffer_available}
            showAdvanced={showAdvanced}
            hoverPaused={hoverPaused}
            onHoverPause={setHoverPaused}
            onInspect={handleInspect}
            onArmFault={handleArmFault}
            onToggleBuffer={() => handleSetBuffer(!snapshot.farm1.buffer_available)}
            onLockoutProbe={handleLockoutProbe}
            onUpdateLink={handleUpdateLink}
          />
          <Farm1Panel
            farm1={snapshot.farm1}
            showAdvanced={showAdvanced}
            onSetBuffer={handleSetBuffer}
            onInspect={handleInspect}
          />
        </div>

        {/* Full-width tabbed bottom stage */}
        <section className="panel bottom-tabs-panel">
          <div className="panel-header">
            <div className="tab-group">
              <button
                className={`tab-btn ${bottomTab === 'dissector' ? 'active' : ''}`}
                onClick={() => setBottomTab('dissector')}
              >
                <Microscope size={13} />
                Frame Dissector
                {selectedCapture && (
                  <span className="tab-pill">{selectedCapture.bytes.length} B</span>
                )}
              </button>
              <button
                className={`tab-btn ${bottomTab === 'log' ? 'active' : ''}`}
                onClick={() => setBottomTab('log')}
              >
                <Activity size={13} />
                Activity Log
                <span className="tab-pill">{snapshot.events.length}</span>
              </button>
            </div>
            <span style={{ fontSize: 11, color: 'var(--text-muted)', fontFamily: 'var(--font-mono)' }}>
              SCID 0x{snapshot.scid.toString(16).toUpperCase().padStart(3, '0')} · VC {snapshot.vcid}
            </span>
          </div>

          <div className="bottom-tab-content">
            {bottomTab === 'dissector' ? (
              <FrameDissector capture={selectedCapture} embedded />
            ) : (
              <EventLog
                events={snapshot.events}
                selectedEventId={selectedEventId}
                onSelectEvent={handleSelectEvent}
                embedded
              />
            )}
          </div>
        </section>
      </main>
    </div>
  );
}
