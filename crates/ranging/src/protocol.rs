//! DS-TWR exchange state machines independent of radio hardware.
//!
//! The exchange is: Poll (initiator) -> Response (responder) -> Final
//! (initiator) -> Report (responder). The Final frame carries the initiator's
//! transmit timestamps, including its scheduled delayed-TX timestamp; the
//! Report frame carries the responder's computed time-of-flight back to the
//! initiator.

use crate::frame::{Frame, Message, Report};
use crate::timestamp::{mask, wrapped_add};
use crate::twr::{compute_tof_units, RangeMeasurement, TwrError, TwrTimestamps};

/// Default turnaround delay (~1 ms) in DW1000 time units.
pub const TURNAROUND_DELAY_UNITS: u64 = 63_897_600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolConfig {
    pub local_address: u16,
    pub peer_address: u16,
    pub antenna_delay_units: u32,
    pub turnaround_units: u64,
}

impl ProtocolConfig {
    pub const fn new(
        local_address: u16,
        peer_address: u16,
        antenna_delay_units: u32,
    ) -> Self {
        Self {
            local_address,
            peer_address,
            antenna_delay_units,
            turnaround_units: TURNAROUND_DELAY_UNITS,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolError {
    InvalidTransition,
    UnexpectedFrame,
    ReportedTimingError,
    Twr(TwrError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Transmit this frame, optionally at a specific local DW1000 timestamp.
    Send { frame: Frame, at: Option<u64> },
    Measurement(RangeMeasurement),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InitiatorState {
    Idle,
    SendingPoll {
        sequence: u8,
    },
    AwaitingResponse {
        sequence: u8,
        poll_tx: u64,
    },
    SendingFinal {
        sequence: u8,
        poll_tx: u64,
        response_rx: u64,
        final_tx: u64,
    },
    AwaitingReport {
        sequence: u8,
    },
}

pub struct Initiator {
    config: ProtocolConfig,
    state: InitiatorState,
}

impl Initiator {
    pub const fn new(config: ProtocolConfig) -> Self {
        Self {
            config,
            state: InitiatorState::Idle,
        }
    }

    pub const fn is_idle(&self) -> bool {
        matches!(self.state, InitiatorState::Idle)
    }

    pub const fn active_sequence(&self) -> Option<u8> {
        match self.state {
            InitiatorState::Idle => None,
            InitiatorState::SendingPoll { sequence }
            | InitiatorState::AwaitingResponse { sequence, .. }
            | InitiatorState::SendingFinal { sequence, .. }
            | InitiatorState::AwaitingReport { sequence } => Some(sequence),
        }
    }

    pub fn start(&mut self, sequence: u8) -> Result<Action, ProtocolError> {
        if !self.is_idle() {
            return Err(ProtocolError::InvalidTransition);
        }
        self.state = InitiatorState::SendingPoll { sequence };
        Ok(Action::Send {
            frame: Frame {
                sequence,
                destination: self.config.peer_address,
                source: self.config.local_address,
                message: Message::Poll,
            },
            at: None,
        })
    }

    pub fn on_tx_complete(&mut self, tx_time: u64) -> Result<(), ProtocolError> {
        let state = self.state;
        match state {
            InitiatorState::SendingPoll { sequence } => {
                self.state = InitiatorState::AwaitingResponse {
                    sequence,
                    poll_tx: mask(tx_time),
                };
                Ok(())
            }
            InitiatorState::SendingFinal { sequence, .. } => {
                self.state = InitiatorState::AwaitingReport { sequence };
                Ok(())
            }
            _ => Err(ProtocolError::InvalidTransition),
        }
    }

    pub fn on_frame(
        &mut self,
        frame: &Frame,
        rx_time: u64,
    ) -> Result<Action, ProtocolError> {
        if frame.source != self.config.peer_address
            || frame.destination != self.config.local_address
        {
            return Err(ProtocolError::UnexpectedFrame);
        }

        let state = self.state;
        match state {
            InitiatorState::AwaitingResponse { sequence, poll_tx }
                if frame.sequence == sequence && matches!(frame.message, Message::Response) =>
            {
                let response_rx = mask(rx_time);
                let final_tx =
                    wrapped_add(response_rx, self.config.turnaround_units);
                self.state = InitiatorState::SendingFinal {
                    sequence,
                    poll_tx,
                    response_rx,
                    final_tx,
                };
                Ok(Action::Send {
                    frame: Frame {
                        sequence,
                        destination: self.config.peer_address,
                        source: self.config.local_address,
                        message: Message::Final {
                            poll_tx,
                            response_rx,
                            final_tx,
                        },
                    },
                    at: Some(final_tx),
                })
            }
            InitiatorState::AwaitingReport { sequence }
                if frame.sequence == sequence =>
            {
                match frame.message {
                    Message::Report(Report::Ok { tof_units }) => {
                        self.state = InitiatorState::Idle;
                        Ok(Action::Measurement(
                            RangeMeasurement::from_tof_units(
                                tof_units as u64,
                                self.config.antenna_delay_units,
                            ),
                        ))
                    }
                    Message::Report(Report::TimingError) => {
                        self.state = InitiatorState::Idle;
                        Err(ProtocolError::ReportedTimingError)
                    }
                    _ => Err(ProtocolError::UnexpectedFrame),
                }
            }
            _ => Err(ProtocolError::UnexpectedFrame),
        }
    }

    pub fn on_timeout(&mut self) -> Result<(), ProtocolError> {
        if self.is_idle() {
            return Err(ProtocolError::InvalidTransition);
        }
        self.state = InitiatorState::Idle;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResponderState {
    Idle,
    SendingResponse {
        sequence: u8,
        poll_rx: u64,
        response_tx: u64,
    },
    AwaitingFinal {
        sequence: u8,
        poll_rx: u64,
        response_tx: u64,
    },
    SendingReport {
        sequence: u8,
    },
}

pub struct Responder {
    config: ProtocolConfig,
    state: ResponderState,
}

impl Responder {
    pub const fn new(config: ProtocolConfig) -> Self {
        Self {
            config,
            state: ResponderState::Idle,
        }
    }

    pub const fn is_idle(&self) -> bool {
        matches!(self.state, ResponderState::Idle)
    }

    pub const fn active_sequence(&self) -> Option<u8> {
        match self.state {
            ResponderState::Idle => None,
            ResponderState::SendingResponse { sequence, .. }
            | ResponderState::AwaitingFinal { sequence, .. }
            | ResponderState::SendingReport { sequence } => Some(sequence),
        }
    }

    pub fn on_frame(
        &mut self,
        frame: &Frame,
        rx_time: u64,
    ) -> Result<Option<Action>, ProtocolError> {
        if frame.source != self.config.peer_address
            || frame.destination != self.config.local_address
        {
            return Err(ProtocolError::UnexpectedFrame);
        }

        match frame.message {
            Message::Poll => {
                let poll_rx = mask(rx_time);
                let response_tx =
                    wrapped_add(poll_rx, self.config.turnaround_units);
                self.state = ResponderState::SendingResponse {
                    sequence: frame.sequence,
                    poll_rx,
                    response_tx,
                };
                Ok(Some(Action::Send {
                    frame: Frame {
                        sequence: frame.sequence,
                        destination: self.config.peer_address,
                        source: self.config.local_address,
                        message: Message::Response,
                    },
                    at: Some(response_tx),
                }))
            }
            Message::Final {
                poll_tx,
                response_rx,
                final_tx,
            } => {
                let state = self.state;
                match state {
                ResponderState::AwaitingFinal {
                    sequence,
                    poll_rx,
                    response_tx,
                } if sequence == frame.sequence => {
                    let timestamps = TwrTimestamps {
                        poll_tx,
                        poll_rx,
                        response_tx,
                        response_rx,
                        final_tx,
                        final_rx: mask(rx_time),
                    };
                    let report = match compute_tof_units(&timestamps) {
                        Ok(tof) => match u32::try_from(tof) {
                            Ok(tof_units) => Report::Ok { tof_units },
                            Err(_) => Report::TimingError,
                        },
                        Err(_) => Report::TimingError,
                    };
                    self.state = ResponderState::SendingReport {
                        sequence,
                    };
                    Ok(Some(Action::Send {
                        frame: Frame {
                            sequence,
                            destination: self.config.peer_address,
                            source: self.config.local_address,
                            message: Message::Report(report),
                        },
                        at: None,
                    }))
                }
                _ => Err(ProtocolError::UnexpectedFrame),
                }
            }
            _ => Err(ProtocolError::UnexpectedFrame),
        }
    }

    pub fn on_tx_complete(&mut self, tx_time: u64) -> Result<(), ProtocolError> {
        let state = self.state;
        match state {
            ResponderState::SendingResponse {
                sequence,
                poll_rx,
                ..
            } => {
                self.state = ResponderState::AwaitingFinal {
                    sequence,
                    poll_rx,
                    response_tx: mask(tx_time),
                };
                Ok(())
            }
            ResponderState::SendingReport { .. } => {
                self.state = ResponderState::Idle;
                Ok(())
            }
            _ => Err(ProtocolError::InvalidTransition),
        }
    }

    pub fn on_timeout(&mut self) -> Result<(), ProtocolError> {
        if self.is_idle() {
            return Err(ProtocolError::InvalidTransition);
        }
        self.state = ResponderState::Idle;
        Ok(())
    }
}
