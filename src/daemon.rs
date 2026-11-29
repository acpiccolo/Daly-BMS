use anyhow::{bail, Context, Result};
use dalybms_lib::protocol;
use dalybms_lib::tokio_serial_async::DalyBMS;
use log::{error, info, warn};
use serde_json::json;
use std::{collections::HashMap, time::Duration};

use crate::{commandline, mqtt};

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

const INITIAL_RECONNECT_DELAY: Duration = Duration::from_secs(1);
const RECONNECT_BACKOFF_FACTOR: u32 = 2;
const MAX_RECONNECT_DELAY: Duration = Duration::from_secs(30);
const MIN_CONTROL_INTERVAL: Duration = Duration::from_secs(1);
const MAX_CONTROL_INTERVAL: Duration = Duration::from_secs(60 * 60);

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

    fn as_debug_string(&self) -> String {
        match self {
            Self::Status(value) => format!("{value:?}"),
            Self::Soc(value) => format!("{value:?}"),
            Self::Mosfet(value) => format!("{value:?}"),
            Self::CellVoltageRange(value) => format!("{value:?}"),
            Self::TemperatureRange(value) => format!("{value:?}"),
            Self::CellVoltages(value) => format!("{value:?}"),
            Self::CellTemperatures(value) => format!("{value:?}"),
            Self::Balancing(value) => format!("{value:?}"),
            Self::Errors(value) => format!("{value:?}"),
            Self::RatedCapacity(value) => format!("{value:?}"),
            Self::BatteryInfo(value) => format!("{value:?}"),
            Self::BatteryCode(value) => format!("{value:?}"),
            Self::BatteryStat(value) => format!("{value:?}"),
            Self::BmsConfig(value) => format!("{value:?}"),
            Self::Rtc(value) => format!("{value:?}"),
            Self::SoftwareVersion(value) => format!("{value:?}"),
            Self::HardwareVersion(value) => format!("{value:?}"),
        }
    }
}

