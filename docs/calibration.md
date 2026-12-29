# Antenna-delay calibration

Firmware is flashed. `mobile_node` is on this PC at `/dev/ttyUSB0`;
`base_station` is powered from another PC. The DW1000 hardware antenna delay is
fixed at `16384` on both boards, and the calibrated software `antenna_delay`
is `141` units (for the current 1908 mm setup).

## 1. Place and measure

Place boards facing each other, 0.5–2 m apart, clear line of sight. Keep them
still and away from your body and metal objects. Measure reference point to
reference point in millimetres, for example antenna center to antenna center.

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

## 4. Calibration calculation

The DW1000 hardware antenna-delay registers are fixed at the typical value
`16384`. `RadioConfig::antenna_delay` is the residual software correction in
DW1000 time units (about `4.69 mm` per unit). The calibrated value is therefore:

```text
antenna_delay = (mean_reported_mm - measured_mm) / 4.69176
```

Final calibration at `1908 mm`: two stable captures averaged raw `2568.5 mm`,
so `antenna_delay = 141` units gives a predicted calibrated mean of `1907.0 mm`.
After reflashing, a 48-sample verification capture averaged `1889.7 mm`
corrected (measured `1908 mm`, std `20.9 mm`). Earlier setups at `970 mm`
and `1673 mm` had larger placement/reference variation.

After the new value is computed:

1. Update `antenna_delay` in both `BASE_STATION_RADIO` and `MOBILE_NODE_RADIO`
   in `crates/firmware/src/board.rs`.
2. Run `./scripts/verify.sh`.
3. Reflash `mobile_node` on this PC and `base_station` on its PC.
4. Recapture and confirm the mean distance matches.
5. If the calibration was tracked in `docs/deferred-work.md`, remove the entry
   and commit.

## 5. Reflash

```sh
./scripts/flash.sh mobile_node /dev/ttyUSB0
# On the PC powering base_station:
./scripts/flash.sh base_station <port>
```

The script runs in the local starlight image and passes the serial device into
the container.
