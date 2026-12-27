use device_daemon_core::TelemetryEnvelope;
use std::collections::BTreeMap;

pub const DEVICE_TYPE: &str = "daly_bms";

/// Complete MQTT telemetry envelope containing a Daly BMS snapshot.
pub type DalyBmsTelemetryEnvelope = TelemetryEnvelope<DalyBmsSnapshot>;

/// Device-specific payload published in `TelemetryEnvelope::values`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DalyBmsSnapshot {
    #[cfg_attr(feature = "serde", serde(flatten))]
    pub metrics: BTreeMap<String, serde_json::Value>,
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;

    #[test]
    fn deserializes_daly_bms_payload_in_shared_envelope() {
        let payload = r#"{
            "device":"daly_bms",
            "timestamp_unix_ms":1730000000000,
            "values":{
                "soc":{
                    "total_voltage":54.3,
                    "current":-1.2,
                    "soc_percent":85.5
                },
                "status":{
                    "cells":16
                }
            }
        }"#;

        let envelope: DalyBmsTelemetryEnvelope = serde_json::from_str(payload).unwrap();
        assert_eq!(envelope.device, DEVICE_TYPE);
        assert_eq!(envelope.timestamp_unix_ms, 1_730_000_000_000);
        assert_eq!(envelope.values.metrics["soc"]["soc_percent"], 85.5);
        assert_eq!(envelope.values.metrics["status"]["cells"], 16);
    }
}
