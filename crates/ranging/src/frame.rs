//! Compact IEEE 802.15.4 data frames carrying DS-TWR messages.

use crate::timestamp::{mask, TIMESTAMP_MASK};

pub const PAN_ID: u16 = 0xF00D;
pub const BASE_STATION_ADDRESS: u16 = 0x0001;
pub const MOBILE_NODE_ADDRESS: u16 = 0x0002;

/// Data frame, PAN ID compression, 16-bit destination and source addresses.
const FRAME_CONTROL: u16 = 0x9841;
const HEADER_LEN: usize = 9;
const PROTOCOL_VERSION: u8 = 1;

const TYPE_POLL: u8 = 0;
const TYPE_RESPONSE: u8 = 1;
const TYPE_FINAL: u8 = 2;
const TYPE_REPORT: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Report {
    Ok { tof_units: u32 },
    TimingError,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Message {
    Poll,
    Response,
    Final {
        poll_tx: u64,
        response_rx: u64,
        final_tx: u64,
    },
    Report(Report),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame {
    pub sequence: u8,
    pub destination: u16,
    pub source: u16,
    pub message: Message,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    BufferTooSmall,
    TooShort,
    BadFrameControl,
    WrongPan,
    UnsupportedVersion,
    UnknownMessageType,
    InvalidPayloadLength,
    InvalidReportStatus,
    InvalidTimestamp,
}

fn write_u16_le(out: &mut [u8], value: u16) {
    out[0] = value as u8;
    out[1] = (value >> 8) as u8;
}

fn write_u32_le(out: &mut [u8], value: u32) {
    out[0] = value as u8;
    out[1] = (value >> 8) as u8;
    out[2] = (value >> 16) as u8;
    out[3] = (value >> 24) as u8;
}

fn write_timestamp(out: &mut [u8], value: u64) -> Result<(), FrameError> {
    if value > TIMESTAMP_MASK {
        return Err(FrameError::InvalidTimestamp);
    }
    out[0] = value as u8;
    out[1] = (value >> 8) as u8;
    out[2] = (value >> 16) as u8;
    out[3] = (value >> 24) as u8;
    out[4] = (value >> 32) as u8;
    Ok(())
}

fn read_u16_le(input: &[u8]) -> u16 {
    u16::from_le_bytes([input[0], input[1]])
}

fn read_u32_le(input: &[u8]) -> u32 {
    u32::from_le_bytes([input[0], input[1], input[2], input[3]])
}

fn read_timestamp(input: &[u8]) -> u64 {
    (input[0] as u64)
        | ((input[1] as u64) << 8)
        | ((input[2] as u64) << 16)
        | ((input[3] as u64) << 24)
        | ((input[4] as u64) << 32)
}

fn payload_length(message: &Message) -> usize {
    match message {
        Message::Poll | Message::Response => 1,
        Message::Final { .. } => 1 + 15,
        Message::Report(_) => 1 + 1 + 4,
    }
}

impl Frame {
    pub fn encode(&self, out: &mut [u8]) -> Result<usize, FrameError> {
        let payload_len = payload_length(&self.message);
        let total_len = HEADER_LEN + payload_len;
        if out.len() < total_len {
            return Err(FrameError::BufferTooSmall);
        }

        write_u16_le(&mut out[0..2], FRAME_CONTROL);
        out[2] = self.sequence;
        write_u16_le(&mut out[3..5], PAN_ID);
        write_u16_le(&mut out[5..7], self.destination);
        write_u16_le(&mut out[7..9], self.source);

        let header = (PROTOCOL_VERSION << 4) & 0xF0;
        match self.message {
            Message::Poll => {
                out[9] = header | TYPE_POLL;
            }
            Message::Response => {
                out[9] = header | TYPE_RESPONSE;
            }
            Message::Final {
                poll_tx,
                response_rx,
                final_tx,
            } => {
                out[9] = header | TYPE_FINAL;
                write_timestamp(&mut out[10..15], poll_tx)?;
                write_timestamp(&mut out[15..20], response_rx)?;
                write_timestamp(&mut out[20..25], final_tx)?;
            }
            Message::Report(report) => {
                out[9] = header | TYPE_REPORT;
                match report {
                    Report::Ok { tof_units } => {
                        out[10] = 0;
                        write_u32_le(&mut out[11..15], tof_units);
                    }
                    Report::TimingError => {
                        out[10] = 1;
                        write_u32_le(&mut out[11..15], 0);
                    }
                }
            }
        }

        Ok(total_len)
    }

    pub fn decode(input: &[u8]) -> Result<Self, FrameError> {
        if input.len() < HEADER_LEN + 1 {
            return Err(FrameError::TooShort);
        }
        if read_u16_le(&input[0..2]) != FRAME_CONTROL {
            return Err(FrameError::BadFrameControl);
        }
        if read_u16_le(&input[3..5]) != PAN_ID {
            return Err(FrameError::WrongPan);
        }
        let version = input[9] >> 4;
        if version != PROTOCOL_VERSION {
            return Err(FrameError::UnsupportedVersion);
        }
        let message_type = input[9] & 0x0F;
        let payload = &input[10..];

        let message = match message_type {
            TYPE_POLL => {
                if !payload.is_empty() {
                    return Err(FrameError::InvalidPayloadLength);
                }
                Message::Poll
            }
            TYPE_RESPONSE => {
                if !payload.is_empty() {
                    return Err(FrameError::InvalidPayloadLength);
                }
                Message::Response
            }
            TYPE_FINAL => {
                if payload.len() != 15 {
                    return Err(FrameError::InvalidPayloadLength);
                }
                Message::Final {
                    poll_tx: mask(read_timestamp(&payload[0..5])),
                    response_rx: mask(read_timestamp(&payload[5..10])),
                    final_tx: mask(read_timestamp(&payload[10..15])),
                }
            }
            TYPE_REPORT => {
                if payload.len() != 5 {
                    return Err(FrameError::InvalidPayloadLength);
                }
                let report = match payload[0] {
                    0 => Report::Ok {
                        tof_units: read_u32_le(&payload[1..5]),
                    },
                    1 => Report::TimingError,
                    _ => return Err(FrameError::InvalidReportStatus),
                };
                Message::Report(report)
            }
            _ => return Err(FrameError::UnknownMessageType),
        };

        Ok(Self {
            sequence: input[2],
            destination: read_u16_le(&input[5..7]),
            source: read_u16_le(&input[7..9]),
            message,
        })
    }
}
