use anyhow::Result;
use dalybms_lib::{telemetry::DEVICE_TYPE, tokio_serial_async::DalyBMS};
use device_daemon_core::{
    mqtt::{
        parse_mqtt_set_payload, process_daemon_command, MqttClient, MqttCommandResult,
        MqttControlMessage, MqttOutput,
    },
    CommandEffect, MqttConfig, OutputFormat,
};
use std::time::Duration;
use tokio::sync::mpsc;

pub struct MqttSetup {
    pub output: MqttOutput,
    pub client: MqttClient,
    pub commands: Option<mpsc::Receiver<MqttControlMessage>>,
}

pub fn setup(config: &MqttConfig, format: OutputFormat) -> Result<MqttSetup> {
    let control_filter = (config.allow_control || config.allow_daemon_control)
        .then(|| format!("{}/command/#", config.topic));
    let mut output = MqttOutput::new(config, DEVICE_TYPE, format, control_filter, true)?;
    let client = output.client();
    let commands = (config.allow_control || config.allow_daemon_control)
        .then(|| output.take_control_receiver())
        .flatten();
    Ok(MqttSetup {
        output,
        client,
        commands,
    })
}

pub async fn handle_command(
    mqtt: &MqttClient,
    bms: &mut Option<DalyBMS>,
    message: MqttControlMessage,
    connected: bool,
    allow_control: bool,
    allow_daemon_control: bool,
    poll_interval: &mut Duration,
) -> Result<CommandEffect> {
    if let Some(command) = mqtt.command_name(&message.topic, "daemon") {
        return handle_daemon_control(
            mqtt,
            command,
            &message.payload,
            allow_daemon_control,
            poll_interval,
        )
        .await;
    }

    if let Some(command) = mqtt.command_name(&message.topic, "device") {
        return handle_device_command(
            mqtt,
            bms,
            command,
            &message.payload,
            connected,
            allow_control,
        )
        .await;
    }

    publish_result(
        mqtt,
        None,
        "unknown",
        "rejected",
        None,
        Some("unsupported command topic".to_owned()),
    )
    .await;
    Ok(CommandEffect::Continue)
}

async fn handle_daemon_control(
    mqtt: &MqttClient,
    command: &str,
    payload: &[u8],
    allow_daemon_control: bool,
    poll_interval: &mut Duration,
) -> Result<CommandEffect> {
    let outcome = process_daemon_command(command, payload, allow_daemon_control, "", poll_interval);
    if let Some(seconds) = outcome.poll_interval_secs {
        if let Err(error) = mqtt.publish_daemon_poll_interval(seconds).await {
            log::warn!("Failed to publish updated daemon poll interval: {error:#}");
        }
    }
    publish_result_message(mqtt, &outcome.result).await;
    Ok(outcome.effect)
}

async fn handle_device_command(
    mqtt: &MqttClient,
    bms: &mut Option<DalyBMS>,
    command: &str,
    payload: &[u8],
    connected: bool,
    allow_control: bool,
) -> Result<CommandEffect> {
    let request = match parse_mqtt_set_payload(payload, "value") {
        Ok(request) => request,
        Err(error) => {
            publish_result(
                mqtt,
                None,
                &format!("device/{command}"),
                "rejected",
                None,
                Some(format!(
                    "payload must be a scalar value or JSON with a `value` field: {error:#}"
                )),
            )
            .await;
            return Ok(CommandEffect::Continue);
        }
    };

    if !allow_control {
        publish_result(
            mqtt,
            request.request_id,
            &format!("device/{command}"),
            "rejected",
            None,
            Some("device control is disabled; set allow_control: true to enable it".to_owned()),
        )
        .await;
        return Ok(CommandEffect::Continue);
    }
    if !connected {
        publish_result(
            mqtt,
            request.request_id,
            &format!("device/{command}"),
            "rejected",
            None,
            Some("BMS is offline".to_owned()),
        )
        .await;
        return Ok(CommandEffect::Continue);
    }

    let mut reconnect = false;
    let mut rejected = false;
    let result: std::result::Result<(), String> = match command {
        "soc" => match request.value.trim().parse::<f32>() {
            Ok(value) if value.is_finite() && (0.0..=100.0).contains(&value) => {
                match bms.as_mut() {
                    Some(connection) => connection.set_soc(value).await.map_err(|error| {
                        reconnect = true;
                        error.to_string()
                    }),
                    None => {
                        reconnect = true;
                        Err("BMS is unavailable".to_owned())
                    }
                }
            }
            Ok(_) => {
                rejected = true;
                Err("SOC must be between 0 and 100".to_owned())
            }
            Err(_) => {
                rejected = true;
                Err("SOC must be a number".to_owned())
            }
        },
        "charge_mosfet" => match parse_bool(&request.value) {
            Some(enable) => match bms.as_mut() {
                Some(connection) => connection.set_charge_mosfet(enable).await.map_err(|error| {
                    reconnect = true;
                    error.to_string()
                }),
                None => {
                    reconnect = true;
                    Err("BMS is unavailable".to_owned())
                }
            },
            None => {
                rejected = true;
                Err("Charge MOSFET payload must be true or false".to_owned())
            }
        },
        "discharge_mosfet" => match parse_bool(&request.value) {
            Some(enable) => match bms.as_mut() {
                Some(connection) => {
                    connection
                        .set_discharge_mosfet(enable)
                        .await
                        .map_err(|error| {
                            reconnect = true;
                            error.to_string()
                        })
                }
                None => {
                    reconnect = true;
                    Err("BMS is unavailable".to_owned())
                }
            },
            None => {
                rejected = true;
                Err("Discharge MOSFET payload must be true or false".to_owned())
            }
        },
        other => {
            rejected = true;
            Err(format!("unsupported MQTT device command '{other}'"))
        }
    };

    if reconnect {
        *bms = None;
    }

    let (status, error) = match result {
        Ok(()) => ("applied", None),
        Err(error) if rejected => ("rejected", Some(error)),
        Err(error) => {
            log::error!("Failed to execute MQTT command '{command}': {error}");
            ("failed", Some(error))
        }
    };
    publish_result(
        mqtt,
        request.request_id,
        &format!("device/{command}"),
        status,
        None,
        error,
    )
    .await;
    Ok(if reconnect {
        CommandEffect::Reconnect
    } else {
        CommandEffect::Continue
    })
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

async fn publish_result(
    mqtt: &MqttClient,
    request_id: Option<String>,
    command: &str,
    status: &str,
    poll_interval_secs: Option<u64>,
    error: Option<String>,
) {
    publish_result_message(
        mqtt,
        &MqttCommandResult {
            request_id,
            command: command.to_owned(),
            status: status.to_owned(),
            poll_interval_secs,
            error,
        },
    )
    .await;
}

async fn publish_result_message(mqtt: &MqttClient, result: &MqttCommandResult) {
    if let Err(error) = mqtt.publish_command_result(result).await {
        log::warn!("Failed to publish MQTT command result: {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_boolean_command_values() {
        assert_eq!(parse_bool("true"), Some(true));
        assert_eq!(parse_bool("false"), Some(false));
        assert_eq!(parse_bool("1"), Some(true));
        assert_eq!(parse_bool("0"), Some(false));
        assert_eq!(parse_bool("invalid"), None);
    }
}
