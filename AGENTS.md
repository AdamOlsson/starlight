# Working in starlight

UWB ranging for an ArduPilot drone: `ranging` is the hardware-independent
protocol, `dw1000` the SPI driver, `sim` the host two-node simulator, and
`firmware` the ESP32 target. Read `GLOSSARY.md` for vocabulary, `README.md`
for build commands, and `docs/deferred-work.md` for hardware-blocked work.

## Holosmith project file

`holosmith.toml` names the image recipe (`docker/Dockerfile`) and the sessions'
host serial devices: `esp32_0` is `/dev/ttyUSB0` and `esp32_1` is
`/dev/ttyUSB1`, both with `gid = 20` (`dialout`).

Logical runtime and device names in `holosmith.toml` must start with a
lowercase letter and contain only lowercase letters, digits, `-` and `_`, at
most 64 characters. Uppercase names such as `ESP32_0` are rejected when the
file is read (`422 project_file`) and block session create/resume. Device
attachment changes take effect only after the commit is merged and a new
session starts.

`docker/Dockerfile` is the recipe; edit it and `holosmith.toml` together when
moving the recipe, and touch the recipe in the same commit as a `Cargo.lock`
change.
