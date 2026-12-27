use anyhow::{bail, Context, Result};
use dalybms_lib::telemetry::{DalyBmsSnapshot, DEVICE_TYPE};
use device_daemon_core::mqtt::state_envelope;
use device_daemon_core::MqttConfig;
use rumqttc::{
    AsyncClient, Event, Incoming, LastWill, MqttOptions, PublishOptions, QoS, Transport,
};
use std::{
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::mpsc;

#[derive(Debug)]
pub struct MqttControlMessage {
    pub topic: String,
    pub payload: String,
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
        let keep_alive_secs = u16::try_from(config.keep_alive.as_secs())
            .context("MQTT keep-alive must fit in whole seconds")?;
        options.set_keep_alive(keep_alive_secs);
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

    pub fn publish_state(&self, snapshot: &DalyBmsSnapshot) -> Result<()> {
        let payload = state_envelope(DEVICE_TYPE, snapshot)?;
        self.client
            .try_publish(
                format!("{}/state", self.topic),
                payload,
                PublishOptions::new(self.qos).retained(),
            )
            .with_context(|| format!("Failed to queue state for topic {}/state", self.topic))
    }

    pub fn publish_individual(&self, snapshot: &DalyBmsSnapshot) -> Result<()> {
        for (name, payload) in individual_values(snapshot) {
            self.client
                .try_publish(
                    format!("{}/{name}", self.topic),
                    payload,
                    PublishOptions::new(self.qos).retained(),
                )
                .with_context(|| format!("Failed to queue MQTT value for topic {name}"))?;
        }
        Ok(())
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

pub fn individual_values(snapshot: &DalyBmsSnapshot) -> Vec<(String, String)> {
    fn flatten(path: &str, value: &serde_json::Value, output: &mut Vec<(String, String)>) {
        match value {
            serde_json::Value::Object(fields) => {
                let mut fields = fields.iter().collect::<Vec<_>>();
                fields.sort_by_key(|(name, _)| *name);
                for (name, value) in fields {
                    let path = if path.is_empty() {
                        name.to_owned()
                    } else {
                        format!("{path}/{name}")
                    };
                    flatten(&path, value, output);
                }
            }
            serde_json::Value::Array(items) => {
                for (index, value) in items.iter().enumerate() {
                    flatten(&format!("{path}/{index}"), value, output);
                }
            }
            serde_json::Value::Null => {}
            serde_json::Value::String(value) => output.push((path.to_owned(), value.clone())),
            value => output.push((path.to_owned(), value.to_string())),
        }
    }

    let mut output = Vec::new();
    for (name, value) in &snapshot.metrics {
        flatten(name, value, &mut output);
    }
    output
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
    fn state_payload_uses_shared_envelope() {
        let snapshot: DalyBmsSnapshot =
            serde_json::from_value(serde_json::json!({"soc": {"soc_percent": 87.5}})).unwrap();
        let payload = state_envelope(DEVICE_TYPE, &snapshot).unwrap();
        let value: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert!(value.get("schema_version").is_none());
        assert_eq!(value["device"], DEVICE_TYPE);
        assert!(value["timestamp_unix_ms"].is_u64());
        assert_eq!(value["values"]["soc"]["soc_percent"], 87.5);
    }
}
