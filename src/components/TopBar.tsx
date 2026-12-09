import { Pause, Play, Radio, RotateCcw, SlidersHorizontal, StepForward } from 'lucide-react';

interface TopBarProps {
  nowMs: number;
  scenario: string;
  running: boolean;
  speed: number;
  showAdvanced: boolean;
  onToggleRun: () => void;
  onStep: () => void;
  onReset: () => void;
  onChangeScenario: (scenario: string) => void;
  onChangeSpeed: (speed: number) => void;
  onToggleAdvanced: () => void;
}

const SCENARIOS = [
  { id: 'nominal', label: 'Interactive Lab (Click to Send)' },
  { id: 'noisy', label: 'Noisy Link (Auto + 15% Loss)' },
  { id: 'backpressure', label: 'Spacecraft Buffer Stall (Wait)' },
  { id: 'deep_space', label: 'Deep Space (2.2s Delay)' },
  { id: 'manual', label: 'Start Idle (S6 Initial)' },
];

export function TopBar({
  nowMs,
  scenario,
  running,
  speed,
  showAdvanced,
  onToggleRun,
  onStep,
  onReset,
  onChangeScenario,
  onChangeSpeed,
  onToggleAdvanced,
}: TopBarProps) {
  const secs = (nowMs / 1000).toFixed(1).padStart(5, '0');

  return (
    <header className="topbar">
      <div className="brand">
        <span className="brand-badge">
          <Radio size={15} />
        </span>
        <div>
          <div className="brand-title">ccsds-view</div>
          <div className="brand-sub">COP-1 Observatory · metal-ccsds WASM</div>
        </div>
      </div>

      <div className="topbar-controls">
        <select
          className="select-input"
          value={scenario}
          onChange={(e) => onChangeScenario(e.target.value)}
          aria-label="Scenario preset"
        >
          {SCENARIOS.map((s) => (
            <option key={s.id} value={s.id}>
              {s.label}
            </option>
          ))}
        </select>

        <button
          className={`btn ${running ? 'btn-amber' : 'btn-primary'}`}
          onClick={onToggleRun}
        >
          {running ? <Pause size={13} /> : <Play size={13} />}
          {running ? 'Pause' : 'Play'}
        </button>

        <button
          className="btn"
          onClick={onStep}
          disabled={running}
          title="Advance simulation by 100 ms"
        >
          <StepForward size={13} />
          Step
        </button>

        <select
          className="select-input"
          value={speed}
          onChange={(e) => onChangeSpeed(Number(e.target.value))}
          aria-label="Simulation speed"
        >
          <option value={0.25}>0.25×</option>
          <option value={0.5}>0.5×</option>
          <option value={1}>1×</option>
          <option value={2}>2×</option>
        </select>

        <button className="btn" onClick={onReset} title="Reset scenario">
          <RotateCcw size={13} />
          Reset
        </button>

        <button
          className={`btn ${showAdvanced ? 'btn-violet' : ''}`}
          onClick={onToggleAdvanced}
          title="Show or hide management directives, sliders, and window geometry"
        >
          <SlidersHorizontal size={13} />
          {showAdvanced ? 'Hide Advanced' : 'Advanced'}
        </button>

        <span className="clock-pill">T+{secs}s</span>
      </div>
    </header>
  );
}
