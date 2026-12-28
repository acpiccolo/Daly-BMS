use anyhow::{bail, Context, Result};
use async_trait::async_trait;
use dalybms_lib::protocol;
use dalybms_lib::telemetry::DalyBmsSnapshot;
use dalybms_lib::tokio_serial_async::DalyBMS;
use device_daemon_core::{
    mqtt::{MqttClient, MqttControlMessage},
    validate_poll_interval, CommandEffect, ConsoleOutput, DaemonConfig as CoreDaemonConfig, Device,
    EitherOutput, MqttConfig, OutputFormat, OutputMode,
};
use log::info;
use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

use crate::mqtt;

const ALL_METRICS: &[&str] = &[
    "status",
    "soc",
    "mosfet",
    "voltage-range",
    "temperature-range",
    "cell-voltages",
    "cell-temperatures",
    "balancing",
    "errors",
    "rated-capacity",
    "battery-info",
    "battery-code",
    "battery-stat",
    "bms-config",
    "rtc",
    "software-version",
    "hardware-version",
];

#[derive(Debug)]
enum FetchedData {
    Status(protocol::Status),
    Soc(protocol::Soc),
    Mosfet(protocol::MosfetStatus),
    CellVoltageRange(protocol::CellVoltageRange),
    TemperatureRange(protocol::TemperatureRange),
    CellVoltages(protocol::CellVoltages),
    CellTemperatures(Vec<i32>),
    Balancing(Vec<bool>),
    Errors(Vec<protocol::ErrorCode>),
    RatedCapacity(protocol::RatedCapacity),
    BatteryInfo(protocol::BatteryInfo),
    BatteryCode(protocol::BatteryCode),
    BatteryStat(protocol::BatteryStat),
    BmsConfig(protocol::BmsConfig),
    Rtc(protocol::Rtc),
    SoftwareVersion(protocol::SoftwareVersion),
    HardwareVersion(protocol::HardwareVersion),
}

impl FetchedData {
    fn to_json_value(&self) -> Result<serde_json::Value> {
        match self {
            Self::Status(value) => serde_json::to_value(value).map_err(Into::into),
            Self::Soc(value) => serde_json::to_value(value).map_err(Into::into),
            Self::Mosfet(value) => serde_json::to_value(value).map_err(Into::into),
            Self::CellVoltageRange(value) => serde_json::to_value(value).map_err(Into::into),
            Self::TemperatureRange(value) => serde_json::to_value(value).map_err(Into::into),
            Self::CellVoltages(value) => serde_json::to_value(value).map_err(Into::into),
            Self::CellTemperatures(value) => serde_json::to_value(value).map_err(Into::into),
            Self::Balancing(value) => serde_json::to_value(value).map_err(Into::into),
            Self::Errors(value) => serde_json::to_value(value).map_err(Into::into),
            Self::RatedCapacity(value) => serde_json::to_value(value).map_err(Into::into),
            Self::BatteryInfo(value) => serde_json::to_value(value).map_err(Into::into),
            Self::BatteryCode(value) => serde_json::to_value(value.to_string()).map_err(Into::into),
            Self::BatteryStat(value) => serde_json::to_value(value).map_err(Into::into),
            Self::BmsConfig(value) => serde_json::to_value(value).map_err(Into::into),
            Self::Rtc(value) => serde_json::to_value(value).map_err(Into::into),
            Self::SoftwareVersion(value) => {
                serde_json::to_value(value.to_string()).map_err(Into::into)
            }
            Self::HardwareVersion(value) => {
                serde_json::to_value(value.to_string()).map_err(Into::into)
            }
        }
    }
}

pub async fn connect_context(
    device: &str,
    timeout: Duration,
    delay: Duration,
    retries: u8,
) -> Result<DalyBMS> {
    let device = device.to_owned();
    tokio::task::spawn_blocking(move || {
        let mut bms =
            DalyBMS::new(&device).with_context(|| format!("Cannot open serial port '{device}'"))?;
        bms.set_timeout(timeout)?;
        bms.set_delay(delay);
        bms.set_retry(retries);
        Ok(bms)
    })
    .await
    .context("Failed to join serial connection task")?
}

async fn fetch_metric(bms: &mut DalyBMS, metric: &str) -> Result<FetchedData> {
    Ok(match metric {
        "status" => FetchedData::Status(bms.get_status().await?),
        "soc" => FetchedData::Soc(bms.get_soc().await?),
        "mosfet" => FetchedData::Mosfet(bms.get_mosfet_status().await?),
        "voltage-range" => FetchedData::CellVoltageRange(bms.get_cell_voltage_range().await?),
        "temperature-range" => FetchedData::TemperatureRange(bms.get_temperature_range().await?),
        "cell-voltages" => FetchedData::CellVoltages(bms.get_cell_voltages().await?),
        "cell-temperatures" => FetchedData::CellTemperatures(bms.get_cell_temperatures().await?),
        "balancing" => FetchedData::Balancing(bms.get_balancing_status().await?),
        "errors" => FetchedData::Errors(bms.get_errors().await?),
        "rated-capacity" => FetchedData::RatedCapacity(bms.get_rated_capacity().await?),
        "battery-info" => FetchedData::BatteryInfo(bms.get_battery_info().await?),
        "battery-code" => FetchedData::BatteryCode(bms.get_battery_code().await?),
        "battery-stat" => FetchedData::BatteryStat(bms.get_battery_stat().await?),
        "bms-config" => FetchedData::BmsConfig(bms.get_bms_config().await?),
        "rtc" => FetchedData::Rtc(bms.get_rtc().await?),
        "software-version" => FetchedData::SoftwareVersion(bms.get_software_version().await?),
        "hardware-version" => FetchedData::HardwareVersion(bms.get_hardware_version().await?),
        _ => bail!("Unknown metric name '{metric}'"),
    })
}

