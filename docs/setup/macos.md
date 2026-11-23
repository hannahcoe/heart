# Setup on macOS

This guide sets up the Rust toolchain and `probe-rs` needed to build, flash, and
view logs from this ESP32-C3 project. It applies to current supported macOS
versions on both Apple Silicon and Intel Macs. The exact development-board
model is not yet identified; these steps target the ESP32-C3's built-in USB
JTAG interface used by this project.

## 1. Install prerequisites

Install Apple's **Xcode Command Line Tools**, which provide the host linker
needed by Rust:

```sh
xcode-select --install
```

Then install **Rust** with the official [rustup installer](https://rustup.rs/):

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Follow the installer prompts, then open a new Terminal window (or follow the
installer's instructions to update the current shell). Install **probe-rs**
with its official installer:

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/probe-rs/probe-rs/releases/latest/download/probe-rs-tools-installer.sh | sh
```

Open a new Terminal window so the installed commands are on PATH.

This repository's `rust-toolchain.toml` selects stable Rust and installs the
`rust-src` component and `riscv32imc-unknown-none-elf` target automatically
when Cargo first enters the project directory. No separate ESP-IDF installation
or USB driver is normally required for the built-in ESP USB-JTAG interface.

## 2. Connect and check the board

Connect the board's **USB-C port** directly to the Mac with a data-capable
cable. Avoid hubs while troubleshooting.

In Terminal, from any directory, check that `probe-rs` can see the probe:

```sh
probe-rs list
```

A working setup should list an Espressif/ESP JTAG probe. If it does not, try a
different data-capable cable and USB port, then check whether the device
appears in System Information under USB. Built-in ESP USB-JTAG normally needs no
extra macOS driver. See the official
[probe-rs ESP32 setup and troubleshooting guide](https://probe.rs/docs/getting-started/probe-setup/)
if the probe is still unavailable.

## 3. Build, flash, and view logs

In Terminal, change to the project root (the directory containing
`Cargo.toml`) and run:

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

- **`cargo`, `rustup`, or `probe-rs` is not found:** open a new Terminal window
  and check that `~/.cargo/bin` is on PATH. The installers explain how to add
  it for the shell in use.
- **No probe is listed:** try another USB cable/port and verify the board is
  powered. Check System Information under USB to see whether it is detected.
- **The probe is listed but access fails:** check the official probe-rs setup
  guide and macOS security prompts before trying any driver changes.
- **Flashing starts but the firmware does not run:** check the terminal output,
  reconnect the board, and retry. For board-specific BOOT/RESET recovery steps,
  consult the board's documentation once its model is known.
- **No RTT log output:** ensure `cargo run` is still running and check for an
  error earlier in its output. The project defaults to `DEFMT_LOG=info`; to
  request more detail for one command, run `DEFMT_LOG=debug cargo run`.
