# Deferred work

Work that could not be completed in the current environment. Each entry lists
the prerequisite and the next verification step. Remove an entry when it is
done.

## 1. First image build and Cargo lockfile

**Blocked by**: this session has no `cargo`, no crates.io access, and no Docker
daemon. The project image has not been built yet.

**Prerequisite**: merge the branch, then on the host run:

```sh
holosmith image build Starlight
```

The recipe installs the Rust and esp-rs toolchains, installs `espflash`, and
vendors workspace dependencies into the image. The build resolves a
`Cargo.lock` inside `/opt/starlight-src/Cargo.lock` in the image. It currently
pins Rust `1.88.0` and esp-rs toolchain `v1.88.0.0`; if the espup release tag
or installer CLI differs, adjust the Dockerfile ARGs and rebuild. `espup` and
`espflash` installer versions are not pinned yet; pin them after the first
successful build. Holosmith's image tag covers only `docker/Dockerfile` bytes
and the base tag, so touch `docker/Dockerfile` in the same commit as any
`Cargo.lock`/dependency change to force a rebuild.

**Next steps**:

1. In the next session, copy `/opt/starlight-src/Cargo.lock` into `/work` if
   `/work/Cargo.lock` is absent.
2. Confirm `. /usr/local/bin/export-esp.sh` works and `rustup toolchain list`
   shows both `1.88.0` and `esp`; fix the export script if espup wrote it in a
   different location.
3. Run `cargo test` offline to verify `ranging`, `dw1000`, and `sim`.
4. Pin the exact resolved versions of `esp-hal`, `esp-rtos`,
   `embassy-executor`, `embassy-time`, `esp-println`, `espup`, and `espflash`
   in the manifests/recipe, then commit `Cargo.lock` and touch
   `docker/Dockerfile` in the same commit.
5. Verify `cargo +esp build -p firmware --release --target xtensa-esp32-none-elf`
   for both `--features device-mobile-node` and
   `--features device-base-station`.

**Verification**: host tests pass; both firmware feature builds succeed
offline.

## 2. Firmware API compatibility

**Blocked by**: dependency installation in entry 1.

**Prerequisite**: image available with pinned esp-hal / esp-rtos / Embassy
versions.

**Next steps**: adjust `crates/firmware/src/main.rs` and
`crates/firmware/src/board.rs` to the exact installed APIs (executor startup,
SPI configuration, GPIO reset/IRQ pins, `esp-println` usage). Keep hardware and
esp-hal API use confined to the firmware crate.

**Verification**: both firmware feature builds complete with no warnings that
indicate wrong feature selection; wrong-feature builds fail with the
`compile_error!` in `src/main.rs`.

## 3. DW1000 hardware bring-up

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
