# Heart

An ESP32-C3 firmware project that simulates a changing heart signal and checks
an external pacemaker's electrical impulses against it. The firmware generates
heart beats, occasionally expects the pacemaker to provide a beat, and reports
failure when an impulse is missing, mistimed, too long, or has the wrong
amplitude. See the [specification](docs/spec.md) for the exact definitions and
limits.

## Hardware

The firmware targets an ESP32-C3. The current pin assignments in `src/bin/main.rs`
are:

| ESP32-C3 pin | Use |
| --- | --- |
| GPIO2 | Pacemaker signal input (ADC) |
| GPIO3 | Simulated heart signal output (PWM) |
| GPIO5 | OLED display I2C SCL |
| GPIO6 | OLED display I2C SDA |
| GPIO10 | Addressable LED data |

Check your board and circuit wiring before connecting signals. In particular,
keep all input voltages within the ESP32-C3's allowed range and use the
appropriate signal conditioning for your pacemaker output.

## Build And Flash

Install the Rust toolchain and `probe-rs`. The checked-in `rust-toolchain.toml`
selects stable Rust, the `rust-src` component, and the
`riscv32imc-unknown-none-elf` target. A compatible ESP32-C3 debug connection
must be attached for flashing.

Platform-specific setup steps:

- [Windows 11](docs/setup/windows-11.md)
- [macOS](docs/setup/macos.md)
- [Ubuntu](docs/setup/ubuntu.md)

From the project directory, compile and flash the default build with:

```sh
cargo run
```

The `.cargo/config.toml` file sets the target and configures `probe-rs run` as
Cargo's runner, so `cargo run` builds the firmware, flashes it, starts it, and
streams RTT diagnostics to the terminal. To compile without flashing, use
`cargo build`.

### Select A Mode

Modes are selected at compile time. The default, with no feature enabled, is
`Stable`. Choose at most one mode feature:

```sh
cargo run --features mode_stable
cargo run --features mode_seeded
cargo run --features mode_random
```

Each command builds and flashes that mode. `Stable` produces a fixed 72 BPM
signal. `Seeded` cycles through Rest, Sleep, Rest, and Exercise. `Random` picks
Rest, Sleep, or Exercise using the ESP32-C3 hardware random-number generator.
The seeded and random modes start with 10 initial beats before entering their
states. To compile one without flashing, replace `cargo run` with `cargo build`.

### Develop Without A Pacemaker

To generate heartbeat output without a pacemaker connected, flash the opt-in
mock build:

```sh
cargo run --features mock-pacemaker,mode_stable
```

The mock ignores GPIO2 and supplies a pacemaker pulse only when the selected
heart mode expects a dropped beat. The generated heartbeat output and update
events continue through the normal firmware path. Do not use this feature to
test real pacemaker input or wiring.

## Run And Diagnostics

Connect the pacemaker output to GPIO2 and observe the simulated heart output on
GPIO3. The OLED displays the signal history and current measurements; the
firmware stops the simulation when it detects a failure.

The device also starts a Wi-Fi access point:

- SSID: `❤️`
- Password: `heart <3`
- Device address: `192.168.0.1`

The password can be overridden at firmware build time with the `WIFI_PASSWORD`
environment variable. Open `http://192.168.0.1/` while connected to the access
point to view the dashboard. The page polls `/api/status` for the latest
simulator state, beat-update count, requested 8-bit output level, output
decision, and schedule offset. The endpoint is a current snapshot, not a
retained run history; the schedule offset is time remaining until the
scheduled beat when the sample was published. `/api/events` returns the latest
selective simulation events as JSON: expected pacemaker dropouts, accepted
pacemaker impulses, and shutdowns. Ordinary beats are omitted. The device
retains up to 16 events in RAM and the dashboard displays up to the latest 8,
with retained and evicted counts. Pacemaker `delay_ms` is measured from the
start of the corresponding dropout case to impulse detection. Amplitudes are
shown in volts. An `OldAge` event is an unexpected cardiac model anomaly for
debugging, not a successful completion.

For live firmware logs, use `cargo run` while the board is connected to the
debug probe. The default log level is `info`; enable debug logs with:

```sh
DEFMT_LOG=debug cargo run
```

Debug output can be verbose. The build prints diagnostic messages such as the
simulation's final failure reason to the RTT terminal.