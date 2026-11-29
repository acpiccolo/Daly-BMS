use anyhow::{bail, Context, Result};
use rumqttc::{
    AsyncClient, Event, Incoming, LastWill, MqttOptions, PublishOptions, QoS, Transport,
};
use serde::Deserialize;
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::mpsc;

#[derive(Debug)]
pub struct MqttControlMessage {
    pub topic: String,
    pub payload: String,
}

#[derive(Deserialize, Clone)]
pub struct MqttConfig {
    #[serde(default = "MqttConfig::default_host")]
    host: String,
    #[serde(default = "MqttConfig::default_port")]
    port: u16,
    #[serde(default)]
    tls: bool,
    username: Option<String>,
    password: Option<String>,
    #[serde(default = "MqttConfig::default_topic")]
    topic: String,
    #[serde(default = "MqttConfig::default_client_id")]
    client_id: String,
    #[serde(default)]
    qos: u8,
    #[serde(default = "MqttConfig::default_keep_alive_secs")]
    keep_alive_secs: u16,
    #[serde(default)]
    allow_control: bool,
}

impl std::fmt::Debug for MqttConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MqttConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("tls", &self.tls)
            .field("username", &self.username)
            .field("password", &self.password.as_ref().map(|_| "********"))
            .field("topic", &self.topic)
            .field("client_id", &self.client_id)
            .field("qos", &self.qos)
            .field("keep_alive_secs", &self.keep_alive_secs)
            .field("allow_control", &self.allow_control)
            .finish()
    }
}

impl MqttConfig {
    fn default_host() -> String {
        "localhost".into()
    }

    fn default_port() -> u16 {
        1883
    }

    fn default_topic() -> String {
        "dalybms".into()
    }

    fn default_client_id() -> String {
        "dalybms".into()
    }

    fn default_keep_alive_secs() -> u16 {
        30
    }

    pub const DEFAULT_CONFIG_FILE: &str = "mqtt.yaml";

    pub fn load(config_file_path: &str) -> Result<Self> {
        log::debug!("Loading config file from {config_file_path:?}");
        let config_file = std::fs::File::open(config_file_path)
            .with_context(|| format!("Cannot open MQTT config file {config_file_path:?}"))?;
        let mut config: Self = yaml_serde::from_reader(&config_file)
            .with_context(|| format!("Cannot read MQTT config from file: {config_file_path:?}"))?;

        if let Ok(value) = std::env::var("MQTT_HOST") {
            config.host = value;
        }
        if let Ok(value) = std::env::var("MQTT_PORT") {
            config.port = value
                .parse()
                .context("MQTT_PORT must be a valid port number")?;
        }
        if let Ok(value) = std::env::var("MQTT_TLS") {
            config.tls = value
                .parse()
                .context("MQTT_TLS must be either true or false")?;
        }
        if let Ok(value) = std::env::var("MQTT_USERNAME") {
            config.username = Some(value);
        }
        if let Ok(value) = std::env::var("MQTT_PASSWORD") {
            config.password = Some(value);
        }
        if let Ok(value) = std::env::var("MQTT_TOPIC") {
            config.topic = value;
        }
        if let Ok(value) = std::env::var("MQTT_CLIENT_ID") {
            config.client_id = value;
        }
        if let Ok(value) = std::env::var("MQTT_QOS") {
            config.qos = value.parse().context("MQTT_QOS must be 0, 1, or 2")?;
        }
        if let Ok(value) = std::env::var("MQTT_KEEP_ALIVE_SECS") {
            config.keep_alive_secs = value
                .parse()
                .context("MQTT_KEEP_ALIVE_SECS must be a valid number of seconds")?;
        }
        if let Ok(value) = std::env::var("MQTT_ALLOW_CONTROL") {
            config.allow_control = value
                .parse()
                .context("MQTT_ALLOW_CONTROL must be either true or false")?;
        }
        if config.host.trim().is_empty() {
            bail!("MQTT host must not be empty");
        }
        if config.port == 0 {
            bail!("MQTT port must be greater than zero");
        }
        if config.topic.trim().is_empty()
            || config.topic.contains('+')
            || config.topic.contains('#')
        {
            bail!("MQTT topic must be non-empty and cannot contain wildcards");
        }
        if config.client_id.trim().is_empty() {
            bail!("MQTT client_id must not be empty");
        }
        if config.keep_alive_secs == 0 {
            bail!("MQTT_KEEP_ALIVE_SECS must be greater than zero");
        }
        if config.username.is_none() && config.password.is_some() {
            bail!("MQTT password requires a username");
        }
        if config.qos > 2 {
            bail!("MQTT QoS must be 0, 1, or 2");
        }

        Ok(config)
    }
}

