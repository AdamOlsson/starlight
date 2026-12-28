# Deferred work

Work that could not be completed in the current environment. Each entry lists
the prerequisite and the next verification step. Remove an entry when it is
done.

## 1. DW1000 ranging exchange and calibration

**Blocked by**: only one ESP32 UWB board is connected (`/dev/ttyUSB0`, currently
flashed as `device-base-station`); the second board is not attached. Calibration
also requires a known measured distance.

**Completed**: pin map confirmed (`SCK=18`, `MISO=19`, `MOSI=23`, `CS=4`,
`RST=27`, `IRQ=34`) and checked against the ESP32-WROOM-32 Datasheet v2.9
(VSPI pins; none strapping or flash-reserved; GPIO34 input-only); DW1000
`DEV_ID` reads `0xDECA0130`; both firmware feature
builds boot to `status=ready`. Fixed DW1000 read/write header polarity, SPI
mode (`Mode::_2`), `TRXOFF` before TX with receive re-enabled after TX, and the
`CHAN_CTRL` field layout, with mock-SPI tests.

**Prerequisite**: connect the second board, then flash one board with
`device-mobile-node` and the other with `device-base-station` (use
`--ignore-app-descriptor`; see `README.md`).

**Next steps**:

1. Capture serial logs from both boards and verify a ranging exchange completes
   at short distance (e.g. 1 m): mobile node prints `status=ok`, base station
   prints `status=report_sent`.
2. If the exchange fails to receive frames, check the radio profile/channel
   configuration (`CHAN_CTRL`/`SYS_CFG`) and fix it in `crates/dw1000` with a
   mock-SPI test.
3. Calibrate `antenna_delay` at known distances using the procedure in
   `README.md`, then update the board radio configs.

**Verification**: mobile node prints repeated successful range measurements;
base station prints corresponding exchange diagnostics; corrected distance
matches the measured distance within the agreed tolerance after calibration.
