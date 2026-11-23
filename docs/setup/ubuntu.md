# Setup on Ubuntu

This guide sets up the Rust toolchain and `probe-rs` needed to build, flash, and
view logs from this ESP32-C3 project. It is written for current Ubuntu releases;
other Linux distributions may use different package names and device-access
groups. The exact development-board model is not yet identified; these steps
target the ESP32-C3's built-in USB JTAG interface used by this project.

## 1. Install prerequisites

Open a terminal and install the common build tools:

```sh
sudo apt update
sudo apt install --yes build-essential curl
```

`curl` is used below to install `probe-rs`. Install Rust using the path for your
Ubuntu version:

### Ubuntu 24.04 and newer (APT)

Install `rustup` and select the stable toolchain:

```sh
sudo apt install --yes rustup
rustup default stable
```

### Ubuntu 23.10 and earlier (curl installer)

Install Rust with the official [rustup installer](https://rustup.rs/):

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Follow the installer prompts, then start a new terminal or load the Rust
environment into the current shell:

```sh
. "$HOME/.cargo/env"
```

Install **probe-rs** with its official installer:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/probe-rs/probe-rs/releases/latest/download/probe-rs-tools-installer.sh | sh
```

This repository's `rust-toolchain.toml` selects stable Rust and installs the
`rust-src` component and `riscv32imc-unknown-none-elf` target automatically
when Cargo first enters the project directory. No separate ESP-IDF installation
is required.

## 2. Allow access to the USB debug probe

Linux commonly restricts USB debug probes to root by default. Install the
official probe-rs udev rules directly with `curl`:

```sh
sudo curl --fail --location https://probe.rs/files/69-probe-rs.rules \
  --output /etc/udev/rules.d/69-probe-rs.rules
sudo udevadm control --reload-rules
sudo udevadm trigger
```

Unplug and reconnect the board after reloading the rules. Do not run `cargo run`
with `sudo`; configure device permissions instead. For further options, see the
[probe-rs Linux udev instructions](https://probe.rs/docs/getting-started/probe-setup/).

## 3. Connect and check the board

Connect the board's **USB-C port** directly to the computer with a data-capable
cable. Avoid hubs while troubleshooting.

Check that the debug probe is visible:

```sh
probe-rs list
```

A working setup should list an Espressif/ESP JTAG probe. If it does not, try a
different data-capable cable and USB port, verify that the board is powered,
and check whether a device appears in `lsusb`. For other Linux distributions,
follow the equivalent USB permissions/udev setup for that distribution.

## 4. Build, flash, and view logs

Change to the project root (the directory containing `Cargo.toml`) and run:

```sh
cargo run
```

This compiles the firmware, flashes it using the `probe-rs run` runner
configured by `.cargo/config.toml`, starts it, and streams RTT diagnostics in
the same terminal. The board must remain connected while the command is
running. To compile without flashing, run `cargo build`.

Choose a mode at build time by enabling exactly one feature:

```sh
cargo run --features mode_stable
cargo run --features mode_seeded
cargo run --features mode_random
```

No feature is also valid and defaults to Stable. For more detail, see
[Mode selection in the README](../../README.md#select-a-mode).

## Troubleshooting

- **`cargo`, `rustup`, or `probe-rs` is not found:** open a new terminal or
  source `~/.cargo/env`, then confirm `~/.cargo/bin` is on PATH.
- **No probe is listed:** try another USB cable/port and verify the board is
  powered. Check `lsusb` to see whether the ESP device is detected.
- **Permission denied or the probe cannot be opened:** re-check that the udev
  rules were installed and reloaded, reconnect the board, and log out/in if
  your distribution's rules require a group membership change. Avoid running
  Cargo as root.
- **Flashing starts but the firmware does not run:** check the terminal output,
  reconnect the board, and retry. For board-specific BOOT/RESET recovery steps,
  consult the board's documentation once its model is known.
- **No RTT log output:** ensure `cargo run` is still running and check for an
  error earlier in its output. The project defaults to `DEFMT_LOG=info`; to
  request more detail for one command, run `DEFMT_LOG=debug cargo run`.