pub async fn connect_bms(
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

enum ControlAction {
    PollNow,
    SetInterval(Duration),
    SetSoc(f32),
    SetChargeMosfet(bool),
    SetDischargeMosfet(bool),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ControlFlow {
    Continue,
    PollNow,
    Reconnect,
}

enum WaitOutcome {
    Elapsed,
    PollNow,
    Shutdown,
}

fn parse_control_message(
    base_topic: &str,
    message: &mqtt::MqttControlMessage,
) -> Result<(String, ControlAction)> {
    let prefix = format!("{base_topic}/set/");
    let command = message
        .topic
        .strip_prefix(&prefix)
        .with_context(|| format!("Unexpected control topic '{}'", message.topic))?;
    let payload = message.payload.trim();
    let action = match command {
        "poll" if payload == "now" => ControlAction::PollNow,
        "interval" => {
            let interval =
                humantime::parse_duration(payload).context("Invalid interval duration")?;
            if !(MIN_CONTROL_INTERVAL..=MAX_CONTROL_INTERVAL).contains(&interval) {
                bail!("Interval must be between 1s and 1h");
            }
            ControlAction::SetInterval(interval)
        }
        "soc" => {
            let soc = payload.parse::<f32>().context("SOC must be a number")?;
            if !soc.is_finite() || !(0.0..=100.0).contains(&soc) {
                bail!("SOC must be between 0 and 100");
            }
            ControlAction::SetSoc(soc)
        }
        "charge_mosfet" => ControlAction::SetChargeMosfet(
            payload
                .parse::<bool>()
                .context("Charge MOSFET payload must be true or false")?,
        ),
        "discharge_mosfet" => ControlAction::SetDischargeMosfet(
            payload
                .parse::<bool>()
                .context("Discharge MOSFET payload must be true or false")?,
        ),
        "poll" => bail!("Poll payload must be 'now'"),
        _ => bail!("Unsupported MQTT control command '{command}'"),
    };
    Ok((command.to_owned(), action))
}

async fn handle_control_message(
    message: mqtt::MqttControlMessage,
    base_topic: &str,
    bms: &mut Option<DalyBMS>,
    interval: &mut Duration,
    publisher: &mqtt::MqttPublisher,
) -> ControlFlow {
    let mut flow = ControlFlow::Continue;
    let (command, result) = match parse_control_message(base_topic, &message) {
        Err(error) => (message.topic.clone(), Err(error.to_string())),
        Ok((command, ControlAction::PollNow)) => {
            flow = ControlFlow::PollNow;
            (command, Ok("Measurement requested".to_owned()))
        }
        Ok((command, ControlAction::SetInterval(value))) => {
            *interval = value;
            (
                command,
                Ok(format!(
                    "Polling interval set to {}",
                    humantime::format_duration(value)
                )),
            )
        }
        Ok((command, action)) => {
            let result = match bms.as_mut() {
                Some(connection) => match action {
                    ControlAction::SetSoc(value) => connection
                        .set_soc(value)
                        .await
                        .map(|()| format!("SOC set to {value}%"))
                        .map_err(|error| error.to_string()),
                    ControlAction::SetChargeMosfet(enable) => connection
                        .set_charge_mosfet(enable)
                        .await
                        .map(|()| format!("Charge MOSFET set to {enable}"))
                        .map_err(|error| error.to_string()),
                    ControlAction::SetDischargeMosfet(enable) => connection
                        .set_discharge_mosfet(enable)
                        .await
                        .map(|()| format!("Discharge MOSFET set to {enable}"))
                        .map_err(|error| error.to_string()),
                    ControlAction::PollNow | ControlAction::SetInterval(_) => unreachable!(),
                },
                None => Err("BMS is unavailable".to_owned()),
            };
            if result.is_ok() {
                publisher.set_device_availability(Some(true));
            } else if bms.is_some() {
                *bms = None;
                publisher.set_device_availability(Some(false));
                flow = ControlFlow::Reconnect;
            }
            (command, result)
        }
    };
    let response = json!({
        "command": command,
        "status": if result.is_ok() { "ok" } else { "error" },
        "message": result.unwrap_or_else(|error| error),
    })
    .to_string();
    if let Err(error) = publisher.publish_control_result(&response) {
        error!("Failed to publish MQTT control result: {error}");
    }
    flow
}

async fn receive_control_message(
    receiver: &mut Option<tokio::sync::mpsc::Receiver<mqtt::MqttControlMessage>>,
) -> Option<mqtt::MqttControlMessage> {
    match receiver {
        Some(receiver) => receiver.recv().await,
        None => std::future::pending().await,
    }
}

type ShutdownSignal =
    std::pin::Pin<Box<dyn std::future::Future<Output = std::io::Result<()>> + Send>>;

async fn wait_for_retry(
    delay: Duration,
    shutdown: &mut ShutdownSignal,
    control_receiver: &mut Option<tokio::sync::mpsc::Receiver<mqtt::MqttControlMessage>>,
    bms: &mut Option<DalyBMS>,
    interval: &mut Duration,
    publisher: Option<&mqtt::MqttPublisher>,
) -> WaitOutcome {
    let timer = tokio::time::sleep(delay);
    tokio::pin!(timer);
    loop {
        tokio::select! {
            signal = shutdown.as_mut() => {
                if let Err(error) = signal {
                    warn!("Failed to listen for Ctrl-C: {error}");
                }
                return WaitOutcome::Shutdown;
            }
            _ = &mut timer => return WaitOutcome::Elapsed,
            message = receive_control_message(control_receiver) => {
                match message {
                    Some(message) => {
                        if let Some(publisher) = publisher {
                            let flow = handle_control_message(
                                message,
                                publisher.topic(),
                                bms,
                                interval,
                                publisher,
                            ).await;
                            if flow != ControlFlow::Continue {
                                return WaitOutcome::PollNow;
                            }
                        }
                    }
                    None => *control_receiver = None,
                }
            }
        }
    }
}

async fn wait_for_next_poll(
    interval: &mut Duration,
    shutdown: &mut ShutdownSignal,
    control_receiver: &mut Option<tokio::sync::mpsc::Receiver<mqtt::MqttControlMessage>>,
    bms: &mut Option<DalyBMS>,
    publisher: Option<&mqtt::MqttPublisher>,
) -> WaitOutcome {
    let timer = tokio::time::sleep(*interval);
    tokio::pin!(timer);
    loop {
        tokio::select! {
            signal = shutdown.as_mut() => {
                if let Err(error) = signal {
                    warn!("Failed to listen for Ctrl-C: {error}");
                }
                return WaitOutcome::Shutdown;
            }
            _ = &mut timer => return WaitOutcome::Elapsed,
            message = receive_control_message(control_receiver) => {
                match message {
                    Some(message) => {
                        if let Some(publisher) = publisher {
                            let flow = handle_control_message(
                                message,
                                publisher.topic(),
                                bms,
                                interval,
                                publisher,
                            ).await;
                            match flow {
                                ControlFlow::Continue => {
                                    timer.as_mut().reset(tokio::time::Instant::now() + *interval);
                                }
                                ControlFlow::PollNow | ControlFlow::Reconnect => {
                                    return WaitOutcome::PollNow;
                                }
                            }
                        }
                    }
                    None => *control_receiver = None,
                }
            }
        }
    }
}

fn publish_simple_format(
    publisher: &mqtt::MqttPublisher,
    base_topic: &str,
    metric_name: &str,
    value: &serde_json::Value,
) {
    fn publish_recursive(publisher: &mqtt::MqttPublisher, topic: &str, value: &serde_json::Value) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, value) in map {
                    publish_recursive(publisher, &format!("{topic}/{key}"), value);
                }
            }
            serde_json::Value::Array(values) => {
                for (index, value) in values.iter().enumerate() {
                    publish_recursive(publisher, &format!("{topic}/{index}"), value);
                }
            }
            serde_json::Value::String(value) => {
                if let Err(error) = publisher.publish(topic, value) {
                    error!("Failed to publish message to topic {topic}: {error}");
                }
            }
            serde_json::Value::Number(value) => {
                if let Err(error) = publisher.publish(topic, &value.to_string()) {
                    error!("Failed to publish message to topic {topic}: {error}");
                }
            }
            serde_json::Value::Bool(value) => {
                if let Err(error) = publisher.publish(topic, &value.to_string()) {
                    error!("Failed to publish message to topic {topic}: {error}");
                }
            }
            serde_json::Value::Null => {}
        }
    }

    publish_recursive(publisher, &format!("{base_topic}/{metric_name}"), value);
}

