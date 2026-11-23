# Setup on Windows 11

This guide sets up the Rust toolchain and `probe-rs` needed to build, flash, and
view logs from this ESP32-C3 project. The exact development-board model is not
yet identified; the instructions target the ESP32-C3's built-in USB JTAG
interface used by this project.

## 1. Install prerequisites

1. Install the [Visual Studio 2022 Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with the **Desktop development with C++** workload and a Windows SDK. These
provide the native MSVC linker used by Rust on Windows. The full Visual Studio
IDE is not needed.
2. Install **Rust** with the official [rustup installer](https://rustup.rs/),
using the standard Windows MSVC installation.
3. Install **probe-rs** from PowerShell using the official installer:

   ```powershell
   irm https://github.com/probe-rs/probe-rs/releases/latest/download/probe-rs-tools-installer.ps1 | iex
   ```

4. Close and reopen PowerShell (or Windows Terminal) so updated PATH settings
are picked up.

This repository's `rust-toolchain.toml` selects stable Rust and installs the
`rust-src` component and `riscv32imc-unknown-none-elf` target automatically
when Cargo first enters the project directory. No separate ESP-IDF installation
is required.

## 2. Connect and check the board

Connect the board's **USB-C port** directly to the computer with a data-capable
cable. Avoid hubs while troubleshooting.

From PowerShell, in the project directory, run:

```powershell
probe-rs list
```

A working setup should list an Espressif/ESP JTAG probe. If it does not, try a
different data-capable cable and USB port, then check Windows Device Manager
for an unrecognized device. Built-in ESP USB-JTAG normally needs no separate
Windows driver. Do not install a replacement USB driver as a first step. If the
probe is listed but cannot be opened, consult the official
[probe-rs ESP32 setup and troubleshooting guide](https://probe.rs/docs/getting-started/probe-setup/).

## 3. Build, flash, and view logs

In PowerShell, change to the project root (the directory containing
`Cargo.toml`) and run:

```powershell
cargo run
```

This compiles the firmware, flashes it using the `probe-rs run` runner
configured by `.cargo/config.toml`, starts it, and streams RTT diagnostics in
the same terminal. The board must remain connected while the command is
running. To compile without flashing, run `cargo build`.

Choose a mode at build time by enabling exactly one feature:

```powershell
cargo run --features mode_stable
cargo run --features mode_seeded
cargo run --features mode_random
```

No feature is also valid and defaults to Stable. For more detail, see
[Mode selection in the README](../../README.md#select-a-mode).

## Troubleshooting

- **`cargo`, `rustup`, or `probe-rs` is not recognized:** reopen the terminal;
  if that does not help, check that the installer added its binary directory to
  PATH, then sign out and back in.
- **No probe is listed:** try another USB cable/port and verify the board is
  powered. Check Windows Device Manager for an unrecognized USB device.
- **The probe is listed but access fails:** check the official probe-rs setup
  guide before changing drivers. Installing WinUSB with a tool such as Zadig
  can replace a device's existing driver and may affect other vendor tools.
- **Flashing starts but the firmware does not run:** check the terminal output,
  reconnect the board, and retry. For board-specific BOOT/RESET recovery steps,
  consult the board's documentation once its model is known.
- **No RTT log output:** ensure `cargo run` is still running and check for an
  error earlier in its output. The project defaults to `DEFMT_LOG=info`; to
  request more detail, run `$env:DEFMT_LOG = "debug"` followed by
  `cargo run`. To restore the default for the current PowerShell session, run
  `$env:DEFMT_LOG = $null`.
