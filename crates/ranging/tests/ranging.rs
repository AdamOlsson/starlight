use ranging::frame::{Frame, FrameError, Message, Report};
use ranging::protocol::{
    Action, Initiator, ProtocolConfig, ProtocolError, Responder,
};
use ranging::timestamp::{
    wrapped_add, wrapping_diff, TIMESTAMP_MASK,
};
use ranging::twr::{
    compute_tof_units, tof_units_to_mm, RangeMeasurement, TwrError, TwrTimestamps,
};
use ranging::{
    BASE_STATION_ADDRESS, MOBILE_NODE_ADDRESS, PAN_ID,
};

#[test]
fn timestamp_difference_wraps_at_40_bits() {
    let older = TIMESTAMP_MASK - 10;
    let newer = 5;
    assert_eq!(wrapping_diff(newer, older), 16);
    assert_eq!(wrapped_add(older, 16), newer);
}

#[test]
fn ideal_ds_twr_recovers_time_of_flight() {
    let tof = 1_000u64;
    let reply1 = 10_000u64;
    let reply2 = 12_000u64;
    let t1 = 50_000u64;
    let t2 = t1 + tof;
    let t3 = t2 + reply1;
    let t4 = t3 + tof;
    let t5 = t4 + reply2;
    let t6 = t5 + tof;

    let timestamps = TwrTimestamps {
        poll_tx: t1,
        poll_rx: t2,
        response_tx: t3,
        response_rx: t4,
        final_tx: t5,
        final_rx: t6,
    };
    assert_eq!(compute_tof_units(&timestamps), Ok(tof));
}

#[test]
fn ideal_ds_twr_recovers_time_of_flight_across_wrap() {
    let start = TIMESTAMP_MASK - 30_000;
    let tof = 1_000u64;
    let reply1 = 10_000u64;
    let reply2 = 12_000u64;

    let t1 = start;
    let t2 = wrapped_add(t1, tof);
    let t3 = wrapped_add(t2, reply1);
    let t4 = wrapped_add(t3, tof);
    let t5 = wrapped_add(t4, reply2);
    let t6 = wrapped_add(t5, tof);

    let timestamps = TwrTimestamps {
        poll_tx: t1,
        poll_rx: t2,
        response_tx: t3,
        response_rx: t4,
        final_tx: t5,
        final_rx: t6,
    };
    assert_eq!(compute_tof_units(&timestamps), Ok(tof));
}

#[test]
fn ds_twr_rejects_reversed_timestamps() {
    let timestamps = TwrTimestamps {
        poll_tx: 20_000,
        poll_rx: 20_000,
        response_tx: 10_000,
        response_rx: 20_000,
        final_tx: 30_000,
        final_rx: 40_000,
    };
    assert_eq!(
        compute_tof_units(&timestamps),
        Err(TwrError::InvalidTiming)
    );
}

#[test]
fn distance_conversion_and_antenna_delay() {
    assert_eq!(tof_units_to_mm(1_000), 4_691);
    let measurement = RangeMeasurement::from_tof_units(1_000, 100);
    assert_eq!(measurement.raw_tof_units, 1_000);
    assert_eq!(measurement.corrected_tof_units, 900);
    assert_eq!(measurement.raw_distance_mm, 4_691);
    assert_eq!(measurement.corrected_distance_mm, 4_222);
}

fn sample_frame(message: Message, sequence: u8) -> Frame {
    Frame {
        sequence,
        destination: MOBILE_NODE_ADDRESS,
        source: BASE_STATION_ADDRESS,
        message,
    }
}

#[test]
fn all_frame_kinds_round_trip() {
    let cases = [
        sample_frame(Message::Poll, 1),
        sample_frame(Message::Response, 2),
        sample_frame(
            Message::Final {
                poll_tx: 0x12_3456_789A,
                response_rx: 0x00_0000_0001,
                final_tx: TIMESTAMP_MASK,
            },
            3,
        ),
        sample_frame(
            Message::Report(Report::Ok { tof_units: 123_456 }),
            4,
        ),
        sample_frame(
            Message::Report(Report::TimingError),
            5,
        ),
    ];

    for case in cases {
        let mut buffer = [0u8; 64];
        let len = case.encode(&mut buffer).unwrap();
        assert_eq!(Frame::decode(&buffer[..len]), Ok(case));
    }
}

#[test]
fn frame_header_uses_expected_ieee_802_15_4_values() {
    let frame = sample_frame(Message::Poll, 7);
    let mut buffer = [0u8; 64];
    let len = frame.encode(&mut buffer).unwrap();
    assert_eq!(len, 10);
    assert_eq!(&buffer[0..2], &[0x41, 0x98]);
    assert_eq!(buffer[2], 7);
    assert_eq!(u16::from_le_bytes([buffer[3], buffer[4]]), PAN_ID);
    assert_eq!(
        u16::from_le_bytes([buffer[5], buffer[6]]),
        MOBILE_NODE_ADDRESS
    );
    assert_eq!(
        u16::from_le_bytes([buffer[7], buffer[8]]),
        BASE_STATION_ADDRESS
    );
    assert_eq!(buffer[9], 0x10);
}

