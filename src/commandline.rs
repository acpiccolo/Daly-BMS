use crate::config::DEFAULT_CONFIG_FILE;
use clap::{Parser, Subcommand};
use clap_verbosity_flag::{InfoLevel, Verbosity};
pub use device_daemon_core::service_cli::ServiceAction;
pub use device_daemon_core::{OutputFormat, OutputMode};
use fundu::{CustomDurationParser, CustomTimeUnit, Multiplier, TimeUnit::*};
use std::time::Duration;

static DURATION_PARSER: std::sync::LazyLock<CustomDurationParser<'static>> =
    std::sync::LazyLock::new(|| {
        CustomDurationParser::builder()
            .time_units(&[
                CustomTimeUnit::with_default(NanoSecond, &["ns", "nsec", "nanos"]),
                CustomTimeUnit::with_default(MicroSecond, &["us", "µs", "usec"]),
                CustomTimeUnit::with_default(MilliSecond, &["ms", "msec", "millis"]),
                CustomTimeUnit::with_default(Second, &["s", "sec", "secs", "second", "seconds"]),
                CustomTimeUnit::with_default(Minute, &["m", "min", "mins", "minute", "minutes"]),
                CustomTimeUnit::with_default(Hour, &["h", "hr", "hrs", "hour", "hours"]),
                CustomTimeUnit::with_default(Day, &["d", "day", "days"]),
                CustomTimeUnit::with_default(Week, &["w", "week", "weeks", "wk", "wks"]),
                CustomTimeUnit::new(
                    Second,
                    &["months", "month", "M"],
                    Some(Multiplier(2_630_016, 0)),
                ),
                CustomTimeUnit::new(
                    Second,
                    &["years", "year", "yr", "yrs", "y"],
                    Some(Multiplier(31_557_600, 0)),
                ),
            ])
            .allow_time_unit_delimiter()
            .parse_multiple(None)
            .build()
    });

pub fn parse_duration(s: &str) -> Result<Duration, String> {
    let parsed = DURATION_PARSER
        .parse(s)
        .map_err(|error| error.to_string())?;
    Duration::try_from(parsed).map_err(|error| error.to_string())
}

#[derive(Subcommand, Debug, Clone, PartialEq)]
pub enum CliCommands {
    /// Show general BMS status: cell count, temperature sensors, charger/load status, cycles
    Status,
    /// Show total voltage, current, and State of Charge (SOC)
    Soc,
    /// Show MOSFET status: mode, charge/discharge state, capacity, and BMS cycles
    Mosfet,
    /// Show highest/lowest cell voltage and corresponding cell number
    VoltageRange,
    /// Show highest/lowest temperature and corresponding sensor number
    TemperatureRange,
    /// Show individual cell voltages (requires BMS status to be fetched first or will fetch it)
    CellVoltages,
    /// Show individual temperature sensor readings (requires BMS status to be fetched first or will fetch it)
    CellTemperatures,
    /// Show cell balancing status (requires BMS status to be fetched first or will fetch it)
    Balancing,
    /// Show current BMS error codes
    Errors,
    /// Show rated (design) capacity and nominal cell voltage
    RatedCapacity,
    /// Show battery info: production date plus raw mode/type/auto-sleep bytes
    BatteryInfo,
    /// Show the battery code / serial string
    BatteryCode,
    /// Show lifetime accumulated charge/discharge Ah
    BatteryStat,
    /// Show BMS configuration: board number and cell / NTC counts
    BmsConfig,
    /// Show BMS real-time clock
    Rtc,
    /// Show BMS software / master version string
    SoftwareVersion,
    /// Show BMS hardware version string
    HardwareVersion,
    /// Show all available BMS information by running most read commands
    All,
    /// Set State of Charge (SOC) in percent
    SetSoc {
        /// The desired SOC value as a percentage (e.g., 75.5 for 75.5%)
        soc_percent: f32,
    },
    /// Enable or disable the discharge MOSFET
    SetDischargeMosfet {
        /// Enable the discharge MOSFET. If this flag is not present, it will be disabled.
        #[clap(long, short, action)]
        enable: bool,
        /// Force execution without interactive confirmation when disabling
        #[clap(long, action)]
        force: bool,
    },
    /// Enable or disable the charge MOSFET
    SetChargeMosfet {
        /// Enable the charge MOSFET. If this flag is not present, it will be disabled.
        #[clap(long, short, action)]
        enable: bool,
        /// Force execution without interactive confirmation when disabling
        #[clap(long, action)]
        force: bool,
    },
    /// Reset the BMS to factory settings (Use with caution!)
    Reset {
        /// Force execution without interactive confirmation
        #[clap(long, action)]
        force: bool,
    },
    /// Run in daemon mode, periodically fetching and outputting metrics
    Daemon {
        /// Console or MQTT output; defaults to config.yml.
        #[clap(long, value_enum)]
        output_mode: Option<OutputMode>,
        /// Polling interval for metrics (e.g., "5s", "1m"); defaults to config.yml.
        #[clap(long, short, value_parser = parse_duration)]
        poll_interval: Option<Duration>,
        /// Output as a JSON document or as individual values/topics; defaults to config.yml.
        #[clap(long, value_enum)]
        format: Option<OutputFormat>,
        /// Comma-separated list of metrics to fetch (e.g., status,soc,voltages,temperatures or all); defaults to config.yml.
        #[clap(long, short, use_value_delimiter = true)]
        metrics: Option<Vec<String>>,
    },
    /// Manage an operating-system service for this configuration.
    Service {
        #[command(subcommand)]
        action: ServiceAction,
    },
}

