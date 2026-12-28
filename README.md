[![CI](https://github.com/acpiccolo/Daly-BMS/actions/workflows/check.yml/badge.svg)](https://github.com/acpiccolo/Daly-BMS/actions/workflows/check.yml)
[![dependency status](https://deps.rs/repo/github/acpiccolo/Daly-BMS/status.svg)](https://deps.rs/repo/github/acpiccolo/Daly-BMS)
[![CI](https://img.shields.io/badge/License-MIT-blue.svg)](https://github.com/acpiccolo/Daly-BMS/blob/main/LICENSE-MIT)
[![CI](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](https://github.com/acpiccolo/Daly-BMS/blob/main/LICENSE-APACHE)
[![CI](https://img.shields.io/badge/Conventional%20Commits-1.0.0-yellow.svg)](https://conventionalcommits.org)

# Daly BMS Library and Tool

This Rust project can read and write a Daly BMS module from the command line.

## Table of Contents
- [Hardware Requirements](#hardware-requirements)
- [Technical Documentation](#technical-documentation)
- [Technical Specifications](#technical-specifications)
- [Installation & Compilation](#installation--compilation)
- [Configuration](#configuration)
- [Command-Line Usage](#command-line-usage)
- [Operating-System Service](#operating-system-service)
- [Library Usage](#library-usage)
- [Cargo Features](#cargo-features)
- [License](#license)

## Hardware Requirements
To use this tool, you need:
- A **Daly BMS** with a UART/RS485 communication port.
- A **USB-to-RS485/UART adapter** (for example, a USB-to-RS485 dongle).

## Technical Documentation
For those interested in the low-level communication details, the Daly BMS UART/RS485 communication protocol specification (version 1.2) is available in the repository at `docs/Daly UART_485 Communications Protocol V1.2.pdf`.

## Technical Specifications
| Feature | Details |
|---|---|
| **Communication Protocol** | Daly BMS UART/RS485 protocol (version 1.2) |
| **Serial Framing** | 8N1 (8 data bits, no parity, 1 stop bit) |
| **Default Serial Device** | `/dev/ttyUSB0` (Linux), `COM1` (Windows) |
| **Default Timeout** | 1s |
| **Default Retries** | 3 |

## Installation & Compilation

### Prerequisites
Ensure you have the following dependencies installed before proceeding:
- **Rust and Cargo**: Install via [rustup](https://rustup.rs/)
- **Git**: To clone the repository
- **C compiler and linker**

### Building from Source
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

## Configuration

Configuration is provided by the tracked [`config.yml`](./config.yml) and contains
`connection`, `daemon`, `output`, and `mqtt` sections. Use `--config <PATH>` or
`-c <PATH>` to select another file. CLI options override values in the file.
Invalid configuration is reported as an error. TLS uses Rustls, and the daemon
keeps running if the broker is unavailable.

### config.yml Reference

| Section | Keys | Defaults |
|---|---|---|
| `connection` | `mode`, `timeout`, `delay`, `serial.device`, `serial.retries` | `mode: serial` (serial only), `timeout: 1s`, `delay: 15ms`, `/dev/ttyUSB0` (Linux) or `COM1` (Windows), `retries: 3` |
| `daemon` | `poll_interval`, `metrics` | `5s` (valid range: `1s..=24h`), `[status, soc]` |
| `output` | `mode`, `format` | `mode: console`, `format: json` |
| `mqtt` | `host`, `port`, `tls`, `username`, `password`, `topic`, `client_id`, `qos`, `keep_alive`, `allow_daemon_control`, `allow_control` | `localhost`, `1883`, `false`, none, `dalybms`, `dalybms`, `0`, `30s`, `false`, `false` |

Daly BMS uses a serial RS485/UART interface; TCP is not supported. `metrics`
must contain at least one entry; use `all` to fetch every available metric.
Configuration durations use human-readable units such as `timeout: 1s`,
`delay: 15ms`, and `poll_interval: 5s`.

### Environment Overrides

MQTT settings can be overridden with `MQTT_HOST`, `MQTT_PORT`, `MQTT_TLS`,
`MQTT_USERNAME`, `MQTT_PASSWORD`, `MQTT_TOPIC`, `MQTT_CLIENT_ID`, `MQTT_QOS`,
`MQTT_KEEP_ALIVE`, `MQTT_KEEP_ALIVE_SECS`, `MQTT_ALLOW_CONTROL`, and
`MQTT_ALLOW_DAEMON_CONTROL`. `MQTT_KEEP_ALIVE_SECS` remains a
backward-compatible seconds-only override. Services use the saved config file
and do not inherit the environment of the shell that installed them.

## Command-Line Usage

The `dalybms` command-line tool allows you to interact with your Daly BMS from
the terminal. It loads `config.yml` from the current directory by default.
Running `dalybms` without a command starts the daemon using the configured
serial device, output mode, and format. To see all available commands and
options, run `dalybms --help`. To get help for a specific subcommand, for
example `set-soc`:
```bash
dalybms serial set-soc --help
```

### Connection Methods

Daly BMS uses a serial port. Replace `/dev/ttyUSB0` with the actual serial port
your BMS is connected to:

```bash
dalybms serial --device /dev/ttyUSB0 soc
```

Global options:
- `--config <PATH>`: Path to the configuration file (default: `config.yml`).
- `--timeout <DURATION>`: Serial I/O timeout (default: `1s`; some BMS models start replying after about 300ms).
- `--delay <DURATION>`: Delay between commands (default: `15ms`; some USB-RS485 adapters need at least 10ms to switch direction).
- `--retries <N>`: Retries for failed commands (default: `3`).
- `--no-json`: Print console output as text.
- `-v`/`-vv`/`-vvv`: Increase log verbosity.

### Available Commands

**1. Fetching Basic Information**

*   Get State of Charge (SOC), total voltage, and current:
    ```bash
    dalybms serial --device /dev/ttyUSB0 soc
    ```
    (Output will be similar to: `SOC: Soc { total_voltage: 53.6, current: -0.0, soc_percent: 87.5 }`)

*   Get general status information (number of cells, temperature sensors, charger/load status, cycles):
    ```bash
    dalybms serial status
    ```

*   Get MOSFET status (mode, charging/discharging MOSFET state, BMS cycles, capacity):
    ```bash
    dalybms serial mosfet
    ```

*   Get cell voltage range (highest/lowest cell voltage and which cell):
    ```bash
    dalybms serial voltage-range
    ```

*   Get temperature range (highest/lowest temperature and which sensor):
    ```bash
    dalybms serial temperature-range
    ```

*   Get current error codes:
    ```bash
    dalybms serial errors
    ```

**2. Fetching Detailed Information**

*Important*: For commands like `cell-voltages`, `cell-temperatures`, and
`balancing`, the BMS needs to know the number of cells/sensors. The `dalybms`
tool automatically calls `status` first if you haven't.

*   Get individual cell voltages:
    ```bash
    dalybms serial cell-voltages
    ```

*   Get individual cell/temperature sensor readings:
    ```bash
    dalybms serial cell-temperatures
    ```

*   Get cell balancing status:
    ```bash
    dalybms serial balancing
    ```

*   Read rated capacity, battery info, battery code, battery statistics, BMS configuration, RTC, and software/hardware versions:
    ```bash
    dalybms serial rated-capacity
    dalybms serial battery-info
    dalybms serial battery-code
    dalybms serial battery-stat
    dalybms serial bms-config
    dalybms serial rtc
    dalybms serial software-version
    dalybms serial hardware-version
    ```

**3. Setting Values and Controlling MOSFETs**

*   Set the State of Charge (SOC) to 80.5%:
    ```bash
    dalybms serial set-soc 80.5
    ```

*   Enable the discharge MOSFET:
    ```bash
    dalybms serial set-discharge-mosfet --enable
    ```

*   Disable the discharge MOSFET (prompts for confirmation unless `--force` is given):
    ```bash
    dalybms serial set-discharge-mosfet
    ```

*   Enable the charge MOSFET:
    ```bash
    dalybms serial set-charge-mosfet --enable
    ```

*   Disable the charge MOSFET (prompts for confirmation unless `--force` is given):
    ```bash
    dalybms serial set-charge-mosfet
    ```

**4. Fetching All Information**

*   Get all available information from the BMS (runs most of the read commands sequentially):
    ```bash
    dalybms serial all
    ```

**5. Resetting the BMS**

*   Reset the BMS to factory defaults (use with extreme caution; prompts for confirmation unless `--force` is given):
    ```bash
    dalybms serial reset
    ```

**6. Specifying Connection Parameters**

*   Use a different serial device:
    ```bash
    dalybms serial --device /dev/ttyACM0 status
    ```
*   Change the communication timeout:
    ```bash
    dalybms --timeout 2s serial soc
    ```
*   Change the delay between commands:
    ```bash
    dalybms --delay 100ms serial all
    ```
*   Set the number of retries for a failed command:
    ```bash
    dalybms --retries 5 serial soc
    ```

### Scanning

Scanning is not applicable: Daly BMS over UART/RS485 does not expose a serial
address scan or discovery procedure, so `dalybms` provides no `scan` command.
Set the serial device path in `config.yml` or with `--device`.

### Daemon Mode and MQTT

Daemon mode runs persistently, fetching specified metrics from the BMS at
regular intervals and outputting them to the console or an MQTT broker. The
basic command is:

```bash
dalybms serial daemon [OPTIONS]
```

**Daemon Options:**

*   `--output-mode <MODE>`: Selects `console` or `mqtt` output; defaults to `config.yml`.
*   `--poll-interval <DURATION>`: Sets how often to fetch and report data (default: `5s`). A duration string like `5s`, `1m`, or `2h30m`.
*   `--metrics <METRICS>`: A comma-separated list of specific metrics to collect. Available metrics: `status`, `soc`, `mosfet`, `voltage-range`, `temperature-range`, `cell-voltages`, `cell-temperatures`, `balancing`, `errors`, `rated-capacity`, `battery-info`, `battery-code`, `battery-stat`, `bms-config`, `rtc`, `software-version`, `hardware-version`, `all`. Default: `status,soc`.
*   `--format <FORMAT>`: `json` or `individual`; defaults to `config.yml`.

Examples:
```bash
# Console output: fetch SOC and general status every 30 seconds
dalybms serial daemon --poll-interval 30s --metrics soc,status --output-mode console

# MQTT output: fetch all available metrics every 5 minutes
dalybms serial daemon --poll-interval 5m --metrics all --output-mode mqtt
```

Console individual mode prints one metric/value per line. Hardware reconnection
uses exponential backoff capped at 30 seconds.

#### MQTT Topic Contract

The daemon uses the shared MQTT topics:

- `<topic>/daemon_state`: daemon status `online`/`offline`, retained at QoS 1;
  `offline` is also the MQTT Last Will.
- `<topic>/device_state`: device status `online`/`offline`/`unknown`,
  retained at QoS 1.
- `<topic>/daemon_config/poll_interval_secs`: current effective poll interval
  in seconds, retained at QoS 1.
- `<topic>/telemetry`: retained JSON envelope when `format: json` is selected.
- `<topic>/telemetry/<metric>/<field>`: retained individual values when
  `format: individual` is selected (or `<topic>/telemetry/<metric>` for a
  scalar metric).
- `<topic>/command/daemon/`: daemon controls when `allow_daemon_control` is
  enabled.
- `<topic>/command/device/`: device controls when `allow_control` is enabled.
- `<topic>/command/result`: JSON command result.

The JSON envelope uses the shared `TelemetryEnvelope<T>` type and contains the
selected metrics in `values`:

```json
{
  "device": "daly_bms",
  "timestamp_unix_ms": 1730000000000,
  "values": {}
}
```

The public library exposes `DalyBmsSnapshot` for this payload and
`DalyBmsTelemetryEnvelope` for deserializing the complete MQTT envelope. Device
status may be stale while daemon availability is `offline`.

#### Device-Specific MQTT Behavior

Remote commands are disabled by default. Set `allow_control: true` (or
`MQTT_ALLOW_CONTROL=true`) to accept commands below `<topic>/command/device/`:

- `soc`: Set the State of Charge in percent (0 to 100).
- `charge_mosfet`: `true`/`false` (or `1`/`0`) enables or disables the charge MOSFET.
- `discharge_mosfet`: `true`/`false` (or `1`/`0`) enables or disables the discharge MOSFET.

Each command accepts a plain scalar payload or a JSON object with `value` and
optional `request_id`. Results are published to `<topic>/command/result`; plain
values receive `request_id: null`. Retained command messages are ignored. No
reset command is exposed over MQTT. Use broker authentication and ACLs to
restrict access; enabling control allows remote changes to BMS operation.

#### Daemon Control Commands

Daemon control is opt-in with `allow_daemon_control: true` (default: `false`).
When enabled, the daemon subscribes to `<topic>/command/daemon/#`:

- `<topic>/command/daemon/poll_interval_secs/set`: plain integer seconds or
  JSON `{"seconds": 30, "request_id": "poll-1"}`; valid values are 1 second
  through 24 hours.
- `<topic>/command/daemon/read_now`: an empty payload or JSON object such as
  `{"request_id": "read-1"}` requests an immediate read.

Read requests receive `accepted`, while interval changes receive `applied` on
`<topic>/command/result`. Retained command messages are ignored.

## Operating-System Service

The shared service manager supports `service install`, `uninstall`, `start`,
`stop`, `status`, and `list`. For example:

```sh
dalybms --config /etc/dalybms/config.yml service install --run-as dalybms
dalybms service status
```

Service scope defaults to `system`; system-wide installation requires an
explicit non-root account with `--run-as`. Use `--scope user` for a user
service. Installing a service uses the selected configuration file and its
directory as the service working directory. `dalybms` services launch the
command-line tool with `serial daemon --output-mode mqtt`. `service status`
without `--name` lists matching instances.

## Library Usage

This crate can also be used as a library (`dalybms_lib`) to interact with Daly BMS programmatically from your own Rust projects.

### Quick Start: Synchronous Client

You need to specify which client(s) you intend to use via feature flags:
- `serialport`: For the synchronous client.
- `tokio-serial-async`: For the asynchronous Tokio-based client.

You can enable both if needed: `features = ["serialport", "tokio-serial-async"]`.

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

### Quick Start: Asynchronous Client

**Feature flag required**: `tokio-serial-async`

```rust
use dalybms_lib::tokio_serial_async::DalyBMS;
use std::time::Duration;

#[tokio::main]
async fn main() {
    match DalyBMS::new("/dev/ttyUSB0") { // Replace with your serial port
        Ok(mut bms) => {
            bms.set_timeout(Duration::from_millis(500)).unwrap_or_else(|e| {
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

### High-Level Wrappers
- None; the synchronous and asynchronous clients expose the BMS operations directly.

### Utility Features
- **`serde`**: Enables `serde` support for serializing/deserializing data structures.
- **`telemetry`**: Exposes the public `telemetry` module with MQTT payload types without daemon dependencies.
- **`bin-dependencies`**: Enables the async serial client and all dependencies required by the binary.

## License
Licensed under either of

 * Apache License, Version 2.0, ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
 * MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.