#[test]
fn frame_decode_rejects_bad_input() {
    let frame = sample_frame(Message::Poll, 1);
    let mut buffer = [0u8; 64];
    let len = frame.encode(&mut buffer).unwrap();

    assert_eq!(Frame::decode(&[]), Err(FrameError::TooShort));
    assert_eq!(
        Frame::decode(&buffer[..len - 1]),
        Err(FrameError::TooShort)
    );

    let mut bad_fcf = buffer;
    bad_fcf[0] = 0;
    assert_eq!(Frame::decode(&bad_fcf[..len]), Err(FrameError::BadFrameControl));

    let mut bad_pan = buffer;
    bad_pan[3] = 0;
    assert_eq!(Frame::decode(&bad_pan[..len]), Err(FrameError::WrongPan));

    let mut bad_version = buffer;
    bad_version[9] = 0x20;
    assert_eq!(
        Frame::decode(&bad_version[..len]),
        Err(FrameError::UnsupportedVersion)
    );

    let mut bad_type = buffer;
    bad_type[9] = 0x1F;
    assert_eq!(
        Frame::decode(&bad_type[..len]),
        Err(FrameError::UnknownMessageType)
    );
}

#[test]
fn frame_encode_rejects_overflowing_timestamp_and_short_buffer() {
    let frame = sample_frame(
        Message::Final {
            poll_tx: TIMESTAMP_MASK + 1,
            response_rx: 0,
            final_tx: 0,
        },
        1,
    );
    let mut buffer = [0u8; 64];
    assert_eq!(frame.encode(&mut buffer), Err(FrameError::InvalidTimestamp));

    let poll = sample_frame(Message::Poll, 1);
    let mut tiny = [0u8; 4];
    assert_eq!(poll.encode(&mut tiny), Err(FrameError::BufferTooSmall));
}

#[test]
fn protocol_exchange_produces_measurement() {
    let turnaround = 63_897_600u64;
    let propagation = 1_000u64;
    let config = ProtocolConfig {
        local_address: MOBILE_NODE_ADDRESS,
        peer_address: BASE_STATION_ADDRESS,
        antenna_delay_units: 0,
        turnaround_units: turnaround,
    };
    let mut initiator = Initiator::new(config);
    let mut responder = Responder::new(ProtocolConfig {
        local_address: BASE_STATION_ADDRESS,
        peer_address: MOBILE_NODE_ADDRESS,
        antenna_delay_units: 0,
        turnaround_units: turnaround,
    });

    let Action::Send { frame: poll, .. } = initiator.start(9).unwrap() else {
        panic!("expected poll");
    };
    initiator.on_tx_complete(10_000).unwrap();

    let poll_rx = 10_000 + propagation;
    let Some(Action::Send {
        frame: response,
        at: Some(response_tx),
    }) = responder.on_frame(&poll, poll_rx).unwrap()
    else {
        panic!("expected response");
    };
    assert_eq!(response_tx, poll_rx + turnaround);
    responder.on_tx_complete(response_tx).unwrap();

    let response_rx = response_tx + propagation;
    let Action::Send {
        frame: final_frame,
        at: Some(final_tx),
    } = initiator.on_frame(&response, response_rx).unwrap()
    else {
        panic!("expected final");
    };
    assert_eq!(final_tx, response_rx + turnaround);
    initiator.on_tx_complete(final_tx).unwrap();

    let final_rx = final_tx + propagation;
    let Some(Action::Send {
        frame: report_frame,
        at: None,
    }) = responder.on_frame(&final_frame, final_rx).unwrap()
    else {
        panic!("expected report");
    };
    responder.on_tx_complete(final_rx).unwrap();
    assert!(responder.is_idle());

    let Action::Measurement(measurement) =
        initiator.on_frame(&report_frame, final_rx).unwrap()
    else {
        panic!("expected measurement");
    };
    assert!(initiator.is_idle());
    assert_eq!(measurement.raw_tof_units, propagation);
}

#[test]
fn protocol_rejects_wrong_peer_and_resets_on_timeout() {
    let config = ProtocolConfig::new(
        MOBILE_NODE_ADDRESS,
        BASE_STATION_ADDRESS,
        0,
    );
    let mut initiator = Initiator::new(config);
    let _ = initiator.start(1).unwrap();
    initiator.on_tx_complete(1_000).unwrap();

    let wrong = Frame {
        sequence: 1,
        destination: MOBILE_NODE_ADDRESS,
        source: 0x0003,
        message: Message::Response,
    };
    assert_eq!(
        initiator.on_frame(&wrong, 2_000),
        Err(ProtocolError::UnexpectedFrame)
    );
    assert_eq!(initiator.active_sequence(), Some(1));
    initiator.on_timeout().unwrap();
    assert!(initiator.is_idle());
}
