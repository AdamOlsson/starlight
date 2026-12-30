# starlight

UWB ranging and positioning for an ArduPilot drone using ESP32-WROOM +
DW1000 boards.

The current bench milestone is a two-board ranging prototype: one `base_station`
and one `mobile_node` exchange IEEE 802.15.4 frames carrying an asymmetric
DS-TWR exchange, and the `mobile_node` prints distance measurements over
serial. The positioning direction is now downlink TDoA with wirelessly
synchronized base stations and passive mobile nodes (ADR 0003); DS-TWR remains
the bench calibration and ground-truth mode. See `docs/next-steps.md`.

## Layout

- `crates/ranging` — pure `no_std` protocol: frames, DS-TWR math, timestamps,
  exchange state machines.
- `crates/dw1000` — MCU-independent DW1000 driver over `embedded-hal` SPI and
  delay traits; tested with fake SPI.
- `crates/sim` — host-only discrete-event two-node simulator over the pure
  crates.
- `crates/firmware` — ESP32 firmware using esp-hal, Embassy, and esp-rtos.
- `docker/Dockerfile` — Holosmith image recipe with Rust, the esp-rs Xtensa
  toolchain, espflash, and vendored Cargo dependencies.

## Build and test

The project image contains the Rust toolchain, the esp-rs Xtensa toolchain, and
vendored Cargo dependencies, so builds run offline inside a session. See
`docs/next-steps.md` for the positioning roadmap and `docs/deferred-work.md`
for blocked work.

Host checks:

```sh
cargo test
cargo run -p sim -- --distance-mm 2500 --sequences 5
./scripts/verify.sh   # host tests + simulator + both firmware builds
```

Firmware build (after `. /usr/local/bin/export-esp.sh`; `.cargo/config.toml`
selects `build-std=core` and the ESP32 linker script):

```sh
cargo +esp build -p firmware --release --target xtensa-esp32-none-elf \
  --features device-mobile-node
cargo +esp build -p firmware --release --target xtensa-esp32-none-elf \
  --features device-base-station
```

Flash from a host or session with USB access using the role-specific script
(the image does not currently embed an ESP-IDF app descriptor, so the script
passes `--ignore-app-descriptor`):

```sh
./scripts/flash.sh mobile_node   # /dev/ttyUSB0
./scripts/flash.sh base_station  # /dev/ttyUSB1
```

The script builds the selected firmware feature and flashes it. Pass a second
argument to use a different serial port. When run on the host, it starts a
throwaway container from the local starlight image, mounts the checkout at
`/work`, and passes the selected serial device into the container.

## Serial output and calibration

The `mobile_node` prints one line per successful measurement with raw and
antenna-delay-corrected distances. The `base_station` runs silently once
initialized. Both use one IEEE 802.15.4 PAN (`0xF00D`), 16-bit short
addresses (`base_station` = `0x0001`, `mobile_node` = `0x0002`), and the radio
profile in `crates/firmware/src/board.rs` (channel 5, 64 MHz PRF, 6.8 Mbps,
preamble 128, PAC 8).

The DW1000 TX and RX antenna-delay registers use the typical hardware value
`0x4000` (16384). The configured `antenna_delay` in `board.rs` is the residual
software correction in DW1000 time units (about 4.69 mm per unit). To calibrate,
place the boards at a known distance, run with antenna delay `0`, compare the
reported corrected distance with the known distance, and adjust the configured
antenna-delay constant until the mean error is minimized. Raw distance remains
visible for comparison.

## Documentation

- `GLOSSARY.md` — canonical project terms.
- `docs/adr/` — recorded design decisions.
- `docs/calibration.md` — step-by-step antenna-delay calibration procedure.
- `docs/next-steps.md` — ordered plan for downlink TDoA and wireless sync.
- `docs/deferred-work.md` — work blocked on missing dependencies or hardware.
