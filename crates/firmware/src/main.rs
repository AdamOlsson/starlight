#![no_std]
#![no_main]

mod board;

use dw1000::{Dw1000, RadioConfig};
use embassy_time::{Duration, Timer};
use embedded_hal::delay::DelayNs;
use embedded_hal::spi::SpiDevice;
use embedded_hal_bus::spi::ExclusiveDevice;
use esp_hal::delay::Delay;
use esp_hal::main;
use ranging::frame::Frame;
use ranging::protocol::{Action, ProtocolConfig};
#[cfg(feature = "device-mobile-node")]
use ranging::protocol::Initiator;
#[cfg(feature = "device-base-station")]
use ranging::protocol::Responder;
use ranging::timestamp::wrapping_diff;
#[cfg(feature = "device-mobile-node")]
use ranging::twr::RangeMeasurement;

#[cfg(all(feature = "device-base-station", feature = "device-mobile-node"))]
compile_error!("enable only one of device-base-station or device-mobile-node");

#[cfg(not(any(feature = "device-base-station", feature = "device-mobile-node")))]
compile_error!("enable either device-base-station or device-mobile-node");

#[cfg(feature = "device-base-station")]
const LOCAL_ADDRESS: u16 = ranging::BASE_STATION_ADDRESS;
#[cfg(feature = "device-base-station")]
const PEER_ADDRESS: u16 = ranging::MOBILE_NODE_ADDRESS;
#[cfg(feature = "device-base-station")]
const RADIO_CONFIG: RadioConfig = board::BASE_STATION_RADIO;
#[cfg(feature = "device-base-station")]
const DEVICE_NAME: &str = "base_station";

#[cfg(feature = "device-mobile-node")]
const LOCAL_ADDRESS: u16 = ranging::MOBILE_NODE_ADDRESS;
#[cfg(feature = "device-mobile-node")]
const PEER_ADDRESS: u16 = ranging::BASE_STATION_ADDRESS;
#[cfg(feature = "device-mobile-node")]
const RADIO_CONFIG: RadioConfig = board::MOBILE_NODE_RADIO;
#[cfg(feature = "device-mobile-node")]
const DEVICE_NAME: &str = "mobile_node";

const RX_BUFFER_SIZE: usize = 64;
const FRAME_BUFFER_SIZE: usize = 64;
const RX_POLL_INTERVAL_US: u32 = 100;
const STAGE_TIMEOUT_UNITS: u64 = 63_897_600 * 5; // ~5 ms
#[cfg(feature = "device-mobile-node")]
const EXCHANGE_PERIOD_MS: u64 = 100;
#[cfg(feature = "device-mobile-node")]
const MAX_RETRIES: u8 = 2;

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    esp_println::println!("panic: {info}");
    loop {}
}

#[main]
fn main() -> ! {
    let config = esp_hal::Config::default()
        .with_cpu_clock(esp_hal::clock::CpuClock::max());
    let peripherals = esp_hal::init(config);

    let timer_group = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG0);
    let software_interrupts =
        esp_hal::interrupt::software::SoftwareInterruptControl::new(
            peripherals.SW_INTERRUPT,
        );
    esp_rtos::start(timer_group.timer0, software_interrupts.software_interrupt0);

    static EXECUTOR: static_cell::StaticCell<esp_rtos::embassy::Executor> =
        static_cell::StaticCell::new();
    let executor = EXECUTOR.init(esp_rtos::embassy::Executor::new());

    executor.run(|spawner| {
        spawner.spawn(
            ranging_task(
                peripherals.SPI2,
                peripherals.GPIO4,
                peripherals.GPIO18,
                peripherals.GPIO19,
                peripherals.GPIO23,
                peripherals.GPIO27,
            )
            .expect("ranging task already spawned"),
        );
    });
}

