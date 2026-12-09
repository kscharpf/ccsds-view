import { useMemo, useState } from 'react';
import { CheckCircle2, FileCode2, XCircle } from 'lucide-react';
import type { DissectedField, DissectedPacket, SelectedCapture } from '../types/ccsds';
import { dissectBytes, dissectHexString } from '../wasm/bridge';

interface FrameDissectorProps {
  capture: SelectedCapture | null;
  embedded?: boolean;
}

function byteColorForIndex(packet: DissectedPacket, byteIdx: number): string {
  const bitStart = byteIdx * 8;
  for (const sec of packet.sections) {
    if (bitStart >= sec.bit_start && bitStart < sec.bit_start + sec.bit_len) {
      return `byte-${sec.color}`;
    }
  }
  return 'byte-slate';
}

function fieldCoversByte(field: DissectedField, byteIdx: number): boolean {
  const byteStart = byteIdx * 8;
  const byteEnd = byteStart + 8;
  const fieldEnd = field.bit_start + field.bit_len;
  return field.bit_start < byteEnd && fieldEnd > byteStart;
}

export function FrameDissector({ capture }: FrameDissectorProps) {
  const [hoveredFieldId, setHoveredFieldId] = useState<string | null>(null);
  const [pinnedFieldId, setPinnedFieldId] = useState<string | null>(null);
  const [hexMode, setHexMode] = useState(false);
  const [hexInput, setHexInput] = useState('');
  const [hexError, setHexError] = useState<string | null>(null);
  const [manualPacket, setManualPacket] = useState<DissectedPacket | null>(null);

  const packet: DissectedPacket | null = useMemo(() => {
    if (hexMode && manualPacket) return manualPacket;
    if (!capture || capture.bytes.length === 0) return null;
    try {
      return dissectBytes(capture.bytes, capture.protocolHint);
    } catch {
      return null;
    }
  }, [capture, hexMode, manualPacket]);

  const activeField: DissectedField | null = useMemo(() => {
    if (!packet) return null;
    const targetId = hoveredFieldId ?? pinnedFieldId;
    if (!targetId) return null;
    for (const sec of packet.sections) {
      const found = sec.fields.find((f) => f.id === targetId);
      if (found) return found;
    }
    return null;
  }, [packet, hoveredFieldId, pinnedFieldId]);

  const handleDissectHex = () => {
    try {
      const res = dissectHexString(hexInput);
      setManualPacket(res);
      setHexError(null);
      setPinnedFieldId(null);
    } catch (err) {
      setHexError(String(err));
    }
  };

  const handleByteClick = (byteIdx: number) => {
    if (!packet) return;
    for (const sec of packet.sections) {
      const matching = sec.fields.find((f) => fieldCoversByte(f, byteIdx));
      if (matching) {
        setPinnedFieldId(matching.id);
        return;
      }
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%', minHeight: 0 }}>
      <div className="subtoolbar">
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, minWidth: 0 }}>
          {packet && (
            <span className={`state-pill ${packet.valid ? 'state-ok' : 'state-error'}`}>
              {packet.valid ? <CheckCircle2 size={11} /> : <XCircle size={11} />}
              {packet.valid ? 'VALID' : 'INVALID'}
            </span>
          )}
          <span
            style={{
              fontFamily: 'var(--font-mono)',
              fontSize: 12,
              color: 'var(--text-primary)',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
          >
            {packet
              ? hexMode
                ? packet.summary
                : capture?.title ?? packet.summary
              : 'Select any frame in flight or in the Activity Log'}
          </span>
        </div>

        <div className="btn-row">
          <button
            className={`btn btn-sm ${!hexMode ? 'btn-primary' : ''}`}
            onClick={() => setHexMode(false)}
          >
            Live Capture
          </button>
          <button
            className={`btn btn-sm ${hexMode ? 'btn-violet' : ''}`}
            onClick={() => {
              setHexMode(true);
              if (!hexInput && packet) {
                setHexInput(packet.raw_hex);
              }
            }}
          >
            <FileCode2 size={11} />
            Paste Hex
          </button>
        </div>
      </div>

      <div className="panel-body">
        {hexMode && (
          <div style={{ display: 'flex', gap: 6, alignItems: 'center' }}>
            <input
              className="text-input"
              style={{ flex: 1 }}
              placeholder="Paste TC frame or 4-byte CLCW hex (e.g. 01 0C 00 01)"
              value={hexInput}
              onChange={(e) => setHexInput(e.target.value)}
            />
            <button className="btn btn-primary btn-sm" onClick={handleDissectHex}>
              Dissect
            </button>
            {hexError && (
              <span style={{ color: 'var(--rose)', fontSize: 11 }}>{hexError}</span>
            )}
          </div>
        )}

        {!packet ? (
          <div
            style={{
              flex: 1,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              color: 'var(--text-muted)',
              textAlign: 'center',
              padding: 24,
            }}
          >
            Click any TC Transfer Frame or CLCW in flight to inspect its bit-level fields and CRC-16
            FECF verification.
          </div>
        ) : (
          <div className="dissector-grid">
            {/* Left: Hex Octet Grid + Active Field + Validation */}
            <div className="hex-panel">
              <div className="section-label">
                Wire Octets ({packet.bytes.length} B · {packet.bytes.length * 8} bits) — Click or
                hover a field to highlight
              </div>
              <div className="hex-bytes">
                {packet.bytes.map((b, idx) => {
                  const colorCls = byteColorForIndex(packet, idx);
                  const highlighted = activeField ? fieldCoversByte(activeField, idx) : false;
                  return (
                    <button
                      key={idx}
                      type="button"
                      className={`byte-cell ${colorCls} ${highlighted ? 'byte-highlighted' : ''}`}
                      onClick={() => handleByteClick(idx)}
                      title={`Byte ${idx} (bits ${idx * 8}..${idx * 8 + 7}): 0b${b.toString(2).padStart(8, '0')}`}
                    >
                      <span className="byte-idx">{idx.toString().padStart(2, '0')}</span>
                      <span className="byte-val">
                        {b.toString(16).toUpperCase().padStart(2, '0')}
                      </span>
                    </button>
                  );
                })}
              </div>

              {activeField && (
                <div className="stat-card" style={{ borderColor: 'var(--cyan)' }}>
                  <div
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      fontSize: 11.5,
                      fontWeight: 700,
                      color: 'var(--cyan)',
                    }}
                  >
                    <span>{activeField.name}</span>
                    <span style={{ fontFamily: 'var(--font-mono)' }}>{activeField.clause}</span>
                  </div>
                  <div
                    style={{
                      fontFamily: 'var(--font-mono)',
                      fontSize: 11,
                      color: 'var(--text-secondary)',
                      marginTop: 4,
                    }}
                  >
                    Bits {activeField.bit_start}..{activeField.bit_start + activeField.bit_len - 1}{' '}
                    ({activeField.bit_len}b) · Raw: {activeField.raw_bits} ({activeField.raw_hex})
                  </div>
                  <div
                    style={{
                      fontFamily: 'var(--font-mono)',
                      fontSize: 12,
                      color: 'var(--text-primary)',
                      marginTop: 3,
                    }}
                  >
                    {activeField.value}
                  </div>
                </div>
              )}

              <div>
                <div className="section-label">metal-ccsds Validation</div>
                <div className="notes-list">
                  {packet.validation_notes.map((note, idx) => {
                    const isErr =
                      note.includes('REJECTED') ||
                      note.includes('MISMATCH') ||
                      note.includes('error') ||
                      note.includes('Invalid');
                    return (
                      <div key={idx} className={isErr ? 'note-err' : 'note-ok'}>
                        {isErr ? '✗ ' : '✓ '}
                        {note}
                      </div>
                    );
                  })}
                </div>
              </div>
            </div>

            {/* Right: Spacious Bit-Field Breakdown */}
            <div className="field-tree">
              {packet.sections.map((sec) => (
                <div key={sec.id} className="sec-block">
                  <div className={`sec-header sec-${sec.color}`}>
                    <span>{sec.name}</span>
                    <span style={{ fontFamily: 'var(--font-mono)', fontSize: 10 }}>
                      {sec.standard}
                    </span>
                  </div>
                  {sec.fields.map((f) => {
                    const isActive = activeField?.id === f.id;
                    const bitRange =
                      f.bit_len === 1
                        ? `b${f.bit_start}`
                        : `b${f.bit_start}..${f.bit_start + f.bit_len - 1}`;
                    return (
                      <div
                        key={f.id}
                        className={`field-row ${isActive ? 'active' : ''}`}
                        onMouseEnter={() => setHoveredFieldId(f.id)}
                        onMouseLeave={() => setHoveredFieldId(null)}
                        onClick={() =>
                          setPinnedFieldId((cur) => (cur === f.id ? null : f.id))
                        }
                      >
                        <span className="field-bits">{bitRange}</span>
                        <span style={{ color: 'var(--text-primary)', fontWeight: 500 }}>
                          {f.name}
                        </span>
                        <span className="field-raw" title={f.raw_bits}>
                          {f.raw_bits}
                        </span>
                        <span
                          className={`field-val ${f.status === 'error' ? 'error' : f.status === 'warn' ? 'warn' : ''}`}
                        >
                          {f.value}
                        </span>
                      </div>
                    );
                  })}
                </div>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
