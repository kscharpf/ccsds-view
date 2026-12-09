mod dissector;
mod sim;

use sim::{Cop1Observatory, LinkConfig, SCID, VCID};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Cop1Session {
    inner: Cop1Observatory,
}

#[wasm_bindgen]
impl Cop1Session {
    #[wasm_bindgen(constructor)]
    pub fn new(scenario: &str) -> Self {
        Self {
            inner: Cop1Observatory::new(scenario),
        }
    }

    pub fn reset(&mut self, scenario: &str) {
        self.inner = Cop1Observatory::new(scenario);
    }

    pub fn tick(&mut self, delta_ms: u32) -> JsValue {
        self.inner.tick(u64::from(delta_ms));
        self.snapshot()
    }

    pub fn snapshot(&self) -> JsValue {
        serde_wasm_bindgen::to_value(&self.inner.snapshot()).unwrap_or(JsValue::NULL)
    }

    pub fn send_ad(&mut self, opcode: u8, tag: &str) -> JsValue {
        self.inner.send_ad_command(opcode, tag);
        self.snapshot()
    }

    pub fn send_bd(&mut self, opcode: u8, tag: &str) -> JsValue {
        self.inner.send_bd_command(opcode, tag);
        self.snapshot()
    }

    pub fn directive(&mut self, name: &str, arg: Option<u32>) -> JsValue {
        self.inner.issue_directive(name, arg.map(u64::from));
        self.snapshot()
    }

    pub fn set_farm_buffer(&mut self, available: bool) -> JsValue {
        self.inner.set_farm_buffer(available);
        self.snapshot()
    }

    pub fn trigger_lockout_probe(&mut self) -> JsValue {
        self.inner.trigger_lockout_probe();
        self.snapshot()
    }

    pub fn arm_fault(&mut self, fault: &str) -> JsValue {
        self.inner.arm_fault(fault);
        self.snapshot()
    }

    pub fn set_link_config(&mut self, config: JsValue) -> Result<JsValue, JsValue> {
        let cfg: LinkConfig = serde_wasm_bindgen::from_value(config)
            .map_err(|e| JsValue::from_str(&format!("Invalid LinkConfig: {e}")))?;
        self.inner.set_link_config(cfg);
        Ok(self.snapshot())
    }
}

#[wasm_bindgen]
pub fn dissect_frame(bytes: &[u8], protocol_hint: Option<String>) -> JsValue {
    let result = match protocol_hint.as_deref() {
        Some("CLCW") => dissector::dissect_clcw(bytes),
        Some("TC_FRAME") => dissector::dissect_tc_frame(bytes, SCID, VCID),
        _ => dissector::dissect_auto(bytes, SCID, VCID),
    };
    serde_wasm_bindgen::to_value(&result).unwrap_or(JsValue::NULL)
}

#[wasm_bindgen]
pub fn dissect_hex(hex: &str, protocol_hint: Option<String>) -> Result<JsValue, JsValue> {
    let cleaned: String = hex.chars().filter(|c| !c.is_whitespace() && *c != ':' && *c != '-').collect();
    if cleaned.len() % 2 != 0 || cleaned.is_empty() {
        return Err(JsValue::from_str("Hex string must have an even, non-empty number of hex digits"));
    }
    let mut bytes = Vec::with_capacity(cleaned.len() / 2);
    for chunk in cleaned.as_bytes().chunks(2) {
        let s = core::str::from_utf8(chunk).map_err(|_| JsValue::from_str("Invalid UTF-8"))?;
        let b = u8::from_str_radix(s, 16)
            .map_err(|_| JsValue::from_str(&format!("Invalid hex byte: {s}")))?;
        bytes.push(b);
    }
    Ok(dissect_frame(&bytes, protocol_hint))
}

#[cfg(test)]
mod tests {
    use super::dissector::{dissect_clcw, dissect_tc_frame};
    use super::sim::{Cop1Observatory, SCID, VCID};

    #[test]
    fn closed_loop_delivers_and_dissects() {
        let mut obs = Cop1Observatory::new("nominal");
        for _ in 0..80 {
            obs.tick(100);
        }
        let snap = obs.snapshot();
        assert!(snap.fop1.confirmed_count >= 1, "expected confirmed AD frames");
        assert!(snap.farm1.delivered_ad >= 1, "expected delivered AD frames");

        let clcw_d = dissect_clcw(&snap.farm1.clcw_bytes);
        assert!(clcw_d.valid);

        let tx_event = snap
            .events
            .iter()
            .find(|e| e.frame_protocol.as_deref() == Some("TC_FRAME"))
            .expect("at least one TC_FRAME event");
        let tc_d = dissect_tc_frame(tx_event.frame_bytes.as_ref().unwrap(), SCID, VCID);
        assert!(tc_d.valid);
        assert!(tc_d.sections.len() >= 3, "expected TC header + nested SPP + FECF");
    }

    #[test]
    fn corrupted_frame_flagged_in_dissector() {
        let mut obs = Cop1Observatory::new("manual");
        obs.issue_directive("init_no_clcw", None);
        obs.arm_fault("corrupt_tc");
        obs.send_ad_command(0x01, "CORRUPT_TEST");
        let snap = obs.snapshot();
        let tx_event = snap
            .events
            .iter()
            .find(|e| e.frame_protocol.as_deref() == Some("TC_FRAME"))
            .expect("TC frame");
        let tc_d = dissect_tc_frame(tx_event.frame_bytes.as_ref().unwrap(), SCID, VCID);
        assert!(!tc_d.valid, "corrupted frame must fail validation");
    }
}
