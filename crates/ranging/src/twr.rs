//! Double-sided two-way ranging mathematics.

use crate::timestamp::{wrapping_diff, TIMESTAMP_HALF, TIMESTAMP_MASK};

/// DW1000 time units per second: 499.2 MHz * 128.
pub const TIME_UNITS_PER_SECOND: u64 = 499_200_000 * 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TwrTimestamps {
    pub poll_tx: u64,
    pub poll_rx: u64,
    pub response_tx: u64,
    pub response_rx: u64,
    pub final_tx: u64,
    pub final_rx: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TwrError {
    InvalidTiming,
    Overflow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeMeasurement {
    pub raw_tof_units: u64,
    pub corrected_tof_units: u64,
    pub raw_distance_mm: u64,
    pub corrected_distance_mm: u64,
}

impl RangeMeasurement {
    pub fn from_tof_units(raw_tof_units: u64, antenna_delay_units: u32) -> Self {
        let corrected = raw_tof_units.saturating_sub(antenna_delay_units as u64);
        Self {
            raw_tof_units,
            corrected_tof_units: corrected,
            raw_distance_mm: tof_units_to_mm(raw_tof_units),
            corrected_distance_mm: tof_units_to_mm(corrected),
        }
    }
}

fn elapsed(start: u64, end: u64) -> Result<u64, TwrError> {
    let delta = wrapping_diff(end, start);
    if delta == 0 || delta >= TIMESTAMP_HALF {
        return Err(TwrError::InvalidTiming);
    }
    Ok(delta)
}

/// Asymmetric DS-TWR time-of-flight in DW1000 time units.
pub fn compute_tof_units(timestamps: &TwrTimestamps) -> Result<u64, TwrError> {
    let timestamps = TwrTimestamps {
        poll_tx: timestamps.poll_tx & TIMESTAMP_MASK,
        poll_rx: timestamps.poll_rx & TIMESTAMP_MASK,
        response_tx: timestamps.response_tx & TIMESTAMP_MASK,
        response_rx: timestamps.response_rx & TIMESTAMP_MASK,
        final_tx: timestamps.final_tx & TIMESTAMP_MASK,
        final_rx: timestamps.final_rx & TIMESTAMP_MASK,
    };

    let round1 = elapsed(timestamps.poll_tx, timestamps.response_rx)?;
    let reply1 = elapsed(timestamps.poll_rx, timestamps.response_tx)?;
    let round2 = elapsed(timestamps.response_tx, timestamps.final_rx)?;
    let reply2 = elapsed(timestamps.response_rx, timestamps.final_tx)?;

    let round_product = (round1 as u128) * (round2 as u128);
    let reply_product = (reply1 as u128) * (reply2 as u128);
    if round_product <= reply_product {
        return Err(TwrError::InvalidTiming);
    }
    let numerator = round_product - reply_product;

    let denominator =
        round1 as u128 + round2 as u128 + reply1 as u128 + reply2 as u128;
    if denominator == 0 {
        return Err(TwrError::InvalidTiming);
    }

    let tof = (numerator + denominator / 2) / denominator;
    u64::try_from(tof).map_err(|_| TwrError::Overflow)
}

/// Convert time-of-flight to millimetres using integer arithmetic.
pub fn tof_units_to_mm(tof_units: u64) -> u64 {
    // cs * 1000 / TIME_UNITS_PER_SECOND
    const NUMERATOR: u128 = 299_792_458_000;
    const DENOMINATOR: u128 = 63_897_600_000;
    let mm = (tof_units as u128 * NUMERATOR) / DENOMINATOR;
    u64::try_from(mm).unwrap_or(u64::MAX)
}
