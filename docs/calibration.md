# Antenna-delay calibration

Step-by-step calibration for the two-board ranging prototype.

Current expected device roles:

- `/dev/ttyUSB0` = `mobile_node`
- `/dev/ttyUSB1` = `base_station`
- hardware antenna delay fixed at `16384` on both boards
- calibrated software `antenna_delay = 141` units (for the current 1908 mm setup)

## 1. Place and measure the boards

1. Put the two boards facing each other with clear line of sight, about 0.5–2 m
   apart.
2. Keep them still and away from your body and metal objects.
3. Measure the distance between the same two reference points on each board,
   for example antenna center to antenna center.
4. Write it down in millimetres, for example `1000 mm` or `876 mm`.

## 2. Capture the serial output

In a terminal inside this session container, run:

```bash
for p in /dev/ttyUSB0 /dev/ttyUSB1; do
    stty -F "$p" 115200 raw -echo
done

timeout 5 cat /dev/ttyUSB0 > /tmp/mobile_cal.txt &
m=$!
timeout 5 cat /dev/ttyUSB1 > /tmp/base_cal.txt &
b=$!
wait $m $b || true

echo "=== MOBILE_OK ==="
grep 'status=ok' /tmp/mobile_cal.txt | head -20
echo "=== BASE_REPORT_COUNT ==="
grep -c 'status=report_sent' /tmp/base_cal.txt
```

## 3. Paste the results for calibration

Provide:

1. The measured distance, for example `Measured distance: 950 mm`.
2. The command output, especially the `status=ok` lines.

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
2. Rebuild both firmware features with `./scripts/verify.sh`.
3. Reflash `/dev/ttyUSB0` with `device-mobile-node` and `/dev/ttyUSB1` with
   `device-base-station` using `--ignore-app-descriptor`.
4. Re-capture the serial logs and confirm the mean reported distance matches
   the measured distance.
5. Remove the calibration entry from `docs/deferred-work.md` and commit.

## 5. Reflash commands

```sh
. /usr/local/bin/export-esp.sh

cargo +esp build -p firmware --release --target xtensa-esp32-none-elf \
  --features device-base-station
cp target/xtensa-esp32-none-elf/release/starlight-firmware /tmp/base.bin

cargo +esp build -p firmware --release --target xtensa-esp32-none-elf \
  --features device-mobile-node
cp target/xtensa-esp32-none-elf/release/starlight-firmware /tmp/mobile.bin

espflash flash --chip esp32 --port /dev/ttyUSB0 --ignore-app-descriptor \
  --non-interactive /tmp/mobile.bin
espflash flash --chip esp32 --port /dev/ttyUSB1 --ignore-app-descriptor \
  --non-interactive /tmp/base.bin
```
