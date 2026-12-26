//! Host-only discrete-event simulation of two UWB nodes.

use std::vec::Vec;

use ranging::frame::{Frame, BASE_STATION_ADDRESS, MOBILE_NODE_ADDRESS};
use ranging::protocol::{Action, Initiator, ProtocolConfig, Responder};
use ranging::timestamp::{wrapping_diff, TIMESTAMP_MASK};
use ranging::twr::RangeMeasurement;

const EXCHANGE_TIMEOUT_UNITS: u64 = 63_897_600 * 5; // ~5 ms
const EXCHANGE_GAP_UNITS: u64 = 63_897_600; // ~1 ms
const AIRTIME_UNITS_PER_BYTE: u64 = 75_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimConfig {
    pub distance_mm: u32,
    pub sequences: usize,
    pub drop_every: Option<u32>,
    pub mobile_ppm: i32,
    pub base_ppm: i32,
    pub jitter_units: u64,
    pub antenna_delay_units: u32,
}

impl Default for SimConfig {
    fn default() -> Self {
        Self {
            distance_mm: 1_000,
            sequences: 5,
            drop_every: None,
            mobile_ppm: 0,
            base_ppm: 0,
            jitter_units: 0,
            antenna_delay_units: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SimResult {
    pub measurements: Vec<RangeMeasurement>,
    pub failed_exchanges: usize,
    pub dropped_frames: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Node {
    Mobile,
    Base,
}

#[derive(Debug, Clone, Copy)]
enum EventKind {
    Start,
    Transmit {
        node: Node,
        frame: Frame,
        scheduled_local: Option<u64>,
    },
    Deliver {
        node: Node,
        frame: Frame,
        rx_time: u64,
    },
    Timeout {
        sequence: u8,
    },
}

#[derive(Debug, Clone, Copy)]
struct Event {
    time: u64,
    order: u64,
    kind: EventKind,
}

struct Simulation {
    config: SimConfig,
    mobile: Initiator,
    base: Responder,
    events: Vec<Event>,
    next_order: u64,
    frame_counter: u64,
    next_sequence: u8,
    attempts_started: usize,
    active_sequence: Option<u8>,
    start_pending: bool,
    measurements: Vec<RangeMeasurement>,
    failed_exchanges: usize,
    dropped_frames: usize,
}

fn distance_to_units(distance_mm: u32) -> u64 {
    // 1 time unit corresponds to 4.691763979 mm of one-way propagation.
    (distance_mm as u64 * 1_000_000_000) / 4_691_763_979
}

fn local_time(global: u64, ppm: i32) -> u64 {
    let factor = 1_000_000i128 + ppm as i128;
    let scaled = (global as i128 * factor) / 1_000_000i128;
    (scaled.max(0) as u64) & TIMESTAMP_MASK
}

fn delay_local_to_global(delay: u64, ppm: i32) -> u64 {
    let factor = 1_000_000i128 + ppm as i128;
    ((delay as i128 * 1_000_000i128) / factor).max(0) as u64
}

fn airtime_units(frame_len: usize) -> u64 {
    (frame_len as u64) * AIRTIME_UNITS_PER_BYTE
}

impl Simulation {
    fn new(config: SimConfig) -> Self {
        let mobile_config = ProtocolConfig::new(
            MOBILE_NODE_ADDRESS,
            BASE_STATION_ADDRESS,
            config.antenna_delay_units,
        );
        let base_config = ProtocolConfig::new(
            BASE_STATION_ADDRESS,
            MOBILE_NODE_ADDRESS,
            config.antenna_delay_units,
        );
        Self {
            config,
            mobile: Initiator::new(mobile_config),
            base: Responder::new(base_config),
            events: Vec::new(),
            next_order: 0,
            frame_counter: 0,
            next_sequence: 0,
            attempts_started: 0,
            active_sequence: None,
            start_pending: false,
            measurements: Vec::new(),
            failed_exchanges: 0,
            dropped_frames: 0,
        }
    }

    fn push_event(&mut self, time: u64, kind: EventKind) {
        let order = self.next_order;
        self.next_order += 1;
        self.events.push(Event { time, order, kind });
    }

    fn pop_next(&mut self) -> Option<Event> {
        let mut best: Option<usize> = None;
        for (index, event) in self.events.iter().enumerate() {
            match best {
                None => best = Some(index),
                Some(best_index) => {
                    let current = &self.events[best_index];
                    if (event.time, event.order) < (current.time, current.order) {
                        best = Some(index);
                    }
                }
            }
        }
        best.map(|index| self.events.swap_remove(index))
    }

    fn ppm(&self, node: Node) -> i32 {
        match node {
            Node::Mobile => self.config.mobile_ppm,
            Node::Base => self.config.base_ppm,
        }
    }

    fn other(node: Node) -> Node {
        match node {
            Node::Mobile => Node::Base,
            Node::Base => Node::Mobile,
        }
    }

    fn schedule_transmit(
        &mut self,
        node: Node,
        frame: Frame,
        at_local: Option<u64>,
        now: u64,
        rx_time: Option<u64>,
    ) {
        let global_delay = match (at_local, rx_time) {
            (Some(at), Some(rx_time)) => {
                let delay = wrapping_diff(at, rx_time);
                delay_local_to_global(delay, self.ppm(node))
            }
            _ => 0,
        };
        self.push_event(
            now + global_delay,
            EventKind::Transmit {
                node,
                frame,
                scheduled_local: at_local,
            },
        );
    }

    fn handle_action(
        &mut self,
        node: Node,
        action: Action,
        now: u64,
        rx_time: Option<u64>,
    ) {
        match action {
            Action::Send { frame, at } => {
                self.schedule_transmit(node, frame, at, now, rx_time);
            }
            Action::Measurement(measurement) => {
                self.measurements.push(measurement);
                self.active_sequence = None;
                self.schedule_next_start(now);
            }
        }
    }

    fn schedule_next_start(&mut self, now: u64) {
        if self.active_sequence.is_none()
            && self.attempts_started < self.config.sequences
            && !self.start_pending
        {
            self.start_pending = true;
            self.push_event(now + EXCHANGE_GAP_UNITS, EventKind::Start);
        }
    }

    fn should_drop(&mut self) -> bool {
        self.frame_counter += 1;
        match self.config.drop_every {
            Some(every) if every > 0 => self.frame_counter % every as u64 == 0,
            _ => false,
        }
    }

    fn start_attempt(&mut self, now: u64) {
        self.start_pending = false;
        if !self.mobile.is_idle() || self.attempts_started >= self.config.sequences {
            return;
        }
        if !self.base.is_idle() {
            let _ = self.base.on_timeout();
        }
        let sequence = self.next_sequence;
        self.next_sequence = self.next_sequence.wrapping_add(1);
        self.attempts_started += 1;
        self.active_sequence = Some(sequence);

        match self.mobile.start(sequence) {
            Ok(action) => self.handle_action(Node::Mobile, action, now, None),
            Err(_) => {
                self.failed_exchanges += 1;
                self.active_sequence = None;
                self.schedule_next_start(now);
                return;
            }
        }
        self.push_event(
            now + EXCHANGE_TIMEOUT_UNITS,
            EventKind::Timeout { sequence },
        );
    }

    fn on_transmit(
        &mut self,
        node: Node,
        frame: Frame,
        scheduled_local: Option<u64>,
        now: u64,
    ) {
        let ppm = self.ppm(node);
        let tx_local = scheduled_local.unwrap_or_else(|| local_time(now, ppm));
        let tx_result = match node {
            Node::Mobile => self.mobile.on_tx_complete(tx_local),
            Node::Base => self.base.on_tx_complete(tx_local),
        };
        if tx_result.is_err() {
            return;
        }

        let mut buffer = [0u8; 64];
        let frame_len = match frame.encode(&mut buffer) {
            Ok(len) => len,
            Err(_) => return,
        };
        let decoded = match Frame::decode(&buffer[..frame_len]) {
            Ok(decoded) => decoded,
            Err(_) => return,
        };
        let _airtime = airtime_units(frame_len);

        if self.should_drop() {
            self.dropped_frames += 1;
            return;
        }

        let receiver = Self::other(node);
        let receiver_ppm = self.ppm(receiver);
        let jitter = if self.config.jitter_units > 0 {
            (self.frame_counter * 7919) % (self.config.jitter_units + 1)
        } else {
            0
        };
        let travel = distance_to_units(self.config.distance_mm) + jitter;
        let rx_time = local_time(now + travel, receiver_ppm);
        self.push_event(
            now + travel,
            EventKind::Deliver {
                node: receiver,
                frame: decoded,
                rx_time,
            },
        );
    }

    fn on_deliver(&mut self, node: Node, frame: Frame, rx_time: u64, now: u64) {
        match node {
            Node::Mobile => match self.mobile.on_frame(&frame, rx_time) {
                Ok(action) => {
                    self.handle_action(Node::Mobile, action, now, Some(rx_time));
                }
                Err(_) => {
                    if self.mobile.is_idle() && self.active_sequence.is_some() {
                        self.failed_exchanges += 1;
                        self.active_sequence = None;
                        self.schedule_next_start(now);
                    }
                }
            },
            Node::Base => {
                if let Ok(Some(action)) = self.base.on_frame(&frame, rx_time) {
                    self.handle_action(Node::Base, action, now, Some(rx_time));
                }
            }
        }
    }

    fn on_timeout(&mut self, sequence: u8, now: u64) {
        if self.active_sequence != Some(sequence) || self.mobile.is_idle() {
            return;
        }
        let _ = self.mobile.on_timeout();
        if !self.base.is_idle() {
            let _ = self.base.on_timeout();
        }
        self.failed_exchanges += 1;
        self.active_sequence = None;
        self.schedule_next_start(now);
    }

    fn run(mut self) -> SimResult {
        self.start_pending = true;
        self.push_event(0, EventKind::Start);

        while let Some(event) = self.pop_next() {
            match event.kind {
                EventKind::Start => self.start_attempt(event.time),
                EventKind::Transmit {
                    node,
                    frame,
                    scheduled_local,
                } => self.on_transmit(node, frame, scheduled_local, event.time),
                EventKind::Deliver {
                    node,
                    frame,
                    rx_time,
                } => self.on_deliver(node, frame, rx_time, event.time),
                EventKind::Timeout { sequence } => {
                    self.on_timeout(sequence, event.time)
                }
            }
            self.schedule_next_start(event.time);
        }

        SimResult {
            measurements: self.measurements,
            failed_exchanges: self.failed_exchanges,
            dropped_frames: self.dropped_frames,
        }
    }
}

pub fn simulate(config: SimConfig) -> SimResult {
    Simulation::new(config).run()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ideal_exchange_recovers_distance() {
        let config = SimConfig {
            distance_mm: 1_000,
            sequences: 3,
            ..SimConfig::default()
        };
        let result = simulate(config);
        assert_eq!(result.failed_exchanges, 0);
        assert_eq!(result.dropped_frames, 0);
        assert_eq!(result.measurements.len(), 3);
        for measurement in result.measurements {
            let error = measurement.raw_distance_mm.abs_diff(1_000);
            assert!(error <= 5, "error {error} mm");
            assert_eq!(measurement.corrected_distance_mm, measurement.raw_distance_mm);
        }
    }

    #[test]
    fn clock_drift_is_tolerated() {
        let config = SimConfig {
            distance_mm: 2_500,
            sequences: 2,
            mobile_ppm: 20,
            base_ppm: -15,
            ..SimConfig::default()
        };
        let result = simulate(config);
        assert_eq!(result.failed_exchanges, 0);
        assert_eq!(result.measurements.len(), 2);
        for measurement in result.measurements {
            let error = measurement.raw_distance_mm.abs_diff(2_500);
            assert!(error <= 25, "error {error} mm");
        }
    }

    #[test]
    fn frame_loss_causes_timeouts_and_recovery() {
        let config = SimConfig {
            distance_mm: 1_000,
            sequences: 4,
            drop_every: Some(5),
            ..SimConfig::default()
        };
        let result = simulate(config);
        assert!(result.dropped_frames > 0);
        assert!(result.failed_exchanges > 0);
        assert!(!result.measurements.is_empty());
        assert!(result.measurements.len() + result.failed_exchanges == 4);
    }
}
