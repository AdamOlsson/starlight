//! DW1000 40-bit timestamp arithmetic.

/// DW1000 timestamps are 40-bit counters at 499.2 MHz * 128.
pub const TIMESTAMP_MASK: u64 = (1u64 << 40) - 1;

/// Half the 40-bit timestamp range; used to reject wrapped negative deltas.
pub const TIMESTAMP_HALF: u64 = 1u64 << 39;

/// Difference `newer - older` modulo the 40-bit timestamp range.
pub const fn wrapping_diff(newer: u64, older: u64) -> u64 {
    newer.wrapping_sub(older) & TIMESTAMP_MASK
}

/// Add a delay to a timestamp modulo the 40-bit timestamp range.
pub const fn wrapped_add(base: u64, delta: u64) -> u64 {
    base.wrapping_add(delta) & TIMESTAMP_MASK
}

pub(crate) const fn mask(value: u64) -> u64 {
    value & TIMESTAMP_MASK
}
