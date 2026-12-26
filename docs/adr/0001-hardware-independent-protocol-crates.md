# Keep ranging logic and the DW1000 driver independent of ESP32 firmware

The DS-TWR math, frame codec, and exchange state machines live in the
hardware-independent `ranging` crate. The DW1000 register-level driver lives in
`dw1000` behind `embedded-hal` traits so it can be tested with fake SPI. The
`firmware` crate owns all esp-hal, Embassy, and esp-rtos code. A future `tdoa`
crate will stay equally hardware-independent; it is not created until TDoA
math exists.
