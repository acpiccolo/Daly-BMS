use anyhow::{bail, Context, Result};
use device_daemon_core::{duration::deserialize_duration, validate_poll_interval, MqttConfig};
pub use device_daemon_core::{OutputFormat, OutputMode};
use serde::Deserialize;
use std::{path::Path, time::Duration};

pub const DEFAULT_CONFIG_FILE: &str = "config.yml";

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub connection: ConnectionConfig,
    pub daemon: DaemonConfig,
    pub output: OutputConfig,
    pub mqtt: MqttConfig,
}

impl Config {
    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        log::info!("Loading configuration from {}", path.display());
        let contents = std::fs::read_to_string(path)
            .with_context(|| format!("Cannot read configuration file {}", path.display()))?;
        let mut config: Self = yaml_serde::from_str(&contents)
            .with_context(|| format!("Cannot parse configuration file {}", path.display()))?;
        config.mqtt.apply_env_overrides()?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        self.connection.validate()?;
        validate_poll_interval(self.daemon.poll_interval, "daemon.poll_interval")?;
        if self.daemon.metrics.is_empty() {
            bail!("daemon.metrics must contain at least one metric");
        }
        self.mqtt.validate()?;
        if self.mqtt.allow_daemon_control {
            bail!("MQTT daemon control is not supported for Daly BMS");
        }
        Ok(())
    }

    pub fn resolve_device(&self, cli_device: Option<String>) -> String {
        cli_device.unwrap_or_else(|| self.connection.serial.device.clone())
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ConnectionConfig {
    pub mode: ConnectionMode,
    #[serde(deserialize_with = "deserialize_duration")]
    pub timeout: Duration,
    #[serde(deserialize_with = "deserialize_duration")]
    pub delay: Duration,
    pub serial: SerialConfig,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            mode: ConnectionMode::Serial,
            timeout: Duration::from_secs(1),
            delay: Duration::from_millis(15),
            serial: SerialConfig::default(),
        }
    }
}

impl ConnectionConfig {
    fn validate(&self) -> Result<()> {
        if self.timeout.is_zero() {
            bail!("connection.timeout must be greater than zero");
        }
        if self.serial.device.trim().is_empty() {
            bail!("connection.serial.device must not be empty");
        }
        if self.serial.retries == 0 {
            bail!("connection.serial.retries must be greater than zero");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionMode {
    #[default]
    Serial,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SerialConfig {
    pub device: String,
    pub retries: u8,
}

impl Default for SerialConfig {
    fn default() -> Self {
        Self {
            device: if cfg!(target_os = "windows") {
                "COM1".to_owned()
            } else {
                "/dev/ttyUSB0".to_owned()
            },
            retries: 3,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DaemonConfig {
    #[serde(deserialize_with = "deserialize_duration")]
    pub poll_interval: Duration,
    pub metrics: Vec<String>,
}

impl Default for DaemonConfig {
    fn default() -> Self {
        Self {
            poll_interval: Duration::from_secs(5),
            metrics: vec!["status".to_owned(), "soc".to_owned()],
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OutputConfig {
    pub mode: OutputMode,
    pub format: OutputFormat,
}

impl Default for OutputConfig {
    fn default() -> Self {
        Self {
            mode: OutputMode::Console,
            format: OutputFormat::Json,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_combined_configuration_and_defaults() {
        let config: Config = yaml_serde::from_str(
            r#"
connection:
  timeout: 500ms
  delay: 20ms
  serial:
    device: /dev/ttyUSB1
    retries: 5
daemon:
  poll_interval: 10s
  metrics: [soc, status]
output:
  mode: mqtt
  format: individual
mqtt:
  topic: dalybms/test
  allow_control: true
"#,
        )
        .unwrap();
        assert_eq!(config.connection.timeout, Duration::from_millis(500));
        assert_eq!(config.connection.serial.device, "/dev/ttyUSB1");
        assert_eq!(config.connection.serial.retries, 5);
        assert_eq!(config.daemon.poll_interval, Duration::from_secs(10));
        assert_eq!(config.daemon.metrics, ["soc", "status"]);
        assert_eq!(config.output.mode, OutputMode::Mqtt);
        assert_eq!(config.output.format, OutputFormat::Individual);
        assert_eq!(config.mqtt.topic, "dalybms/test");
        assert!(config.mqtt.allow_control);
        config.validate().unwrap();
        assert_eq!(config.resolve_device(None), "/dev/ttyUSB1");
        assert_eq!(
            config.resolve_device(Some("/dev/ttyUSB2".to_owned())),
            "/dev/ttyUSB2"
        );
    }

    #[test]
    fn rejects_invalid_runtime_settings_and_control() {
        let mut config = Config::default();
        config.connection.serial.retries = 0;
        assert!(config.validate().is_err());
        config.connection.serial.retries = 3;
        config.daemon.poll_interval = Duration::ZERO;
        assert!(config.validate().is_err());
        config.daemon.poll_interval = Duration::from_secs(5);
        config.daemon.metrics.clear();
        assert!(config.validate().is_err());
        config.daemon.metrics = vec!["status".to_owned()];
        config.mqtt.allow_daemon_control = true;
        assert!(config.validate().is_err());
    }

    #[test]
    fn bundled_configuration_is_valid() {
        let config: Config = yaml_serde::from_str(include_str!("../config.yml")).unwrap();
        config.validate().unwrap();
        assert_eq!(config.mqtt.topic, "dalybms");
        assert_eq!(config.daemon.metrics, ["status", "soc"]);
    }
}
