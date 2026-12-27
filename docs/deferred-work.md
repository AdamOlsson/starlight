# Deferred work

Work that could not be completed in the current environment. Each entry lists
the prerequisite and the next verification step. Remove an entry when it is
done.

## 1. DW1000 hardware bring-up

**Blocked by**: no serial/USB devices in the session container and no physical
board access.

**Prerequisite**: flash the two boards from a host with USB access using the
commands in `README.md`; one board built with `device-mobile-node`, the other
with `device-base-station`.

**Next steps**:

1. Confirm the Makerfabs ESP32 UWB pin map in
   `crates/firmware/src/board.rs` against the actual board silkscreen or
   schematic (`SCK`, `MISO`, `MOSI`, `CS`, `IRQ`, `RST`).
2. Confirm the DW1000 device ID reads `0xDECA0130` and the radio profile
   (channel 5, 64 MHz PRF, 6.8 Mbps, preamble 128, PAC 8) configures without
   error.
3. Capture serial logs from both boards and verify a ranging exchange
   completes at short distance (e.g. 1 m).
4. If the register-level init sequence needs adjustment, fix it in
   `crates/dw1000` and add a mock-SPI test for the changed transaction.
5. Calibrate `antenna_delay` at known distances using the procedure in
   `README.md`, then update the board radio configs.

**Verification**: mobile node prints repeated successful range measurements;
base station prints corresponding exchange diagnostics; corrected distance
matches the measured distance within the agreed tolerance after calibration.