fn publish_metrics(
    publisher: &mqtt::MqttPublisher,
    format: &commandline::MqttFormat,
    fetched: &HashMap<String, FetchedData>,
) {
    match format {
        commandline::MqttFormat::Json => {
            let mut data = serde_json::Map::new();
            data.insert(
                "timestamp".to_owned(),
                json!(chrono::Utc::now().to_rfc3339()),
            );
            for (name, value) in fetched {
                match value.to_json_value() {
                    Ok(value) => {
                        data.insert(name.clone(), value);
                    }
                    Err(error) => error!("Failed to serialize '{name}': {error}"),
                }
            }
            if data.len() > 1 {
                match serde_json::to_string(&data) {
                    Ok(payload) => {
                        if let Err(error) = publisher.publish(publisher.topic(), &payload) {
                            error!("Failed to publish data to MQTT: {error}");
                        }
                    }
                    Err(error) => error!("Failed to serialize data to JSON string: {error}"),
                }
            }
        }
        commandline::MqttFormat::Simple => {
            for (name, value) in fetched {
                match value.to_json_value() {
                    Ok(value) => publish_simple_format(publisher, publisher.topic(), name, &value),
                    Err(error) => error!("Failed to serialize '{name}': {error}"),
                }
            }
        }
    }
}

pub async fn run(
    device: String,
    timeout: Duration,
    delay: Duration,
    retries: u8,
    output: commandline::DaemonOutput,
    interval: Duration,
    metrics_to_fetch: Vec<String>,
) -> Result<()> {
    info!(
        "Starting daemon mode: output={output:?}, interval={interval:?}, metrics={metrics_to_fetch:?}"
    );
    if !metrics_to_fetch.iter().any(|metric| metric == "all") {
        for metric in &metrics_to_fetch {
            if !ALL_METRICS.contains(&metric.as_str()) {
                bail!(
                    "Unknown metric name '{}'. Valid metrics are: {:?}, or 'all'.",
                    metric,
                    ALL_METRICS
                );
            }
        }
    }

    let (mqtt_publisher, mut control_receiver) =
        if let commandline::DaemonOutput::Mqtt { config_file, .. } = &output {
            let config = mqtt::MqttConfig::load(config_file)
                .with_context(|| format!("Failed to open MQTT config file at '{config_file}'"))?;
            info!("Successfully loaded MQTT config from {config_file}: {config:?}");
            let (publisher, receiver) = mqtt::MqttPublisher::new(config)?;
            (Some(publisher), Some(receiver))
        } else {
            (None, None)
        };

    let mut shutdown: ShutdownSignal = Box::pin(tokio::signal::ctrl_c());
    let mut bms = None;
    let mut reconnect_delay = INITIAL_RECONNECT_DELAY;
    let mut interval = interval;
    'daemon: loop {
        if bms.is_none() {
            match connect_bms(&device, timeout, delay, retries).await {
                Ok(connection) => {
                    info!("Connected to BMS on {device}");
                    bms = Some(connection);
                }
                Err(error) => {
                    warn!("Cannot connect to BMS on {device}: {error:#}");
                    if let Some(publisher) = &mqtt_publisher {
                        publisher.set_device_availability(Some(false));
                    }
                    match wait_for_retry(
                        reconnect_delay,
                        &mut shutdown,
                        &mut control_receiver,
                        &mut bms,
                        &mut interval,
                        mqtt_publisher.as_ref(),
                    )
                    .await
                    {
                        WaitOutcome::Shutdown => break 'daemon,
                        WaitOutcome::Elapsed => {
                            reconnect_delay = (reconnect_delay * RECONNECT_BACKOFF_FACTOR)
                                .min(MAX_RECONNECT_DELAY);
                        }
                        WaitOutcome::PollNow => {}
                    }
                    continue;
                }
            }
        }

        let metrics = if metrics_to_fetch.iter().any(|metric| metric == "all") {
            ALL_METRICS
                .iter()
                .map(|metric| (*metric).to_owned())
                .collect()
        } else {
            metrics_to_fetch.clone()
        };
        let fetched = match fetch_metrics(bms.as_mut().expect("BMS connected"), &metrics).await {
            Ok(fetched) => {
                reconnect_delay = INITIAL_RECONNECT_DELAY;
                if let Some(publisher) = &mqtt_publisher {
                    publisher.set_device_availability(Some(true));
                }
                fetched
            }
            Err(error) => {
                error!("Error fetching BMS metrics: {error:#}");
                bms = None;
                if let Some(publisher) = &mqtt_publisher {
                    publisher.set_device_availability(Some(false));
                }
                match wait_for_retry(
                    reconnect_delay,
                    &mut shutdown,
                    &mut control_receiver,
                    &mut bms,
                    &mut interval,
                    mqtt_publisher.as_ref(),
                )
                .await
                {
                    WaitOutcome::Shutdown => break 'daemon,
                    WaitOutcome::Elapsed => {
                        reconnect_delay =
                            (reconnect_delay * RECONNECT_BACKOFF_FACTOR).min(MAX_RECONNECT_DELAY);
                    }
                    WaitOutcome::PollNow => {}
                }
                continue;
            }
        };

        match &output {
            commandline::DaemonOutput::Console => {
                println!("--- Data at {} ---", chrono::Local::now().to_rfc3339());
                for (name, value) in &fetched {
                    println!("{name}: {}", value.as_debug_string());
                }
                println!("--------------------------");
            }
            commandline::DaemonOutput::Mqtt { format, .. } => {
                if let Some(publisher) = &mqtt_publisher {
                    publish_metrics(publisher, format, &fetched);
                }
            }
        }

        match wait_for_next_poll(
            &mut interval,
            &mut shutdown,
            &mut control_receiver,
            &mut bms,
            mqtt_publisher.as_ref(),
        )
        .await
        {
            WaitOutcome::Shutdown => break 'daemon,
            WaitOutcome::Elapsed | WaitOutcome::PollNow => {}
        }
    }

    info!("Daemon stopped cleanly.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(topic: &str, payload: &str) -> mqtt::MqttControlMessage {
        mqtt::MqttControlMessage {
            topic: format!("dalybms/set/{topic}"),
            payload: payload.to_owned(),
        }
    }

    #[test]
    fn control_poll_requires_now_payload() {
        assert!(matches!(
            parse_control_message("dalybms", &control("poll", "now")),
            Ok((command, ControlAction::PollNow)) if command == "poll"
        ));
        assert!(parse_control_message("dalybms", &control("poll", "later")).is_err());
    }

    #[test]
    fn control_interval_enforces_bounds() {
        assert!(parse_control_message("dalybms", &control("interval", "1s")).is_ok());
        assert!(parse_control_message("dalybms", &control("interval", "1h")).is_ok());
        assert!(parse_control_message("dalybms", &control("interval", "999ms")).is_err());
        assert!(parse_control_message("dalybms", &control("interval", "3601s")).is_err());
    }

    #[test]
    fn control_soc_and_mosfet_payloads_are_validated() {
        assert!(parse_control_message("dalybms", &control("soc", "0")).is_ok());
        assert!(parse_control_message("dalybms", &control("soc", "100")).is_ok());
        assert!(parse_control_message("dalybms", &control("soc", "100.1")).is_err());
        assert!(parse_control_message("dalybms", &control("soc", "NaN")).is_err());
        assert!(parse_control_message("dalybms", &control("charge_mosfet", "false")).is_ok());
        assert!(parse_control_message("dalybms", &control("discharge_mosfet", "true")).is_ok());
        assert!(parse_control_message("dalybms", &control("reset", "true")).is_err());
    }
}