const fn about_text() -> &'static str {
    "daly bms command line tool"
}

#[derive(Parser, Debug)]
#[command(version, about=about_text(), long_about = None)]
pub struct CliArgs {
    /// Path to the combined YAML configuration file.
    #[arg(short, long, global = true, default_value = DEFAULT_CONFIG_FILE)]
    pub config: String,

    #[command(flatten)]
    pub verbose: Verbosity<InfoLevel>,

    /// Serial port device path; defaults to config.yml.
    #[arg(short, long)]
    pub device: Option<String>,

    #[command(subcommand)]
    pub command: CliCommands,

    // Some BMS (e.g. the Daly active balancer) start replying to a cell voltages request only after ~300ms
    /// Timeout for serial I/O operations; defaults to config.yml.
    #[arg(value_parser = parse_duration, long)]
    pub timeout: Option<Duration>,

    // Some USB - RS485 dongles requires at least 10ms to switch between TX and RX, so use a save delay between frames
    /// Delay between sending multiple commands to the BMS; defaults to config.yml.
    #[arg(value_parser = parse_duration, long)]
    pub delay: Option<Duration>,

    /// Number of retries for failed commands; defaults to config.yml.
    #[arg(long)]
    pub retries: Option<u8>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_human_duration_units_and_compounds() {
        assert_eq!(parse_duration("5sec").unwrap(), Duration::from_secs(5));
        assert_eq!(
            parse_duration("2s 500ms").unwrap(),
            Duration::from_millis(2500)
        );
        assert_eq!(parse_duration("2h30m").unwrap(), Duration::from_secs(9000));
        assert_eq!(
            parse_duration("1month").unwrap(),
            Duration::from_secs(2_630_016)
        );
        assert_eq!(
            parse_duration("1year").unwrap(),
            Duration::from_secs(31_557_600)
        );
    }

    #[test]
    fn service_status_defaults_to_system_scope_without_a_name() {
        use device_daemon_core::service_cli::ServiceScope;

        let args = CliArgs::try_parse_from(["dalybms", "service", "status"]).unwrap();
        let CliCommands::Service {
            action: ServiceAction::Status(options),
        } = args.command
        else {
            panic!("expected service status command");
        };
        assert_eq!(options.scope, ServiceScope::System);
        assert_eq!(options.name, None);
    }

    #[test]
    fn service_actions_and_scopes_map_to_core_types() {
        use device_daemon_core::service::{
            ServiceAction as CoreServiceAction, ServiceScope as CoreServiceScope,
        };
        use device_daemon_core::service_cli::{ServiceOptions, ServiceScope};

        let options = ServiceOptions {
            name: Some("dalybms".to_owned()),
            scope: ServiceScope::User,
            run_as: None,
        };
        let cli_action = ServiceAction::Install(options.clone());
        let (action, mapped_options) = cli_action.as_core_parts();
        assert_eq!(action, CoreServiceAction::Install);
        assert_eq!(mapped_options, &options);
        assert_eq!(ServiceScope::User.into_core_scope(), CoreServiceScope::User);
        assert_eq!(
            ServiceScope::System.into_core_scope(),
            CoreServiceScope::System
        );
    }
}
