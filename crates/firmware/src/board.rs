#![allow(dead_code)]

//! Board-specific constants for the ESP32 UWB (ESP32-WROOM + DW1000).
//!
//! Pin map confirmed against the ESP32 UWB / UWB Pro (non-display) pinout and
//! hardware bring-up; all board-specific choices live in this module.

use dw1000::RadioConfig;
use embedded_hal::delay::DelayNs;
use embedded_hal::digital::OutputPin;

/// Confirmed ESP32 UWB / UWB Pro (non-display) pin map.
pub const PIN_DW_SCK: u8 = 18;
pub const PIN_DW_MISO: u8 = 19;
pub const PIN_DW_MOSI: u8 = 23;
pub const PIN_DW_CS: u8 = 4;
pub const PIN_DW_RST: u8 = 27;
pub const PIN_DW_IRQ: u8 = 34;

pub const BASE_STATION_RADIO: RadioConfig = RadioConfig {
    pan_id: ranging::PAN_ID,
    short_address: ranging::BASE_STATION_ADDRESS,
    antenna_delay: 0,
    channel: 5,
    prf_64mhz: true,
    data_rate_6m8: true,
    preamble_length: 128,
    pac_size: 8,
};

pub const MOBILE_NODE_RADIO: RadioConfig = RadioConfig {
    pan_id: ranging::PAN_ID,
    short_address: ranging::MOBILE_NODE_ADDRESS,
    antenna_delay: 0,
    channel: 5,
    prf_64mhz: true,
    data_rate_6m8: true,
    preamble_length: 128,
    pac_size: 8,
};

pub fn hardware_reset(reset: &mut impl OutputPin, delay: &mut impl DelayNs) {
    let _ = reset.set_low();
    delay.delay_ms(2);
    let _ = reset.set_high();
    delay.delay_ms(5);
}
