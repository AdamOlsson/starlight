# Deferred work

Work that could not be completed in the current environment. Each entry lists
the prerequisite and the next verification step. Remove an entry when it is
done.

## 1. Rebuilt image verification

**Blocked by**: no Docker daemon in this session, so the updated
`docker/Dockerfile` (pinned `espup`, sysroot vendoring for `build-std=core`)
has not been built as an image.

**Prerequisite**: merge the branch and rebuild the image on the host, then
start a new session from it:

```sh
holosmith image build starlight
```

**Next steps**:

1. Confirm `. /usr/local/bin/export-esp.sh` works and `rustup toolchain list`
   shows both `1.88.0` and `esp`.
2. Confirm `cargo +esp build -p firmware ...` resolves every workspace and
   sysroot dependency from `/usr/local/cargo-vendor` with
   `CARGO_NET_OFFLINE=true`; fix the Dockerfile's `cargo vendor` invocation if
   anything is missing.
3. Run `./scripts/verify.sh` and confirm both firmware feature builds succeed
   offline with no warnings.

**Verification**: `./scripts/verify.sh` passes in the new image, and disabling
either or both firmware device features still fails with the `compile_error!`
in `crates/firmware/src/main.rs`.

## 2. DW1000 hardware bring-up

**Blocked by**: `/dev/ttyUSB0` is bound into sessions as `esp32` (CP2102,
10c4:ea60), but the session user lacked access because the binding did not
specify `gid = "dialout"`; permissions take effect only after merge and in a
new session.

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