async fn fetch_metrics(
    bms: &mut DalyBMS,
    metrics: &[String],
) -> Result<HashMap<String, FetchedData>> {
    let needs_status = metrics.iter().any(|metric| {
        matches!(
            metric.as_str(),
            "cell-voltages" | "cell-temperatures" | "balancing"
        )
    });
    let mut fetched = HashMap::new();
    if needs_status {
        info!("Fetching status required by selected metrics");
        let status = fetch_metric(bms, "status").await?;
        if metrics.iter().any(|metric| metric == "status") {
            fetched.insert("status".to_owned(), status);
        }
    }

    for metric in metrics {
        if metric == "status" && fetched.contains_key("status") {
            continue;
        }
        info!("Fetching metric: {metric}");
        let value = fetch_metric(bms, metric).await?;
        fetched.insert(metric.clone(), value);
    }
    Ok(fetched)
}

fn resolve_metrics(metrics: &[String]) -> Result<Vec<String>> {
    if metrics.is_empty() {
        bail!("daemon.metrics must contain at least one metric");
    }
    if metrics.iter().any(|metric| metric == "all") {
        return Ok(ALL_METRICS
            .iter()
            .map(|metric| (*metric).to_owned())
            .collect());
    }
    for metric in metrics {
        if !ALL_METRICS.contains(&metric.as_str()) {
            bail!(
                "Unknown metric name '{}'. Valid metrics are: {:?}, or 'all'.",
                metric,
                ALL_METRICS
            );
        }
    }
    Ok(metrics.to_vec())
}

fn metrics_values(fetched: &HashMap<String, FetchedData>) -> DalyBmsSnapshot {
    let mut metrics = BTreeMap::new();
    for (name, value) in fetched {
        match value.to_json_value() {
            Ok(value) => {
                metrics.insert(name.clone(), value);
            }
            Err(error) => log::error!("Failed to serialize '{name}': {error}"),
        }
    }
    DalyBmsSnapshot { metrics }
}

struct DalyDevice {
    device: String,
    timeout: Duration,
    delay: Duration,
    retries: u8,
    metrics: Vec<String>,
    client: Option<DalyBMS>,
    mqtt_client: Option<MqttClient>,
    allow_control: bool,
    allow_daemon_control: bool,
    poll_interval: Duration,
}

#[async_trait]
impl Device<MqttControlMessage> for DalyDevice {
    type Snapshot = DalyBmsSnapshot;

    async fn connect(&mut self) -> Result<()> {
        self.client = Some(
            connect_context(&self.device, self.timeout, self.delay, self.retries)
                .await
                .context("Failed to connect to Daly BMS")?,
        );
        if let Some(mqtt) = &self.mqtt_client {
            if let Err(error) = mqtt
                .publish_daemon_poll_interval(self.poll_interval.as_secs())
                .await
            {
                log::warn!("Failed to publish daemon poll interval: {error:#}");
            }
        }
        Ok(())
    }

    async fn poll(&mut self) -> Result<Self::Snapshot> {
        let client = self
            .client
            .as_mut()
            .context("Daly BMS client is not connected")?;
        let fetched = fetch_metrics(client, &self.metrics)
            .await
            .context("Failed to fetch Daly BMS metrics")?;
        Ok(metrics_values(&fetched))
    }

    async fn handle_command(
        &mut self,
        command: MqttControlMessage,
        connected: bool,
    ) -> Result<CommandEffect> {
        let Some(mqtt) = self.mqtt_client.clone() else {
            return Ok(CommandEffect::Continue);
        };
        mqtt::handle_command(
            &mqtt,
            &mut self.client,
            command,
            connected,
            self.allow_control,
            self.allow_daemon_control,
            &mut self.poll_interval,
        )
        .await
    }

    fn poll_interval(&self) -> Option<Duration> {
        Some(self.poll_interval)
    }
}

pub async fn run(
    device: String,
    timeout: Duration,
    delay: Duration,
    retries: u8,
    output_mode: OutputMode,
    interval: Duration,
    metrics_to_fetch: Vec<String>,
    format: OutputFormat,
    mqtt_config: &MqttConfig,
) -> Result<()> {
    validate_poll_interval(interval, "poll_interval")?;
    let metrics = resolve_metrics(&metrics_to_fetch)?;
    info!(
        "Starting daemon mode: output_mode={output_mode:?}, interval={interval:?}, metrics={metrics:?}"
    );

    let (output, mqtt_client, commands) = match output_mode {
        OutputMode::Console => (EitherOutput::First(ConsoleOutput::new(format)), None, None),
        OutputMode::Mqtt => {
            let setup = mqtt::setup(mqtt_config, format)?;
            (
                EitherOutput::Second(setup.output),
                Some(setup.client),
                setup.commands,
            )
        }
    };

    let device = DalyDevice {
        device,
        timeout,
        delay,
        retries,
        metrics,
        client: None,
        mqtt_client,
        allow_control: mqtt_config.allow_control,
        allow_daemon_control: mqtt_config.allow_daemon_control,
        poll_interval: interval,
    };
    device_daemon_core::run(
        device,
        output,
        commands,
        CoreDaemonConfig {
            poll_interval: interval,
            operation_timeout: Some(timeout),
            ..CoreDaemonConfig::default()
        },
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_metrics_and_rejects_unknown_names() {
        let all = resolve_metrics(&["all".to_owned()]).unwrap();
        assert_eq!(all.len(), ALL_METRICS.len());
        assert!(resolve_metrics(&["soc".to_owned()]).is_ok());
        assert!(resolve_metrics(&["unknown".to_owned()]).is_err());
        assert!(resolve_metrics(&[]).is_err());
    }
}
