# ccsds-view

Interactive CCSDS protocol observatory and frame dissector powered by [`metal-ccsds`](https://github.com/kscharpf/metal-ccsds) compiled to WebAssembly (`wasm-pack`) with a React + TypeScript + Vite frontend.

## Milestone 1 (M1)

- **Live FOP-1 ↔ FARM-1 COP-1 Observatory (CCSDS 232.1-B-2)**
  - Real `ccsds-cop1` (`Fop1` & `Farm1`) state machines running in WASM with no mocked protocol logic.
  - Ground FOP-1 telemetry: States `S1`–`S6`, `V(S)`, `NN(R)`, sliding window `K`, `Sent_Queue`, `Transmission_Count`, live Timer `T1` countdown, transfer requests (`Type-AD`, `Type-BD`), and management directives (`Initiate AD w/o CLCW`, `w/ CLCW`, `w/ Unlock`, `w/ Set V(R)`, `Terminate`, `Resume`).
  - Flight FARM-1 telemetry: States `S1 Open` / `S2 Wait` / `S3 Lockout`, `V(R)`, `PW`/`NW`/Lockout sliding window geometry, `FARM-B` counter, delivery buffer backpressure (`Stall Buffer` / `Release Buffer E10`), and live 32-bit CLCW preview.
  - Animated bidirectional RF space link with one-shot fault injection (`Drop Next TC`, `Bit-Flip Next TC`, `Dup Next TC`, `Drop Next CLCW`, `Lockout Probe`) and continuous impairment sliders.
- **Click-to-Inspect Frame Dissector (CCSDS 232.0-B-4 & 133.0-B-2)**
  - Click any in-flight TC Transfer Frame, CLCW, or captured wire event to dissect its exact wire octets.
  - Synchronized hex-byte grid and hierarchical bit-level field tree with CCSDS clause citations.
  - Nested Space Packet (SPP) dissection inside TC Frame Data Units, COP-1 Control Command decoding (`Unlock`, `Set V(R)`), and live `metal-ccsds` `check_frame(Strict)` + CRC-16-CCITT FECF verification.
  - Built-in **Paste Hex** mode for ad-hoc TC frame and CLCW inspection.

## Development

```bash
# Build Rust/WASM engine
npm run build:wasm

# Start Vite dev server
npm run dev

# Run Rust unit tests
cargo test

# Full production build (WASM + TypeScript + Vite)
npm run build
```
