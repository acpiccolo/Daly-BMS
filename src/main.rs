use anyhow::{Context, Result};
use clap::Parser;

mod commandline;
mod config;
mod daemon;
mod mqtt;

#[tokio::main]
async fn main() -> Result<()> {
    let args = commandline::Args::parse();
    let _log_handle =
        device_daemon_core::logging::init_flexi_logger(args.verbose.log_level_filter())?;
    let config_path = args.config.clone();

    let (device_override, command) = match args.connection {
        Some(commandline::Connection::Service { action }) => {
            return device_daemon_core::service_cli::handle_service_command(
                &action,
                "dalybms",
                &config_path,
                &["serial", "daemon", "--output-mode", "mqtt"],
                |path| {
                    config::Config::load(path)?;
                    Ok(())
                },
            );
        }
        Some(commandline::Connection::Serial { device, command }) => (device, command),
        None => (None, None),
    };

    let config = config::Config::load(&config_path)?;
    let device = config.resolve_device(device_override);
    let timeout = args.timeout.unwrap_or(config.connection.timeout);
    let delay = args.delay.unwrap_or(config.connection.delay);
    let retries = args.retries.unwrap_or(config.connection.serial.retries);
    let command = command.unwrap_or(commandline::Commands::Daemon {
        output_mode: None,
        poll_interval: None,
        format: None,
        metrics: None,
    });

    match command {
        commandline::Commands::Daemon {
            output_mode,
            poll_interval,
            metrics,
            format,
        } => {
            let output_mode = output_mode.unwrap_or(config.output.mode);
            let interval = poll_interval.unwrap_or(config.daemon.poll_interval);
            let metrics = metrics.unwrap_or_else(|| config.daemon.metrics.clone());
            let format = format.unwrap_or(
                if args.no_json && output_mode == commandline::OutputMode::Console {
                    commandline::OutputFormat::Individual
                } else {
                    config.output.format
                },
            );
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
            let mut bms = daemon::connect_context(&device, timeout, delay, retries).await?;
            macro_rules! print_info {
                ($label:expr, $value:expr) => {{
                    println!("{}: {:?}", $label, $value?);
                }};
            }

            match command {
                commandline::Commands::Status => {
                    print_info!(
                        "Status",
                        bms.get_status().await.context("Cannot get status")
                    );
                }
                commandline::Commands::Soc => {
                    print_info!("SOC", bms.get_soc().await.context("Cannot get SOC"));
                }
                commandline::Commands::VoltageRange => print_info!(
                    "Voltage range",
                    bms.get_cell_voltage_range()
                        .await
                        .context("Cannot get voltage range")
                ),
                commandline::Commands::TemperatureRange => print_info!(
                    "Temperature range",
                    bms.get_temperature_range()
                        .await
                        .context("Cannot get temperature range")
                ),
                commandline::Commands::Mosfet => print_info!(
                    "Mosfet",
                    bms.get_mosfet_status()
                        .await
                        .context("Cannot get mosfet status")
                ),
                commandline::Commands::CellVoltages => {
                    bms.get_status().await.context("Cannot get status")?;
                    print_info!(
                        "Cell Voltages",
                        bms.get_cell_voltages()
                            .await
                            .context("Cannot get cell voltages")
                    );
                }
                commandline::Commands::CellTemperatures => {
                    bms.get_status().await.context("Cannot get status")?;
                    print_info!(
                        "Cell temperatures",
                        bms.get_cell_temperatures()
                            .await
                            .context("Cannot get cell temperatures")
                    );
                }
                commandline::Commands::Balancing => {
                    bms.get_status().await.context("Cannot get status")?;
                    print_info!(
                        "Balancing status",
                        bms.get_balancing_status()
                            .await
                            .context("Cannot get balancing stats")
                    );
                }
                commandline::Commands::Errors => {
                    print_info!(
                        "Errors",
                        bms.get_errors().await.context("Cannot get errors")
                    );
                }
                commandline::Commands::RatedCapacity => print_info!(
                    "Rated capacity",
                    bms.get_rated_capacity()
                        .await
                        .context("Cannot get rated capacity")
                ),
                commandline::Commands::BatteryInfo => print_info!(
                    "Battery info",
                    bms.get_battery_info()
                        .await
                        .context("Cannot get battery info")
                ),
                commandline::Commands::BatteryCode => print_info!(
                    "Battery code",
                    bms.get_battery_code()
                        .await
                        .context("Cannot get battery code")
                ),
                commandline::Commands::BatteryStat => print_info!(
                    "Battery stat",
                    bms.get_battery_stat()
                        .await
                        .context("Cannot get battery stat")
                ),
                commandline::Commands::BmsConfig => print_info!(
                    "BMS config",
                    bms.get_bms_config().await.context("Cannot get BMS config")
                ),
                commandline::Commands::Rtc => {
                    print_info!("RTC", bms.get_rtc().await.context("Cannot get RTC"));
                }
                commandline::Commands::SoftwareVersion => print_info!(
                    "Software version",
                    bms.get_software_version()
                        .await
                        .context("Cannot get software version")
                ),
                commandline::Commands::HardwareVersion => print_info!(
                    "Hardware version",
                    bms.get_hardware_version()
                        .await
                        .context("Cannot get hardware version")
                ),
                commandline::Commands::All => {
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
                commandline::Commands::SetSoc { soc_percent } => {
                    if !(0.0..=100.0).contains(&soc_percent) {
                        let clamped = soc_percent.clamp(0.0, 100.0);
                        eprintln!(
                            "Warning: Input SOC {:.1}% is out of range [0.0 - 100.0]%. Falling back to {:.1}%.",
                            soc_percent, clamped
                        );
                    }
                    bms.set_soc(soc_percent).await.context("Cannot set SOC")?;
                }
                commandline::Commands::SetChargeMosfet { enable, force } => {
                    if !enable
                        && !force
                        && !device_daemon_core::prompt::confirm_yes_no(
                            "Warning: Disabling the charge MOSFET will prevent the battery from charging. Pass --force to skip confirmation. Continue? [y/N] ",
                            None,
                        )
                        .await?
                    {
                        eprintln!("Operation cancelled.");
                        return Ok(());
                    }
                    bms.set_charge_mosfet(enable)
                        .await
                        .context("Cannot set charge mosfet")?;
                }
                commandline::Commands::SetDischargeMosfet { enable, force } => {
                    if !enable
                        && !force
                        && !device_daemon_core::prompt::confirm_yes_no(
                            "Warning: Disabling the discharge MOSFET will cut power output from the battery! Pass --force to skip confirmation. Continue? [y/N] ",
                            None,
                        )
                        .await?
                    {
                        eprintln!("Operation cancelled.");
                        return Ok(());
                    }
                    bms.set_discharge_mosfet(enable)
                        .await
                        .context("Cannot set discharge mosfet")?;
                }
                commandline::Commands::Reset { force } => {
                    if !force
                        && !device_daemon_core::prompt::confirm_yes_no(
                            "CRITICAL WARNING: Resetting the BMS to factory defaults may alter essential operating parameters! Pass --force to skip confirmation. Are you sure you want to proceed? [y/N] ",
                            None,
                        )
                        .await?
                    {
                        eprintln!("Operation cancelled.");
                        return Ok(());
                    }
                    bms.reset().await?;
                }
                commandline::Commands::Daemon { .. } => unreachable!(),
            }
        }
    }

    Ok(())
}
