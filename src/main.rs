use anyhow::{Context, Result};
use clap::Parser;
use device_daemon_core::service::ServiceAction as CoreServiceAction;
use log::*;
use std::{ops::Deref, panic, path::Path};

mod commandline;
mod config;
mod daemon;
mod mqtt;

fn install_panic_hook() {
    panic::set_hook(Box::new(|panic_info| {
        let (filename, line, column) = panic_info
            .location()
            .map(|loc| (loc.file(), loc.line(), loc.column()))
            .unwrap_or(("<unknown>", 0, 0));
        let cause = panic_info
            .payload()
            .downcast_ref::<String>()
            .map(String::deref);
        let cause = cause.unwrap_or_else(|| {
            panic_info
                .payload()
                .downcast_ref::<&str>()
                .copied()
                .unwrap_or("<cause unknown>")
        });

        error!(
            "Thread '{}' panicked at {}:{}:{}: {}",
            std::thread::current().name().unwrap_or("<unknown>"),
            filename,
            line,
            column,
            cause
        );
    }));
}

async fn confirm(prompt: &str) -> Result<bool> {
    use tokio::io::AsyncBufReadExt;

    eprintln!("{prompt}");
    let mut input = String::new();
    tokio::io::BufReader::new(tokio::io::stdin())
        .read_line(&mut input)
        .await?;
    Ok(input.trim().eq_ignore_ascii_case("y"))
}

