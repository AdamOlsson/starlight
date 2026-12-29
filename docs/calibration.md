# Antenna-delay calibration

Firmware is flashed. `mobile_node` is on this PC at `/dev/ttyUSB0`;
`base_station` is powered from another PC. `antenna_delay = 16384` on both.

## 1. Place and measure

Place boards facing each other, 0.5–2 m apart, clear line of sight. Measure
reference point to reference point in millimetres.

## 2. Capture serial output

On this PC (`mobile_node`):

```bash
stty -F /dev/ttyUSB0 115200 raw -echo
timeout 5 cat /dev/ttyUSB0 > /tmp/mobile_cal.txt &
wait || true
grep 'status=ok' /tmp/mobile_cal.txt | head -20
```

On the other PC (`base_station`, replace the port if needed):

```bash
stty -F /dev/ttyUSB0 115200 raw -echo
timeout 5 cat /dev/ttyUSB0 > /tmp/base_cal.txt &
wait || true
grep -c 'status=report_sent' /tmp/base_cal.txt
```

## 3. Paste results

Provide:

1. Measured distance in mm.
2. `status=ok` lines from `mobile_cal.txt`.

## 4. Calculate

```text
new_antenna_delay = 16384 + (mean_reported_mm - measured_mm) / 9.383
```

Then:

1. Update `antenna_delay` in `BASE_STATION_RADIO` and `MOBILE_NODE_RADIO` in
   `crates/firmware/src/board.rs`.
2. Run `./scripts/verify.sh`.
3. Reflash `mobile_node` on this PC and `base_station` on its PC.
4. Recapture and confirm mean distance matches.
5. Remove the calibration entry from `docs/deferred-work.md` and commit.

## 5. Reflash

```sh
./scripts/flash.sh mobile_node /dev/ttyUSB0
# On the PC powering base_station:
./scripts/flash.sh base_station <port>
```

The script runs in the local starlight image and passes the serial device into
the container.
