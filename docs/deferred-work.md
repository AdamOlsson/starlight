# Deferred work

Work that could not be completed in the current environment. Each entry lists
the prerequisite and the next verification step. Remove an entry when it is
done.

## 1. DW1000 antenna-delay calibration

**Blocked by**: no known measured distance between the two boards.

**Completed**: both ESP32 UWB boards are attached and flash/boot in both
firmware roles. Fixed DW1000 hardware bring-up in `crates/dw1000`: register
and extended sub-address encoding, `SYS_CFG`/`PANADR` fields, `CHAN_CTRL`
(channel 5, 64 MHz PRF, preamble code 12), `TX_FCTRL` bitrate/preamble fields
and CRC length, channel/SFD receive tuning, LDE microcode load, LDOTUNE,
hardware antenna-delay registers, and the delayed-TX timestamp placed in the
Final frame. A two-board ranging exchange now completes repeatedly:
`mobile_node` prints `status=ok`, `base_station` prints `status=report_sent`.
With the default `antenna_delay = 16384` the measured distance is stable
around 0.88 m (45 samples, std ~18 mm).

**Prerequisite**: measure the physical separation between the boards.

**Next steps**:

1. Place the boards at a known measured distance.
2. Run with `antenna_delay = 0` and compare the reported distance with the
   known distance.
3. Adjust `antenna_delay` in `crates/firmware/src/board.rs` until the mean
   error is minimized, then update both board radio configs.

**Verification**: mobile node prints repeated successful range measurements;
base station prints corresponding exchange diagnostics; corrected distance
matches the measured distance within the agreed tolerance after calibration.