pub struct MqttPublisher {
    client: AsyncClient,
    topic: String,
    qos: QoS,
    connected: Arc<AtomicBool>,
    device_availability: Arc<AtomicU8>,
    event_task: tokio::task::JoinHandle<()>,
}

impl MqttPublisher {
    pub fn new(config: MqttConfig) -> Result<(Self, mpsc::Receiver<MqttControlMessage>)> {
        let qos = match config.qos {
            0 => QoS::AtMostOnce,
            1 => QoS::AtLeastOnce,
            2 => QoS::ExactlyOnce,
            _ => bail!("MQTT QoS must be 0, 1, or 2"),
        };
        let availability_topic = format!("{}/availability", config.topic);
        let mut options = MqttOptions::new(
            config.client_id.clone(),
            (config.host.as_str(), config.port),
        );
        options.set_keep_alive(config.keep_alive_secs);
        options.set_last_will(LastWill::new(
            availability_topic,
            "offline",
            QoS::AtLeastOnce,
            true,
        ));
        if let Some(username) = config.username {
            options.set_credentials(username, config.password.unwrap_or_default());
        } else if config.password.is_some() {
            bail!("MQTT password requires a username");
        }
        if config.tls {
            options.set_transport(
                Transport::try_tls_with_default_config()
                    .context("Failed to initialize MQTT TLS")?,
            );
        }

        let (client, mut eventloop) = AsyncClient::builder(options)
            .capacity(100)
            .try_build()
            .context("Failed to create MQTT client")?;
        let connected = Arc::new(AtomicBool::new(false));
        let device_availability = Arc::new(AtomicU8::new(0));
        let task_connected = connected.clone();
        let task_device_availability = device_availability.clone();
        let task_client = client.clone();
        let base_topic = config.topic.clone();
        let allow_control = config.allow_control;
        let (control_tx, control_rx) = mpsc::channel(32);

        let event_task = tokio::spawn(async move {
            loop {
                match eventloop.poll().await {
                    Ok(Event::Incoming(Incoming::ConnAck(_))) => {
                        task_connected.store(true, Ordering::SeqCst);
                        task_device_availability.store(0, Ordering::SeqCst);
                        log::info!("Connected to MQTT broker.");
                        publish_connection_status(
                            &task_client,
                            &base_topic,
                            task_device_availability.clone(),
                        );
                        if allow_control {
                            let filter = format!("{base_topic}/set/#");
                            let subscribe_client = task_client.clone();
                            tokio::spawn(async move {
                                if let Err(error) =
                                    subscribe_client.subscribe(filter, QoS::AtLeastOnce).await
                                {
                                    log::warn!(
                                        "Failed to subscribe to MQTT control topics: {error}"
                                    );
                                }
                            });
                        }
                    }
                    Ok(Event::Incoming(Incoming::Publish(publish))) if allow_control => {
                        if publish.retain {
                            log::warn!(
                                "Ignoring retained MQTT control message on {}",
                                String::from_utf8_lossy(&publish.topic)
                            );
                            continue;
                        }
                        let topic = String::from_utf8_lossy(&publish.topic).into_owned();
                        let payload = match String::from_utf8(publish.payload.to_vec()) {
                            Ok(payload) => payload,
                            Err(error) => {
                                log::warn!(
                                    "Ignoring non-UTF-8 MQTT control payload on {topic}: {error}"
                                );
                                continue;
                            }
                        };
                        if let Err(error) =
                            control_tx.try_send(MqttControlMessage { topic, payload })
                        {
                            log::warn!("Dropping MQTT control message: {error}");
                        }
                    }
                    Ok(_) => {}
                    Err(error) => {
                        if task_connected.swap(false, Ordering::SeqCst) {
                            log::warn!("MQTT connection lost: {error}");
                        } else {
                            log::debug!("MQTT connection unavailable: {error}");
                        }
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        });

        log::info!(
            "Starting MQTT publisher for {}:{} (client_id={})",
            config.host,
            config.port,
            config.client_id
        );
        Ok((
            Self {
                client,
                topic: config.topic,
                qos,
                connected,
                device_availability,
                event_task,
            },
            control_rx,
        ))
    }

    pub fn topic(&self) -> &str {
        &self.topic
    }

    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }

    pub fn publish(&self, topic: &str, payload: &str) -> Result<()> {
        self.client
            .try_publish(topic, payload, PublishOptions::new(self.qos))
            .with_context(|| format!("Failed to queue MQTT message for topic {topic}"))
    }

    pub fn publish_control_result(&self, payload: &str) -> Result<()> {
        self.publish(&format!("{}/result", self.topic), payload)
    }

    pub fn publish_state(&self, values: &serde_json::Value) -> Result<()> {
        let payload = state_payload("daly_bms", values)?;
        self.client
            .try_publish(
                format!("{}/state", self.topic),
                payload,
                PublishOptions::new(self.qos).retained(),
            )
            .with_context(|| format!("Failed to queue state for topic {}/state", self.topic))
    }

    pub async fn disconnect(self) {
        let payload = "offline";
        self.device_availability.store(2, Ordering::SeqCst);
        publish_retained(
            &self.client,
            &format!("{}/device/availability", self.topic),
            payload,
        );
        if let Err(error) = self
            .client
            .publish(
                format!("{}/availability", self.topic),
                payload,
                PublishOptions::new(QoS::AtLeastOnce).retained(),
            )
            .await
        {
            log::warn!("Failed to publish daemon offline state: {error}");
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        if let Err(error) = self.client.disconnect().await {
            log::warn!("Failed to disconnect from MQTT broker cleanly: {error}");
        }
        self.event_task.abort();
    }

    pub fn set_device_availability(&self, available: Option<bool>) {
        let (state, value) = match available {
            Some(true) => (1, "online"),
            Some(false) => (2, "offline"),
            None => (0, "unknown"),
        };
        self.device_availability.store(state, Ordering::SeqCst);
        if self.is_connected() {
            publish_retained(
                &self.client,
                &format!("{}/device/availability", self.topic),
                value,
            );
        }
    }
}

fn state_payload(device: &str, values: &serde_json::Value) -> Result<String> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("System clock is before the Unix epoch")?
        .as_millis() as u64;
    Ok(serde_json::json!({
        "schema_version": 1,
        "device": device,
        "timestamp_unix_ms": timestamp,
        "values": values,
    })
    .to_string())
}

fn publish_retained(client: &AsyncClient, topic: &str, payload: &str) {
    let client = client.clone();
    let topic = topic.to_owned();
    let payload = payload.to_owned();
    tokio::spawn(async move {
        if let Err(error) = client
            .publish(
                topic.clone(),
                payload,
                PublishOptions::at_least_once().retained(),
            )
            .await
        {
            log::warn!("Failed to queue retained MQTT message for {topic}: {error}");
        }
    });
}

fn publish_connection_status(
    client: &AsyncClient,
    base_topic: &str,
    device_availability: Arc<AtomicU8>,
) {
    let client = client.clone();
    let base_topic = base_topic.to_owned();
    tokio::spawn(async move {
        for (topic, payload) in [
            (format!("{base_topic}/availability"), "online"),
            (format!("{base_topic}/device/availability"), "unknown"),
        ] {
            if let Err(error) = client
                .publish(
                    topic.clone(),
                    payload,
                    PublishOptions::at_least_once().retained(),
                )
                .await
            {
                log::warn!("Failed to queue retained MQTT message for {topic}: {error}");
            }
        }
        let current_availability = match device_availability.load(Ordering::SeqCst) {
            1 => Some("online"),
            2 => Some("offline"),
            _ => None,
        };
        if let Some(payload) = current_availability {
            let topic = format!("{base_topic}/device/availability");
            if let Err(error) = client
                .publish(
                    topic.clone(),
                    payload,
                    PublishOptions::at_least_once().retained(),
                )
                .await
            {
                log::warn!("Failed to queue retained MQTT message for {topic}: {error}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mqtt_config_uses_shared_defaults() {
        let config: MqttConfig = yaml_serde::from_str("").unwrap();
        assert_eq!(config.host, "localhost");
        assert_eq!(config.port, 1883);
        assert!(!config.tls);
        assert_eq!(config.topic, "dalybms");
        assert_eq!(config.client_id, "dalybms");
        assert_eq!(config.qos, 0);
        assert_eq!(config.keep_alive_secs, 30);
    }

    #[test]
    fn state_payload_uses_shared_envelope() {
        let payload = state_payload(
            "daly_bms",
            &serde_json::json!({"soc": {"soc_percent": 87.5}}),
        )
        .unwrap();
        let value: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["device"], "daly_bms");
        assert!(value["timestamp_unix_ms"].is_u64());
        assert_eq!(value["values"]["soc"]["soc_percent"], 87.5);
    }
}