#[embassy_executor::task]
async fn ranging_task(
    spi2: esp_hal::peripherals::SPI2<'static>,
    gpio4: esp_hal::peripherals::GPIO4<'static>,
    gpio18: esp_hal::peripherals::GPIO18<'static>,
    gpio19: esp_hal::peripherals::GPIO19<'static>,
    gpio23: esp_hal::peripherals::GPIO23<'static>,
    gpio27: esp_hal::peripherals::GPIO27<'static>,
) {
    let mut delay = Delay::new();
    let mut reset = esp_hal::gpio::Output::new(
        gpio27,
        esp_hal::gpio::Level::High,
        esp_hal::gpio::OutputConfig::default(),
    );
    board::hardware_reset(&mut reset, &mut delay);

    let spi = esp_hal::spi::master::Spi::new(
        spi2,
        esp_hal::spi::master::Config::default()
            .with_frequency(esp_hal::time::Rate::from_mhz(4))
            .with_mode(esp_hal::spi::Mode::_2),
    )
    .unwrap()
    .with_sck(gpio18)
    .with_mosi(gpio23)
    .with_miso(gpio19);

    let cs = esp_hal::gpio::Output::new(
        gpio4,
        esp_hal::gpio::Level::High,
        esp_hal::gpio::OutputConfig::default(),
    );
    let spi_device = match ExclusiveDevice::new(spi, cs, Delay::new()) {
        Ok(device) => device,
        Err(_) => {
            esp_println::println!("device={DEVICE_NAME} status=spi_setup_error");
            loop {
                Timer::after(Duration::from_secs(1)).await;
            }
        }
    };

    let mut radio = Dw1000::new(spi_device, Delay::new());
    if let Err(error) = radio.init(&RADIO_CONFIG) {
        esp_println::println!(
            "device={DEVICE_NAME} status=init_error error={error:?}"
        );
        match radio.read_device_id() {
            Ok(id) => esp_println::println!(
                "device={DEVICE_NAME} status=device_id value=0x{id:08x}"
            ),
            Err(error) => esp_println::println!(
                "device={DEVICE_NAME} status=device_id_error error={error:?}"
            ),
        }
        loop {
            Timer::after(Duration::from_secs(1)).await;
        }
    }
    esp_println::println!("device={DEVICE_NAME} status=ready");

    let protocol_config = ProtocolConfig::new(
        LOCAL_ADDRESS,
        PEER_ADDRESS,
        // The antenna delay is programmed into the DW1000 hardware; do not
        // subtract it a second time in software.
        0,
    );

    #[cfg(feature = "device-mobile-node")]
    run_mobile(&mut radio, protocol_config).await;
    #[cfg(feature = "device-base-station")]
    run_base(&mut radio, protocol_config).await;
}

fn transmit<SPI, DELAY>(
    radio: &mut Dw1000<SPI, DELAY>,
    frame: &Frame,
    at: Option<u64>,
) -> Result<u64, ()>
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    let mut buffer = [0u8; FRAME_BUFFER_SIZE];
    let length = frame.encode(&mut buffer).map_err(|_| ())?;
    radio.send_frame(&buffer[..length], at).map_err(|_| ())
}

fn wait_for_frame<SPI, DELAY>(
    radio: &mut Dw1000<SPI, DELAY>,
) -> Result<Option<(Frame, u64)>, ()>
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    let start = radio.read_system_time().map_err(|_| ())?;
    let mut buffer = [0u8; RX_BUFFER_SIZE];
    loop {
        match radio.receive_frame(&mut buffer) {
            Ok(Some((length, rx_time))) => {
                if let Ok(frame) = Frame::decode(&buffer[..length]) {
                    return Ok(Some((frame, rx_time)));
                }
            }
            Ok(None) => {
                let now = radio.read_system_time().map_err(|_| ())?;
                if wrapping_diff(now, start) >= STAGE_TIMEOUT_UNITS {
                    return Ok(None);
                }
                radio.delay_us(RX_POLL_INTERVAL_US);
            }
            Err(_) => return Err(()),
        }
    }
}