#[tokio::main]
async fn main() -> Result<()> {
    let args = commandline::CliArgs::parse();
    let _log_handle =
        device_daemon_core::logging::init_flexi_logger(args.verbose.log_level_filter())?;
    install_panic_hook();
    let config_path = args.config.clone();

    if let commandline::CliCommands::Service { action } = &args.command {
        let (core_action, options) = action.as_core_parts();
        if matches!(core_action, CoreServiceAction::Install) {
            config::Config::load(&config_path)?;
        }
        return device_daemon_core::service_cli::manage_configured_service(
            core_action,
            "dalybms",
            options,
            Path::new(&config_path),
            &["daemon", "--output-mode", "mqtt"],
        );
    }

    let config = config::Config::load(&config_path)?;
    let device = config.resolve_device(args.device);
    let timeout = args.timeout.unwrap_or(config.connection.timeout);
    let delay = args.delay.unwrap_or(config.connection.delay);
    let retries = args.retries.unwrap_or(config.connection.serial.retries);

    match args.command {
        commandline::CliCommands::Service { .. } => unreachable!("service handled above"),
        commandline::CliCommands::Daemon {
            output_mode,
            poll_interval,
            metrics,
            format,
        } => {
            let output_mode = output_mode.unwrap_or(config.output.mode);
            let interval = poll_interval.unwrap_or(config.daemon.poll_interval);
            let metrics = metrics.unwrap_or_else(|| config.daemon.metrics.clone());
            let format = format.unwrap_or(config.output.format);
            daemon::run(
                device,
                timeout,
                delay,
                retries,
                output_mode,
                interval,
                metrics,
                format,
                &config.mqtt,
            )
            .await?;
        }
        command => {
            let mut bms = daemon::connect_bms(&device, timeout, delay, retries).await?;
            macro_rules! print_info {
                ($label:expr, $value:expr) => {{
                    println!("{}: {:?}", $label, $value?);
                }};
            }

            match command {
                commandline::CliCommands::Status => {
                    print_info!(
                        "Status",
                        bms.get_status().await.context("Cannot get status")
                    );
                }
                commandline::CliCommands::Soc => {
                    print_info!("SOC", bms.get_soc().await.context("Cannot get SOC"));
                }
                commandline::CliCommands::VoltageRange => print_info!(
                    "Voltage range",
                    bms.get_cell_voltage_range()
                        .await
                        .context("Cannot get voltage range")
                ),
                commandline::CliCommands::TemperatureRange => print_info!(
                    "Temperature range",
                    bms.get_temperature_range()
                        .await
                        .context("Cannot get temperature range")
                ),
                commandline::CliCommands::Mosfet => print_info!(
                    "Mosfet",
                    bms.get_mosfet_status()
                        .await
                        .context("Cannot get mosfet status")
                ),
                commandline::CliCommands::CellVoltages => {
                    bms.get_status().await.context("Cannot get status")?;
                    print_info!(
                        "Cell Voltages",
                        bms.get_cell_voltages()
                            .await
                            .context("Cannot get cell voltages")
                    );
                }
                commandline::CliCommands::CellTemperatures => {
                    bms.get_status().await.context("Cannot get status")?;
                    print_info!(
                        "Cell temperatures",
                        bms.get_cell_temperatures()
                            .await
                            .context("Cannot get cell temperatures")
                    );
                }
                commandline::CliCommands::Balancing => {
                    bms.get_status().await.context("Cannot get status")?;
                    print_info!(
                        "Balancing status",
                        bms.get_balancing_status()
                            .await
                            .context("Cannot get balancing stats")
                    );
                }
                commandline::CliCommands::Errors => {
                    print_info!(
                        "Errors",
                        bms.get_errors().await.context("Cannot get errors")
                    );
                }
                commandline::CliCommands::RatedCapacity => print_info!(
                    "Rated capacity",
                    bms.get_rated_capacity()
                        .await
                        .context("Cannot get rated capacity")
                ),
                commandline::CliCommands::BatteryInfo => print_info!(
                    "Battery info",
                    bms.get_battery_info()
                        .await
                        .context("Cannot get battery info")
                ),
                commandline::CliCommands::BatteryCode => print_info!(
                    "Battery code",
                    bms.get_battery_code()
                        .await
                        .context("Cannot get battery code")
                ),
                commandline::CliCommands::BatteryStat => print_info!(
                    "Battery stat",
                    bms.get_battery_stat()
                        .await
                        .context("Cannot get battery stat")
                ),
                commandline::CliCommands::BmsConfig => print_info!(
                    "BMS config",
                    bms.get_bms_config().await.context("Cannot get BMS config")
                ),
                commandline::CliCommands::Rtc => {
                    print_info!("RTC", bms.get_rtc().await.context("Cannot get RTC"));
                }
                commandline::CliCommands::SoftwareVersion => print_info!(
                    "Software version",
                    bms.get_software_version()
                        .await
                        .context("Cannot get software version")
                ),
                commandline::CliCommands::HardwareVersion => print_info!(
                    "Hardware version",
                    bms.get_hardware_version()
                        .await
                        .context("Cannot get hardware version")
                ),
                commandline::CliCommands::All => {
                    print_info!(
                        "Status",
                        bms.get_status().await.context("Cannot get status")
                    );
                    print_info!("SOC", bms.get_soc().await.context("Cannot get SOC"));
                    print_info!(
                        "Voltage range",
                        bms.get_cell_voltage_range()
                            .await
                            .context("Cannot get voltage range")
                    );
                    print_info!(
                        "Temperature range",
                        bms.get_temperature_range()
                            .await
                            .context("Cannot get temperature range")
                    );
                    print_info!(
                        "Mosfet",
                        bms.get_mosfet_status()
                            .await
                            .context("Cannot get mosfet status")
                    );
                    print_info!(
                        "Cell Voltages",
                        bms.get_cell_voltages()
                            .await
                            .context("Cannot get cell voltages")
                    );
                    print_info!(
                        "Cell temperatures",
                        bms.get_cell_temperatures()
                            .await
                            .context("Cannot get cell temperatures")
                    );
                    print_info!(
                        "Balancing status",
                        bms.get_balancing_status()
                            .await
                            .context("Cannot get balancing stats")
                    );
                    print_info!(
                        "Errors",
                        bms.get_errors().await.context("Cannot get errors")
                    );
                    print_info!(
                        "Rated capacity",
                        bms.get_rated_capacity()
                            .await
                            .context("Cannot get rated capacity")
                    );
                    print_info!(
                        "Battery info",
                        bms.get_battery_info()
                            .await
                            .context("Cannot get battery info")
                    );
                    print_info!(
                        "Battery code",
                        bms.get_battery_code()
                            .await
                            .context("Cannot get battery code")
                    );
                    print_info!(
                        "Battery stat",
                        bms.get_battery_stat()
                            .await
                            .context("Cannot get battery stat")
                    );
                    print_info!(
                        "BMS config",
                        bms.get_bms_config().await.context("Cannot get BMS config")
                    );
                    print_info!("RTC", bms.get_rtc().await.context("Cannot get RTC"));
                    print_info!(
                        "Software version",
                        bms.get_software_version()
                            .await
                            .context("Cannot get software version")
                    );
                    print_info!(
                        "Hardware version",
                        bms.get_hardware_version()
                            .await
                            .context("Cannot get hardware version")
                    );
                    print_info!("SOC", bms.get_soc().await.context("Cannot get SOC"));
                }
                commandline::CliCommands::SetSoc { soc_percent } => {
                    if !(0.0..=100.0).contains(&soc_percent) {
                        let clamped = soc_percent.clamp(0.0, 100.0);
                        eprintln!(
                            "Warning: Input SOC {:.1}% is out of range [0.0 - 100.0]%. Falling back to {:.1}%.",
                            soc_percent, clamped
                        );
                    }
                    bms.set_soc(soc_percent).await.context("Cannot set SOC")?;
                }
                commandline::CliCommands::SetChargeMosfet { enable, force } => {
                    if !enable
                        && !force
                        && !confirm("Warning: Disabling the charge MOSFET will prevent the battery from charging. Pass --force to skip confirmation. Continue? [y/N]").await?
                    {
                        eprintln!("Operation cancelled.");
                        return Ok(());
                    }
                    bms.set_charge_mosfet(enable)
                        .await
                        .context("Cannot set charge mosfet")?;
                }
                commandline::CliCommands::SetDischargeMosfet { enable, force } => {
                    if !enable
                        && !force
                        && !confirm("Warning: Disabling the discharge MOSFET will cut power output from the battery! Pass --force to skip confirmation. Continue? [y/N]").await?
                    {
                        eprintln!("Operation cancelled.");
                        return Ok(());
                    }
                    bms.set_discharge_mosfet(enable)
                        .await
                        .context("Cannot set discharge mosfet")?;
                }
                commandline::CliCommands::Reset { force } => {
                    if !force
                        && !confirm("CRITICAL WARNING: Resetting the BMS to factory defaults may alter essential operating parameters! Pass --force to skip confirmation. Are you sure you want to proceed? [y/N]").await?
                    {
                        eprintln!("Operation cancelled.");
                        return Ok(());
                    }
                    bms.reset().await?;
                }
                commandline::CliCommands::Daemon { .. }
                | commandline::CliCommands::Service { .. } => unreachable!(),
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use dalybms_lib::protocol::{IOState, Soc as BmsSoc, Status as BmsStatus};
    use serde_json::{json, Value as JsonValue};

    fn default_bms_status() -> BmsStatus {
        BmsStatus {
            cells: 16,
            temperature_sensors: 2,
            charger_running: false,
            load_running: true,
            states: IOState {
                di1: false,
                di2: false,
                di3: false,
                di4: false,
                do1: true,
                do2: false,
                do3: false,
                do4: false,
            },
            cycles: 123,
            mosfet_temperature: None,
        }
    }

    fn default_bms_soc() -> BmsSoc {
        BmsSoc {
            total_voltage: 54.3,
            current: -1.2,
            soc_percent: 85.5,
        }
    }

    #[test]
    fn test_serialize_bms_data_to_json_full() {
        let bms_status = Some(default_bms_status());
        let bms_soc = Some(default_bms_soc());
        let cell_voltages = Some(vec![3.301, 3.302, 3.300, 3.303]);
        let cell_temperatures = Some(vec![25, 26]);

        let mut data_to_publish_map = serde_json::Map::new();
        let timestamp = jiff::Timestamp::now().to_string();
        data_to_publish_map.insert("timestamp".to_string(), json!(timestamp));

        if let Some(status) = &bms_status {
            data_to_publish_map.insert("status".to_string(), serde_json::to_value(status).unwrap());
        }
        if let Some(soc) = &bms_soc {
            data_to_publish_map.insert("soc".to_string(), serde_json::to_value(soc).unwrap());
        }
        if let Some(voltages) = &cell_voltages {
            data_to_publish_map.insert(
                "cell_voltages".to_string(),
                serde_json::to_value(voltages).unwrap(),
            );
        }
        if let Some(temperatures) = &cell_temperatures {
            data_to_publish_map.insert(
                "cell_temperatures".to_string(),
                serde_json::to_value(temperatures).unwrap(),
            );
        }

        let json_payload = serde_json::to_string(&data_to_publish_map).unwrap();
        let parsed_value: JsonValue = serde_json::from_str(&json_payload).unwrap();

        assert_eq!(parsed_value["timestamp"], timestamp);
        assert!(parsed_value["status"].is_object());
        assert_eq!(parsed_value["status"]["cells"], 16);
        assert!(parsed_value["soc"].is_object());
        assert_eq!(parsed_value["soc"]["soc_percent"], 85.5);
        assert!(parsed_value["cell_voltages"].is_array());
        assert_eq!(parsed_value["cell_voltages"].as_array().unwrap().len(), 4);
        assert_eq!(parsed_value["cell_voltages"][0], 3.301);
        assert!(parsed_value["cell_temperatures"].is_array());
        assert_eq!(
            parsed_value["cell_temperatures"].as_array().unwrap().len(),
            2
        );
        assert_eq!(parsed_value["cell_temperatures"][0], 25);
    }

    #[test]
    fn test_serialize_bms_data_partial() {
        let bms_status: Option<BmsStatus> = None;
        let bms_soc = Some(default_bms_soc());

        let mut data_to_publish_map = serde_json::Map::new();
        let timestamp = jiff::Timestamp::now().to_string();
        data_to_publish_map.insert("timestamp".to_string(), json!(timestamp));

        if let Some(status) = &bms_status {
            data_to_publish_map.insert("status".to_string(), serde_json::to_value(status).unwrap());
        }
        if let Some(soc) = &bms_soc {
            data_to_publish_map.insert("soc".to_string(), serde_json::to_value(soc).unwrap());
        }

        let json_payload = serde_json::to_string(&data_to_publish_map).unwrap();
        let parsed_value: JsonValue = serde_json::from_str(&json_payload).unwrap();

        assert_eq!(parsed_value["timestamp"], timestamp);
        assert!(parsed_value["status"].is_null());
        assert!(parsed_value["soc"].is_object());
        let total_voltage_json = parsed_value["soc"]["total_voltage"].as_f64().unwrap();
        assert!((total_voltage_json - 54.3).abs() < 1e-5);
        assert!(parsed_value["cell_voltages"].is_null());
        assert!(parsed_value["cell_temperatures"].is_null());
        assert_eq!(parsed_value.as_object().unwrap().keys().count(), 2);
    }

    #[test]
    fn test_serialize_bms_data_empty() {
        let mut data_to_publish_map = serde_json::Map::new();
        let timestamp = jiff::Timestamp::now().to_string();
        data_to_publish_map.insert("timestamp".to_string(), json!(timestamp));
        assert_eq!(data_to_publish_map.len(), 1);
        assert!(data_to_publish_map.contains_key("timestamp"));

        let json_payload = serde_json::to_string(&data_to_publish_map).unwrap();
        let parsed_value: JsonValue = serde_json::from_str(&json_payload).unwrap();
        assert_eq!(parsed_value.as_object().unwrap().keys().count(), 1);
        assert_eq!(parsed_value["timestamp"], timestamp);
    }
}
