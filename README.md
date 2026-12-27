[![CI](https://github.com/acpiccolo/Daly-BMS/actions/workflows/check.yml/badge.svg)](https://github.com/acpiccolo/Daly-BMS/actions/workflows/check.yml)
[![dependency status](https://deps.rs/repo/github/acpiccolo/Daly-BMS/status.svg)](https://deps.rs/repo/github/acpiccolo/Daly-BMS)
[![CI](https://img.shields.io/badge/License-MIT-blue.svg)](https://github.com/acpiccolo/Daly-BMS/blob/main/LICENSE-MIT)
[![CI](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/acpiccolo/Daly-BMS/blob/main/LICENSE-APACHE)
[![CI](https://img.shields.io/badge/Conventional%20Commits-1.0.0-yellow.svg)](https://conventionalcommits.org)

# Daly BMS
This RUST project can read and write a Daly BMS module from the command line.

## Table of Contents
- [Technical Documentation](#technical-documentation)
- [Installation & Compilation](#installation--compilation)
- [Getting started](#getting-started)
- [Command-Line Usage](#command-line-usage)
- [Daemon Mode](#daemon-mode)
- [Library Usage](#library-usage)
- [Cargo Features](#cargo-features)
- [License](#license)

## Technical Documentation
For those interested in the low-level communication details, the Daly BMS UART/RS485 communication protocol specification (version 1.2) is available in the repository at `docs/Daly UART_485 Communications Protocol V1.2.pdf`.

## Installation & Compilation

### Prerequisites
Ensure you have the following dependencies installed before proceeding:
- **Rust and Cargo**: Install via [rustup](https://rustup.rs/)
- **Git**: To clone the repository
- **C compiler and linker**

### **Building from Source**
1. **Clone the repository**:
   ```sh
   git clone https://github.com/acpiccolo/Daly-BMS.git
   cd Daly-BMS
   ```
2. **Compile the project**:
   ```sh
   cargo build --release
   ```
   The compiled binary will be available at:
   ```sh
   target/release/dalybms
   ```
3. **(Optional) Install the binary system-wide**:
   ```sh
   cargo install --path .
   ```
   This installs `dalybms` to `$HOME/.cargo/bin`, making it accessible from anywhere.

## Getting started

The `dalybms` command-line tool allows you to interact with your Daly BMS from the terminal.

### Basic Help

To see all available commands and options:
```bash
dalybms --help
```

To get help for a specific subcommand, for example `set-soc`:
```bash
dalybms set-soc --help
```

## Command-Line Usage

Here are some examples of how to use the `dalybms` tool. Replace `/dev/ttyUSB0` with the actual serial port your BMS is connected to, if different.

**1. Fetching Basic Information**

*   Get State of Charge (SOC), total voltage, and current:
    ```bash
    dalybms --device /dev/ttyUSB0 soc
    ```
    (Output will be similar to: `SOC: Soc { total_voltage: 53.6, current: -0.0, soc_percent: 87.5 }`)

*   Get general status information (number of cells, temperature sensors, charger/load status, cycles):
    ```bash
    dalybms status
    ```
    (Assumes default device or you can specify `--device`)

*   Get MOSFET status (mode, charging/discharging MOSFET state, BMS cycles, capacity):
    ```bash
    dalybms mosfet
    ```

*   Get cell voltage range (highest/lowest cell voltage and which cell):
    ```bash
    dalybms voltage-range
    ```

*   Get temperature range (highest/lowest temperature and which sensor):
    ```bash
    dalybms temperature-range
    ```

*   Get current error codes:
    ```bash
    dalybms errors
    ```
    (Output will be like: `Errors: []` if no errors, or show a list of active errors)

**2. Fetching Detailed Information**

*Important*: For commands like `cell-voltages`, `cell-temperatures`, and `balancing`, the BMS needs to know the number of cells/sensors. The `dalybms` tool automatically calls `status` first if you haven't, but it's good practice to be aware of this.

*   Get individual cell voltages:
    ```bash
    dalybms cell-voltages
    ```

*   Get individual cell/temperature sensor readings:
    ```bash
    dalybms cell-temperatures
    ```

*   Get cell balancing status (shows which cells are currently being balanced):
    ```bash
    dalybms balancing
    ```

**3. Setting Values and Controlling MOSFETs**

*   Set the State of Charge (SOC) to 80.5%:
    ```bash
    dalybms set-soc 80.5
    ```

*   Enable the discharge MOSFET:
    ```bash
    dalybms set-discharge-mosfet --enable
    ```

*   Disable the discharge MOSFET:
    ```bash
    dalybms set-discharge-mosfet
    ```

*   Enable the charge MOSFET:
    ```bash
    dalybms set-charge-mosfet --enable
    ```

*   Disable the charge MOSFET:
    ```bash
    dalybms set-charge-mosfet 
    ```

**4. Fetching All Information**

*   Get all available information from the BMS (runs most of the read commands sequentially):
    ```bash
    dalybms all
    ```
    (This is very useful for a quick overview.)

**5. Specifying Connection Parameters**

*   Use a different serial device:
    ```bash
    dalybms --device /dev/ttyACM0 status
    ```

*   Change the communication timeout (default 1 second, e.g., to 2 seconds):
    ```bash
    dalybms --timeout 2s soc
    ```

*   Change the delay between commands (e.g., to 100 milliseconds):
    ```bash
    dalybms --delay 100ms all
    ```
    (Useful if you experience communication issues with the default delay.)

*   Set the number of retries for a failed command:
    ```bash
    dalybms --retries 5 soc
    ```

**6. Resetting the BMS**

*   Reset the BMS to factory defaults (Use with extreme caution!):
    ```bash
    dalybms reset
    ```

These examples should help you get started with using the `dalybms` command-line tool. Always refer to `dalybms --help` and `dalybms <subcommand> --help` for the most up-to-date options and parameters.

## Daemon Mode

The `dalybms` tool includes a daemon mode for continuous monitoring and data export, useful for logging BMS data over time or integrating with monitoring systems like Home Assistant via MQTT.

### Overview

Daemon mode runs persistently, fetching specified metrics from the BMS at regular intervals and outputting them to the console or an MQTT broker.

The CLI uses Tokio async I/O for serial communication and MQTT. MQTT uses the pure-Rust `rumqttc-v4-next` client with Rustls TLS support; the library's separate synchronous serial client remains optional.

### Command-Line Usage

The basic command to start daemon mode is:
```bash
dalybms daemon [OPTIONS]
```

**Daemon Options:**

*   `--output-mode <MODE>`: Selects `console` or `mqtt` output; defaults to `config.yml`.
*   `--poll-interval <DURATION>`: Sets how often to fetch and report data. This is a duration string like "5s", "1m", "2h30m".
    *   Default: "5s" (5 seconds).
*   `--metrics <METRICS>`: A comma-separated list of specific metrics to collect.
    *   Available metrics: `status`, `soc`, `mosfet`, `voltage-range`, `temperature-range`, `cell-voltages`, `cell-temperatures`, `balancing`, `errors`, `rated-capacity`, `battery-info`, `battery-code`, `battery-stat`, `bms-config`, `rtc`, `software-version`, `hardware-version`, `all`.
    *   If `all` is included, all available metrics will be fetched.
    *   Default: "status,soc".

### Daemon Mode Examples

1.  **Console Output:** Fetch SOC and general status every 30 seconds and print to console.
    ```bash
    dalybms daemon --poll-interval 30s --metrics soc,status --output-mode console
    ```

2.  **MQTT Output:** Fetch all available metrics every 5 minutes and publish to an MQTT broker.
    ```bash
    dalybms daemon --poll-interval 5m --metrics all --output-mode mqtt
    ```

Use `--format json` or `--format individual` to select JSON or individual
values. Console individual mode prints one metric/value per line; MQTT
individual mode publishes leaves under `<topic>/<metric>/<field>` (or
`<topic>/<metric>` for a scalar metric), retained at the configured telemetry
QoS.

### Configuration

Configuration is provided by the tracked [`config.yml`](./config.yml). The file
contains `connection`, `daemon`, `output`, and `mqtt` sections. Invalid
configuration is reported as an error. TLS uses Rustls, and the daemon keeps
running if the broker is unavailable.

The shared MQTT settings are `host` (`localhost`), `port` (`1883`), `tls`
(`false`), optional `username` and `password`, `topic` (`dalybms`), `client_id`
(`dalybms`), `qos` (`0`, `1`, or `2`; default `0`), and `keep_alive` (`30s`).
Environment overrides are `MQTT_HOST`, `MQTT_PORT`, `MQTT_TLS`, `MQTT_USERNAME`,
`MQTT_PASSWORD`, `MQTT_TOPIC`, `MQTT_CLIENT_ID`, `MQTT_QOS`, `MQTT_KEEP_ALIVE`,
`MQTT_KEEP_ALIVE_SECS`, and `MQTT_ALLOW_CONTROL`.

All five device daemons use the same retained MQTT availability topics. When
JSON format is selected, they publish the shared retained state envelope:

- `<topic>/availability`: daemon status `online`/`offline`, retained at QoS 1;
  `offline` is also the MQTT Last Will.
- `<topic>/device/availability`: device status `online`/`offline`/`unknown`,
  retained at QoS 1.
- `<topic>/state`: retained at the configured telemetry QoS, with a JSON
  envelope containing `device`, `timestamp_unix_ms`, and `values`.

Example envelope shape (`values` contains device-specific readings):

```json
{
  "device": "daly_bms",
  "timestamp_unix_ms": 1730000000000,
  "values": {}
}
```

The Daly `values` object contains the selected metrics. JSON mode publishes it
to `<topic>/state`; individual mode publishes each selected metric/value on its
own topic. Device status may be stale while daemon availability is `offline`.
Hardware reconnection uses exponential backoff capped at 30 seconds.

#### Device-Specific MQTT Behavior

Remote commands are disabled by default. Set `allow_control: true` (or
`MQTT_ALLOW_CONTROL=true`) to subscribe to `<topic>/set/#`. Supported commands
are `set/poll` (`now`), `set/interval` (1 second to 1 hour), `set/soc` (0 to 100),
and `set/charge_mosfet` or `set/discharge_mosfet` (`true`/`false`). Retained
commands are ignored and results are published as JSON to `<topic>/result`.
No reset command is exposed. Use broker authentication and ACLs to restrict
access; enabling control allows remote changes to BMS operation.

## Library Usage

This crate can also be used as a library (`dalybms_lib`) to interact with Daly BMS programmatically from your own Rust projects.

### Adding as a Dependency

To use `dalybms_lib`, add it to your `Cargo.toml`. Replace `"x.y.z"` with the desired version of `dalybms_lib`:

```toml
[dependencies]
# For the synchronous client:
dalybms_lib = { version = "x.y.z", features = ["serialport"] }

# For the asynchronous client:
# dalybms_lib = { version = "x.y.z", features = ["tokio-serial-async"] }
```

You need to specify which client(s) you intend to use via feature flags:
- `serialport`: For the synchronous client.
- `tokio-serial-async`: For the asynchronous Tokio-based client.

You can enable both if needed: `features = ["serialport", "tokio-serial-async"]`

### Synchronous Client Example

The synchronous client uses the `serialport` crate.

**Feature flag required**: `serialport`

```rust
use dalybms_lib::serialport::DalyBMS;
use std::time::Duration;

fn main() {
    match DalyBMS::new("/dev/ttyUSB0") { // Replace with your serial port
        Ok(mut bms) => {
            bms.set_timeout(Duration::from_millis(500)).unwrap_or_else(|e| {
                eprintln!("Error setting timeout: {:?}", e);
            });

            match bms.get_soc() {
                Ok(soc) => {
                    println!("SOC: {:.1}%, Voltage: {:.1}V, Current: {:.1}A",
                             soc.soc_percent, soc.total_voltage, soc.current);
                }
                Err(e) => {
                    eprintln!("Error getting SOC: {:?}", e);
                }
            }
        }
        Err(e) => {
            eprintln!("Failed to connect to BMS: {:?}", e);
        }
    }
}
```

### Asynchronous Client Example

The asynchronous client uses `tokio` and `tokio-serial`.

**Feature flag required**: `tokio-serial-async`

```rust
use dalybms_lib::tokio_serial_async::DalyBMS;
use std::time::Duration;

#[tokio::main]
async fn main() {
    match DalyBMS::new("/dev/ttyUSB0") { // Replace with your serial port
        Ok(mut bms) => {
            bms.set_timeout(Duration::from_millis(500)).unwrap_or_else(|e| {
                 // In async, set_timeout is sync, so direct error handling is fine
                eprintln!("Error setting timeout: {:?}", e);
            });

            match bms.get_soc().await {
                Ok(soc) => {
                    println!("SOC: {:.1}%, Voltage: {:.1}V, Current: {:.1}A",
                             soc.soc_percent, soc.total_voltage, soc.current);
                }
                Err(e) => {
                    eprintln!("Error getting SOC: {:?}", e);
                }
            }
        }
        Err(e) => {
            eprintln!("Failed to connect to BMS: {:?}", e);
        }
    }
}
```

## Cargo Features

This crate (`dalybms_lib`) uses a feature-based system to manage optional dependencies and client implementations. This allows users to compile only the parts they need.

- **`default`**: Enables `bin-dependencies`, which builds the asynchronous `dalybms` command-line tool.

### Client Features
- **`serialport`**: Enables the **synchronous** client using the `serialport` crate.
- **`tokio-serial-async`**: Enables the **asynchronous** client using `tokio` and `tokio-serial`.

### Utility Features
- **`serde`**: Enables `serde` support for serializing/deserializing data structures.
- **`bin-dependencies`**: Enables the async serial client and all dependencies required by the binary.

## License
Licensed under either of

 * Apache License, Version 2.0, ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.