#[cfg(feature = "device-mobile-node")]
fn attempt_mobile_exchange<SPI, DELAY>(
    radio: &mut Dw1000<SPI, DELAY>,
    initiator: &mut Initiator,
    sequence: u8,
) -> Result<RangeMeasurement, &'static str>
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    if !initiator.is_idle() {
        let _ = initiator.on_timeout();
    }
    let poll = match initiator.start(sequence) {
        Ok(Action::Send { frame, .. }) => frame,
        _ => return Err("poll_start"),
    };
    let poll_tx = match transmit(radio, &poll, None) {
        Ok(tx_time) => tx_time,
        Err(_) => {
            let _ = initiator.on_timeout();
            return Err("poll_tx");
        }
    };
    if initiator.on_tx_complete(poll_tx).is_err() {
        let _ = initiator.on_timeout();
        return Err("poll_tx_complete");
    }

    let (response_frame, response_rx) = match wait_for_frame(radio) {
        Ok(Some(response)) => response,
        _ => {
            let _ = initiator.on_timeout();
            return Err("response_timeout");
        }
    };
    let (mut final_frame, final_at) =
        match initiator.on_frame(&response_frame, response_rx) {
            Ok(Action::Send { frame, at }) => (frame, at),
            _ => {
                let _ = initiator.on_timeout();
                return Err("bad_response");
            }
        };
    // The DW1000 truncates a delayed-TX schedule to a 512-unit grid and adds
    // the TX antenna delay to the reported TX timestamp. Put that reported
    // timestamp in the Final frame so the responder computes ToF from the
    // same hardware time reference as the other timestamps.
    if let Some(scheduled) = final_at {
        let grid = scheduled & !0x1FF;
        let actual = ranging::timestamp::wrapped_add(
            grid,
            RADIO_CONFIG.antenna_delay as u64,
        );
        if let ranging::Message::Final {
            poll_tx,
            response_rx,
            ..
        } = final_frame.message
        {
            final_frame.message = ranging::Message::Final {
                poll_tx,
                response_rx,
                final_tx: actual,
            };
        }
    }
    let final_tx = match transmit(radio, &final_frame, final_at) {
        Ok(tx_time) => tx_time,
        Err(_) => {
            let _ = initiator.on_timeout();
            return Err("final_tx");
        }
    };
    if initiator.on_tx_complete(final_tx).is_err() {
        let _ = initiator.on_timeout();
        return Err("final_tx_complete");
    }

    let (report_frame, report_rx) = match wait_for_frame(radio) {
        Ok(Some(report)) => report,
        _ => {
            let _ = initiator.on_timeout();
            return Err("report_timeout");
        }
    };
    match initiator.on_frame(&report_frame, report_rx) {
        Ok(Action::Measurement(measurement)) => Ok(measurement),
        _ => {
            let _ = initiator.on_timeout();
            Err("range_error")
        }
    }
}

#[cfg(feature = "device-mobile-node")]
async fn run_mobile<SPI, DELAY>(
    radio: &mut Dw1000<SPI, DELAY>,
    config: ProtocolConfig,
) -> !
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    let mut initiator = Initiator::new(config);
    let mut sequence = 0u8;
    let mut retries = 0u8;

    loop {
        sequence = sequence.wrapping_add(1);
        match attempt_mobile_exchange(radio, &mut initiator, sequence) {
            Ok(measurement) => {
                retries = 0;
                esp_println::println!(
                    "device={DEVICE_NAME} seq={sequence} status=ok raw_tof_units={} corrected_tof_units={} raw_mm={} corrected_mm={}",
                    measurement.raw_tof_units,
                    measurement.corrected_tof_units,
                    measurement.raw_distance_mm,
                    measurement.corrected_distance_mm
                );
                Timer::after(Duration::from_millis(EXCHANGE_PERIOD_MS)).await;
            }
            Err(stage) => {
                if retries < MAX_RETRIES {
                    retries += 1;
                    esp_println::println!(
                        "device={DEVICE_NAME} seq={sequence} status=retry stage={stage} attempt={retries}"
                    );
                } else {
                    retries = 0;
                    esp_println::println!(
                        "device={DEVICE_NAME} seq={sequence} status=failed stage={stage}"
                    );
                    Timer::after(Duration::from_millis(EXCHANGE_PERIOD_MS)).await;
                }
            }
        }
    }
}

#[cfg(feature = "device-base-station")]
async fn run_base<SPI, DELAY>(
    radio: &mut Dw1000<SPI, DELAY>,
    config: ProtocolConfig,
) -> !
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    let mut responder = Responder::new(config);
    loop {
        match wait_for_frame(radio) {
            Ok(Some((frame, rx_time))) => {
                let sequence = frame.sequence;
                match responder.on_frame(&frame, rx_time) {
                    Ok(Some(Action::Send { frame: reply, at })) => {
                        let is_report = matches!(
                            reply.message,
                            ranging::Message::Report(_)
                        );
                        match transmit(radio, &reply, at) {
                            Ok(tx_time) => {
                                let _ = responder.on_tx_complete(tx_time);
                                if is_report {
                                    esp_println::println!(
                                        "device={DEVICE_NAME} seq={sequence} status=report_sent"
                                    );
                                }
                            }
                            Err(_) => {
                                let _ = responder.on_timeout();
                                esp_println::println!(
                                    "device={DEVICE_NAME} seq={sequence} status=tx_error"
                                );
                            }
                        }
                    }
                    Ok(Some(Action::Measurement(_))) => {}
                    Ok(None) => {}
                    Err(_) => {
                        let _ = responder.on_timeout();
                    }
                }
            }
            Ok(None) => {
                if !responder.is_idle() {
                    let _ = responder.on_timeout();
                }
            }
            Err(_) => {
                let _ = responder.on_timeout();
            }
        }
    }
}
