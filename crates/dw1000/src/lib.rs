#![no_std]

//! Minimal DW1000 driver for the starlight ranging prototype.
//!
//! The driver only depends on `embedded-hal` traits so it can be tested with
//! fake SPI and delay implementations on the host.

use embedded_hal::delay::DelayNs;
use embedded_hal::spi::{Operation, SpiDevice};

pub const DEVICE_ID: u32 = 0xDECA_0130;
/// Typical calibrated TX/RX antenna-delay register value.
pub const DEFAULT_ANTENNA_DELAY: u16 = 0x4000;
pub const TIMESTAMP_MASK: u64 = (1u64 << 40) - 1;

const REG_DEV_ID: u8 = 0x00;
const REG_PANADR: u8 = 0x03;
const REG_SYS_CFG: u8 = 0x04;
const REG_SYS_TIME: u8 = 0x06;
const REG_TX_FCTRL: u8 = 0x08;
const REG_TX_BUFFER: u8 = 0x09;
const REG_DX_TIME: u8 = 0x0A;
const REG_SYS_CTRL: u8 = 0x0D;
const REG_SYS_STATUS: u8 = 0x0F;
const REG_RX_FINFO: u8 = 0x10;
const REG_RX_BUFFER: u8 = 0x11;
const REG_RX_TIME: u8 = 0x15;
const REG_TX_TIME: u8 = 0x17;
const REG_TX_ANTD: u8 = 0x18;
const REG_CHAN_CTRL: u8 = 0x1F;
const REG_TX_POWER: u8 = 0x1E;
const REG_EC_CTRL: u8 = 0x24;
const REG_SFD_LENGTH: u8 = 0x21;
const REG_AGC_TUNE: u8 = 0x23;
const REG_DRX_TUNE: u8 = 0x27;
const REG_RF_TUNE: u8 = 0x28;
const REG_TC_PGDELAY: u8 = 0x2A;
const REG_FS_PLLTUNE: u8 = 0x2B;
const REG_OTP: u8 = 0x2D;
const REG_LDE: u8 = 0x2E;
const REG_PMSC_CTRL0: u8 = 0x36;

const SUB_OTP_ADDR: u16 = 0x04;
const SUB_OTP_CTRL: u16 = 0x06;
const SUB_OTP_RDAT: u16 = 0x0A;
const SUB_AGC_TUNE1: u16 = 0x04;
const SUB_AGC_TUNE2: u16 = 0x0C;
const SUB_FS_PLLCFG: u16 = 0x07;
const SUB_RF_RXCTRLH: u16 = 0x0B;
const SUB_RF_TXCTRL: u16 = 0x0C;
const SUB_TC_PGDELAY: u16 = 0x0B;
const SUB_FS_PLLTUNE: u16 = 0x0B;
const SUB_LDOTUNE: u16 = 0x30;
const SUB_LDE_CFG1: u16 = 0x0806;
const SUB_LDE_RXANTD: u16 = 0x1804;
const SUB_LDE_CFG2: u16 = 0x1806;
const SUB_DRX_SFDTOC: u16 = 0x20;
const SUB_DRX_TUNE0B: u16 = 0x02;
const SUB_DRX_TUNE1A: u16 = 0x04;
const SUB_DRX_TUNE1B: u16 = 0x06;
const SUB_DRX_TUNE2: u16 = 0x08;
const SUB_DRX_TUNE4H: u16 = 0x26;

const SYS_CFG_DIS_DRXB: u32 = 0x0000_1000;
const SYS_CFG_RXM110K: u32 = 0x0040_0000;
const SYS_CFG_FFEN: u32 = 0x0000_0001;
const SYS_CTRL_TXSTRT: u32 = 0x0000_0002;
const SYS_CTRL_TXDLYS: u32 = 0x0000_0004;
const SYS_CTRL_TRXOFF: u32 = 0x0000_0040;
const SYS_CTRL_RXENAB: u32 = 0x0000_0100;

const SYS_STATUS_TXFRS: u32 = 0x0080;
const SYS_STATUS_LDEDONE: u32 = 0x0400;
const SYS_STATUS_RXDFR: u32 = 0x2000;
const SYS_STATUS_RXFCG: u32 = 0x4000;

const MAX_FRAME_LEN: usize = 1023;
const TX_TIMEOUT_US: u32 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadioConfig {
    pub pan_id: u16,
    pub short_address: u16,
    pub antenna_delay: u16,
    pub channel: u8,
    pub prf_64mhz: bool,
    pub data_rate_6m8: bool,
    pub preamble_length: u16,
    pub pac_size: u8,
}

impl Default for RadioConfig {
    fn default() -> Self {
        Self {
            pan_id: 0,
            short_address: 0,
            antenna_delay: 0,
            channel: 5,
            prf_64mhz: true,
            data_rate_6m8: true,
            preamble_length: 128,
            pac_size: 8,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error<E> {
    Spi(E),
    BadDeviceId(u32),
    Timeout,
    FrameTooLong,
    FrameTooShort,
    ConfigUnsupported,
}

/// DW1000 `CHAN_CTRL` value for the configured channel/PRF.
///
/// Channel 5 at 64 MHz PRF uses IEEE 802.15.4 preamble code 12.
pub fn channel_control_value(config: &RadioConfig) -> Result<u32, Error<core::convert::Infallible>> {
    if config.channel != 5 || !config.prf_64mhz {
        return Err(Error::ConfigUnsupported);
    }
    let channel = config.channel as u32;
    let preamble_code = 12u32;
    let prf = 2u32; // 64 MHz PRF
    Ok((channel & 0x0F)
        | ((channel & 0x0F) << 4)
        | (prf << 18)
        | (preamble_code << 22)
        | (preamble_code << 27))
}

fn preamble_length_code(preamble_length: u16) -> Result<u32, Error<core::convert::Infallible>> {
    match preamble_length {
        64 => Ok(0b0100),
        128 => Ok(0b0101),
        256 => Ok(0b0110),
        512 => Ok(0b0111),
        1024 => Ok(0b1000),
        _ => Err(Error::ConfigUnsupported),
    }
}

/// DW1000 `TX_FCTRL` value for one frame.
///
/// `frame_len` is the length of the MAC frame without its 2-octet CRC; the
/// DW1000 appends the CRC and expects the frame length field to include it.
pub fn tx_fctrl_value(frame_len: u16, config: &RadioConfig) -> Result<u32, Error<core::convert::Infallible>> {
    let wire_len = frame_len as u32 + 2;
    if frame_len == 0 || wire_len as usize > MAX_FRAME_LEN {
        return Err(Error::FrameTooLong);
    }
    if !config.data_rate_6m8 || !config.prf_64mhz {
        return Err(Error::ConfigUnsupported);
    }
    let txbr = 2u32; // 6.8 Mbps
    let txprf = 2u32; // 64 MHz PRF
    let plen = preamble_length_code(config.preamble_length)?;
    let txpsr = (plen & 0b1100) >> 2;
    let pe = plen & 0b0011;
    Ok((wire_len & 0x3FF)
        | (txbr << 13)
        | (1 << 15) // TR: ranging frame
        | (txprf << 16)
        | (txpsr << 18)
        | (pe << 20))
}

fn drx_tune2_value(pac_size: u8) -> Result<u32, Error<core::convert::Infallible>> {
    match pac_size {
        8 => Ok(0x313B_006B),
        16 => Ok(0x333B_00BE),
        32 => Ok(0x353B_015E),
        64 => Ok(0x373B_0296),
        _ => Err(Error::ConfigUnsupported),
    }
}

fn u40_to_bytes(value: u64) -> [u8; 5] {
    let value = value & TIMESTAMP_MASK;
    [
        value as u8,
        (value >> 8) as u8,
        (value >> 16) as u8,
        (value >> 24) as u8,
        (value >> 32) as u8,
    ]
}

fn bytes_to_u40(bytes: [u8; 5]) -> u64 {
    (bytes[0] as u64)
        | ((bytes[1] as u64) << 8)
        | ((bytes[2] as u64) << 16)
        | ((bytes[3] as u64) << 24)
        | ((bytes[4] as u64) << 32)
}

pub struct Dw1000<SPI, DELAY> {
    spi: SPI,
    delay: DELAY,
    config: RadioConfig,
}

impl<SPI, DELAY> Dw1000<SPI, DELAY>
where
    SPI: SpiDevice,
    DELAY: DelayNs,
{
    pub fn new(spi: SPI, delay: DELAY) -> Self {
        Self {
            spi,
            delay,
            config: RadioConfig::default(),
        }
    }

    fn header(reg: u8, sub: Option<u16>, write: bool) -> ([u8; 3], usize) {
        let mut header = [0u8; 3];
        let sub_id = sub.unwrap_or(0);
        header[0] = ((write as u8) << 7)
            | (((sub_id > 0) as u8) << 6)
            | (reg & 0x3F);
        if sub_id == 0 {
            return (header, 1);
        }
        let extended = sub_id > 127;
        header[1] = ((extended as u8) << 7) | (sub_id as u8 & 0x7F);
        if !extended {
            return (header, 2);
        }
        header[2] = ((sub_id & 0x7F80) >> 7) as u8;
        (header, 3)
    }

    fn read_reg(
        &mut self,
        reg: u8,
        sub: Option<u16>,
        data: &mut [u8],
    ) -> Result<(), Error<SPI::Error>> {
        let (header, header_len) = Self::header(reg, sub, false);
        self.spi
            .transaction(&mut [
                Operation::Write(&header[..header_len]),
                Operation::Read(data),
            ])
            .map_err(Error::Spi)
    }

    fn write_reg(
        &mut self,
        reg: u8,
        sub: Option<u16>,
        data: &[u8],
    ) -> Result<(), Error<SPI::Error>> {
        let (header, header_len) = Self::header(reg, sub, true);
        self.spi
            .transaction(&mut [
                Operation::Write(&header[..header_len]),
                Operation::Write(data),
            ])
            .map_err(Error::Spi)
    }

    fn read_u8(&mut self, reg: u8, sub: Option<u16>) -> Result<u8, Error<SPI::Error>> {
        let mut bytes = [0u8; 1];
        self.read_reg(reg, sub, &mut bytes)?;
        Ok(bytes[0])
    }

    fn read_u16(&mut self, reg: u8, sub: Option<u16>) -> Result<u16, Error<SPI::Error>> {
        let mut bytes = [0u8; 2];
        self.read_reg(reg, sub, &mut bytes)?;
        Ok(u16::from_le_bytes(bytes))
    }

    fn read_u32(&mut self, reg: u8, sub: Option<u16>) -> Result<u32, Error<SPI::Error>> {
        let mut bytes = [0u8; 4];
        self.read_reg(reg, sub, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn write_u8(
        &mut self,
        reg: u8,
        sub: Option<u16>,
        value: u8,
    ) -> Result<(), Error<SPI::Error>> {
        self.write_reg(reg, sub, &[value])
    }

    fn write_u16(
        &mut self,
        reg: u8,
        sub: Option<u16>,
        value: u16,
    ) -> Result<(), Error<SPI::Error>> {
        self.write_reg(reg, sub, &value.to_le_bytes())
    }

    fn write_u32(
        &mut self,
        reg: u8,
        sub: Option<u16>,
        value: u32,
    ) -> Result<(), Error<SPI::Error>> {
        self.write_reg(reg, sub, &value.to_le_bytes())
    }

    fn read_u40(&mut self, reg: u8, sub: Option<u16>) -> Result<u64, Error<SPI::Error>> {
        let mut bytes = [0u8; 5];
        self.read_reg(reg, sub, &mut bytes)?;
        Ok(bytes_to_u40(bytes))
    }

    fn write_u40(
        &mut self,
        reg: u8,
        sub: Option<u16>,
        value: u64,
    ) -> Result<(), Error<SPI::Error>> {
        let bytes = u40_to_bytes(value);
        self.write_reg(reg, sub, &bytes)
    }

    pub fn read_device_id(&mut self) -> Result<u32, Error<SPI::Error>> {
        self.read_u32(REG_DEV_ID, None)
    }

    fn otp_read(&mut self, address: u16) -> Result<u32, Error<SPI::Error>> {
        self.write_u16(REG_OTP, Some(SUB_OTP_ADDR), address)?;
        let ctrl = self.read_u16(REG_OTP, Some(SUB_OTP_CTRL))?;
        self.write_u16(REG_OTP, Some(SUB_OTP_CTRL), ctrl | 0x0003)?;
        let mut waited = 0u32;
        loop {
            let ctrl = self.read_u16(REG_OTP, Some(SUB_OTP_CTRL))?;
            if ctrl & 0x0002 == 0 {
                break;
            }
            if waited >= 20_000 {
                return Err(Error::Timeout);
            }
            self.delay.delay_us(100);
            waited += 100;
        }
        self.read_u32(REG_OTP, Some(SUB_OTP_RDAT))
    }

    fn load_lde_microcode(&mut self) -> Result<(), Error<SPI::Error>> {
        let pmsc = self.read_u32(REG_PMSC_CTRL0, None)?;
        self.write_u32(REG_PMSC_CTRL0, None, (pmsc & !0x3) | 0x1)?;
        let ctrl = self.read_u16(REG_OTP, Some(SUB_OTP_CTRL))?;
        self.write_u16(REG_OTP, Some(SUB_OTP_CTRL), ctrl | (1 << 15))?;
        let mut waited = 0u32;
        loop {
            let ctrl = self.read_u16(REG_OTP, Some(SUB_OTP_CTRL))?;
            if ctrl & (1 << 15) == 0 {
                break;
            }
            if waited >= 20_000 {
                return Err(Error::Timeout);
            }
            self.delay.delay_us(100);
            waited += 100;
        }
        self.write_u32(REG_PMSC_CTRL0, None, pmsc & !0x3)
    }

    fn load_ldotune(&mut self) -> Result<(), Error<SPI::Error>> {
        let low = self.otp_read(0x004)?;
        if low == 0 {
            return Ok(());
        }
        let high = self.otp_read(0x005)?;
        let ldotune = (low as u64) | ((high as u64) << 32);
        let bytes = ldotune.to_le_bytes();
        self.write_reg(REG_RF_TUNE, Some(SUB_LDOTUNE), &bytes[..5])
    }

    fn configure_radio_tuning(&mut self, config: &RadioConfig) -> Result<(), Error<SPI::Error>> {
        if config.channel != 5 || !config.prf_64mhz || !config.data_rate_6m8 {
            return Err(Error::ConfigUnsupported);
        }
        let drx_tune2 = match drx_tune2_value(config.pac_size) {
            Ok(value) => value,
            Err(Error::ConfigUnsupported) => return Err(Error::ConfigUnsupported),
            Err(_) => unreachable!(),
        };
        let drx_tune1b = if config.preamble_length == 64 { 0x0010u16 } else { 0x0020u16 };
        let drx_tune4h = if config.preamble_length == 64 { 0x0010u16 } else { 0x0028u16 };
        let sfd_timeout = config.preamble_length + 1 + 8 - config.pac_size as u16;

        // User manual section 2.5.5 tuning and channel-5 recommended values.
        self.write_u16(REG_AGC_TUNE, Some(SUB_AGC_TUNE1), 0x8870)?;
        self.write_u32(REG_AGC_TUNE, Some(SUB_AGC_TUNE2), 0x2502_A907)?;
        let lde_cfg1 = self.read_u8(REG_LDE, Some(SUB_LDE_CFG1))?;
        self.write_u8(REG_LDE, Some(SUB_LDE_CFG1), (lde_cfg1 & !0x1F) | 0x0D)?;
        self.write_u16(REG_LDE, Some(SUB_LDE_CFG2), 0x1607)?;
        self.write_u32(REG_TX_POWER, None, 0x0E08_2848)?;

        self.write_reg(REG_RF_TUNE, Some(SUB_RF_RXCTRLH), &[0xD8])?;
        self.write_reg(REG_RF_TUNE, Some(SUB_RF_TXCTRL), &[0xE0, 0x3F, 0x1E])?;
        self.write_u8(REG_TC_PGDELAY, Some(SUB_TC_PGDELAY), 0xC0)?;
        self.write_u32(REG_FS_PLLTUNE, Some(SUB_FS_PLLCFG), 0x0800_041D)?;
        self.write_u8(REG_FS_PLLTUNE, Some(SUB_FS_PLLTUNE), 0xBE)?;

        self.load_lde_microcode()?;
        self.load_ldotune()?;

        self.write_u16(REG_DRX_TUNE, Some(SUB_DRX_TUNE0B), 0x0001)?;
        self.write_u16(REG_DRX_TUNE, Some(SUB_DRX_TUNE1A), 0x008D)?;
        self.write_u16(REG_DRX_TUNE, Some(SUB_DRX_TUNE1B), drx_tune1b)?;
        self.write_u32(REG_DRX_TUNE, Some(SUB_DRX_TUNE2), drx_tune2)?;
        self.write_u16(REG_DRX_TUNE, Some(SUB_DRX_TUNE4H), drx_tune4h)?;
        self.write_u16(REG_DRX_TUNE, Some(SUB_DRX_SFDTOC), sfd_timeout)?;
        self.write_u8(REG_SFD_LENGTH, None, 8)?;
        Ok(())
    }

    pub fn init(&mut self, config: &RadioConfig) -> Result<(), Error<SPI::Error>> {
        let device_id = self.read_device_id()?;
        if device_id != DEVICE_ID {
            return Err(Error::BadDeviceId(device_id));
        }
        self.config = *config;

        self.configure_radio_tuning(config)?;

        let panadr = ((config.pan_id as u32) << 16) | config.short_address as u32;
        self.write_u32(REG_PANADR, None, panadr)?;

        let mut sys_cfg = self.read_u32(REG_SYS_CFG, None)?;
        sys_cfg &= !SYS_CFG_FFEN;
        sys_cfg &= !SYS_CFG_RXM110K;
        sys_cfg |= SYS_CFG_DIS_DRXB;
        self.write_u32(REG_SYS_CFG, None, sys_cfg)?;

        let channel_control = match channel_control_value(config) {
            Ok(value) => value,
            Err(Error::ConfigUnsupported) => return Err(Error::ConfigUnsupported),
            Err(_) => unreachable!(),
        };
        self.write_u32(REG_CHAN_CTRL, None, channel_control)?;

        let ec_ctrl = self.read_u32(REG_EC_CTRL, None)?;
        self.write_u32(REG_EC_CTRL, None, ec_ctrl | 0x0000_0004)?;

        self.write_u16(REG_TX_ANTD, None, DEFAULT_ANTENNA_DELAY)?;
        self.write_u16(
            REG_LDE,
            Some(SUB_LDE_RXANTD),
            DEFAULT_ANTENNA_DELAY,
        )?;

        self.clear_status()?;
        self.enable_receive()?;
        Ok(())
    }

    pub fn read_system_time(&mut self) -> Result<u64, Error<SPI::Error>> {
        Ok(self.read_u40(REG_SYS_TIME, None)? & TIMESTAMP_MASK)
    }

    pub fn delay_us(&mut self, microseconds: u32) {
        self.delay.delay_us(microseconds);
    }

    fn clear_status(&mut self) -> Result<(), Error<SPI::Error>> {
        self.write_u32(REG_SYS_STATUS, None, 0xFFFF_FFFF)
    }

    fn enable_receive(&mut self) -> Result<(), Error<SPI::Error>> {
        self.write_u32(REG_SYS_CTRL, None, SYS_CTRL_RXENAB)
    }

    fn wait_status(
        &mut self,
        mask: u32,
        timeout_us: u32,
    ) -> Result<u32, Error<SPI::Error>> {
        let mut waited = 0u32;
        loop {
            let status = self.read_u32(REG_SYS_STATUS, None)?;
            if status & mask != 0 {
                return Ok(status);
            }
            if waited >= timeout_us {
                return Err(Error::Timeout);
            }
            let step = 100u32.min(timeout_us - waited);
            self.delay.delay_us(step);
            waited += step;
        }
    }

    /// Send one frame and return its 40-bit TX timestamp.
    ///
    /// If `at` is `Some(local_time)`, the frame is scheduled with delayed TX.
    pub fn send_frame(
        &mut self,
        frame: &[u8],
        at: Option<u64>,
    ) -> Result<u64, Error<SPI::Error>> {
        if frame.is_empty() {
            return Err(Error::FrameTooShort);
        }
        if frame.len() > MAX_FRAME_LEN {
            return Err(Error::FrameTooLong);
        }

        self.write_reg(REG_TX_BUFFER, None, frame)?;
        let tx_fctrl = match tx_fctrl_value(frame.len() as u16, &self.config) {
            Ok(value) => value,
            Err(Error::FrameTooLong) => return Err(Error::FrameTooLong),
            Err(Error::ConfigUnsupported) => return Err(Error::ConfigUnsupported),
            Err(_) => unreachable!(),
        };
        let mut tx_bytes = [0u8; 5];
        tx_bytes[..4].copy_from_slice(&tx_fctrl.to_le_bytes());
        self.write_reg(REG_TX_FCTRL, None, &tx_bytes)?;
        self.clear_status()?;

        // TXSTRT is ignored while the receiver is enabled; force the
        // transceiver into the off/idle state before starting TX.
        self.write_u32(REG_SYS_CTRL, None, SYS_CTRL_TRXOFF)?;
        let control = if let Some(at) = at {
            self.write_u40(REG_DX_TIME, None, at)?;
            SYS_CTRL_TXSTRT | SYS_CTRL_TXDLYS
        } else {
            SYS_CTRL_TXSTRT
        };
        self.write_u32(REG_SYS_CTRL, None, control)?;

        self.wait_status(SYS_STATUS_TXFRS, TX_TIMEOUT_US)?;
        let tx_time = self.read_u40(REG_TX_TIME, None)? & TIMESTAMP_MASK;
        self.clear_status()?;
        self.enable_receive()?;
        Ok(tx_time)
    }

    /// Read a received frame if one is ready.
    ///
    /// `buffer` must be large enough for the MAC frame including the 2-byte
    /// FCS; the returned length excludes the FCS.
    pub fn receive_frame(
        &mut self,
        buffer: &mut [u8],
    ) -> Result<Option<(usize, u64)>, Error<SPI::Error>> {
        let status = self.read_u32(REG_SYS_STATUS, None)?;
        if status & SYS_STATUS_RXDFR == 0 {
            return Ok(None);
        }
        if status & (SYS_STATUS_RXFCG | SYS_STATUS_LDEDONE)
            != (SYS_STATUS_RXFCG | SYS_STATUS_LDEDONE)
        {
            return Ok(None);
        }

        let info = self.read_u32(REG_RX_FINFO, None)?;
        let raw_len = (info & 0x3FF) as usize;
        if raw_len < 2 {
            self.clear_status()?;
            self.enable_receive()?;
            return Err(Error::FrameTooShort);
        }
        if raw_len > buffer.len() {
            self.clear_status()?;
            self.enable_receive()?;
            return Err(Error::FrameTooLong);
        }

        self.read_reg(REG_RX_BUFFER, None, &mut buffer[..raw_len])?;
        let rx_time = self.read_u40(REG_RX_TIME, None)? & TIMESTAMP_MASK;
        self.clear_status()?;
        self.enable_receive()?;
        Ok(Some((raw_len - 2, rx_time)))
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::collections::VecDeque;
    use std::vec::Vec;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    struct MockError;

    struct MockSpi {
        written: Vec<u8>,
        response: VecDeque<u8>,
    }

    impl MockSpi {
        fn new(response: &[u8]) -> Self {
            Self {
                written: Vec::new(),
                response: response.iter().copied().collect(),
            }
        }
    }

    impl embedded_hal::spi::Error for MockError {
        fn kind(&self) -> embedded_hal::spi::ErrorKind {
            embedded_hal::spi::ErrorKind::Other
        }
    }

    impl embedded_hal::spi::ErrorType for MockSpi {
        type Error = MockError;
    }

    impl SpiDevice for MockSpi {
        fn transaction(
            &mut self,
            operations: &mut [Operation<'_, u8>],
        ) -> Result<(), Self::Error> {
            for operation in operations {
                match operation {
                    Operation::Write(bytes) => self.written.extend_from_slice(bytes),
                    Operation::Read(buf) => {
                        for byte in buf.iter_mut() {
                            *byte = self.response.pop_front().unwrap_or(0);
                        }
                    }
                    Operation::Transfer(read_buf, write_bytes) => {
                        self.written.extend_from_slice(write_bytes);
                        for byte in read_buf.iter_mut() {
                            *byte = self.response.pop_front().unwrap_or(0);
                        }
                    }
                    Operation::TransferInPlace(buf) => {
                        self.written.extend_from_slice(buf);
                        for byte in buf.iter_mut() {
                            *byte = self.response.pop_front().unwrap_or(0);
                        }
                    }
                    _ => {}
                }
            }
            Ok(())
        }
    }

    struct MockDelay;

    impl DelayNs for MockDelay {
        fn delay_ns(&mut self, _ns: u32) {}
    }

    #[test]
    fn reads_device_id_with_read_header() {
        let mut radio = Dw1000::new(
            MockSpi::new(&[0x30, 0x01, 0xCA, 0xDE]),
            MockDelay,
        );
        assert_eq!(radio.read_device_id(), Ok(DEVICE_ID));
        assert_eq!(radio.spi.written, Vec::from([0x00]));
    }

    #[test]
    fn writes_plain_and_extended_subaddressed_registers() {
        let mut radio = Dw1000::new(MockSpi::new(&[]), MockDelay);
        radio.write_u16(0x03, None, 0x1234).unwrap();
        radio.write_u16(0x23, Some(SUB_AGC_TUNE1), 0x8870).unwrap();
        radio
            .write_u16(0x2E, Some(SUB_LDE_RXANTD), 0x0040)
            .unwrap();
        let mock = radio.spi;
        assert_eq!(
            mock.written,
            Vec::from([
                0x83, 0x34, 0x12,
                0xE3, 0x04, 0x70, 0x88,
                0xEE, 0x84, 0x30, 0x40, 0x00,
            ])
        );
    }

    #[test]
    fn radio_profile_values_are_deterministic() {
        let config = RadioConfig::default();
        assert_eq!(channel_control_value(&config), Ok(0x6308_0055));
        assert_eq!(
            tx_fctrl_value(10, &config),
            Ok(12 | (2 << 13) | (1 << 15) | (2 << 16) | (1 << 18) | (1 << 20))
        );
        assert_eq!(tx_fctrl_value(0, &config), Err(Error::FrameTooLong));
    }

    #[test]
    fn init_checks_device_id_and_configures_registers() {
        let mut radio = Dw1000::new(
            MockSpi::new(&[0x30, 0x01, 0xCA, 0xDE]),
            MockDelay,
        );
        let config = RadioConfig {
            pan_id: 0xF00D,
            short_address: 0x0002,
            antenna_delay: 0x1234,
            ..RadioConfig::default()
        };
        assert_eq!(radio.init(&config), Ok(()));
        let written = radio.spi.written;
        assert!(written
            .windows(5)
            .any(|w| w == [0x9F, 0x55, 0x00, 0x08, 0x63])); // CHAN_CTRL
        assert!(written
            .windows(5)
            .any(|w| w == [0x84, 0x00, 0x10, 0x00, 0x00])); // SYS_CFG dis_drxb
        assert!(written
            .windows(5)
            .any(|w| w == [0x83, 0x02, 0x00, 0x0D, 0xF0])); // PANADR
        assert!(written
            .windows(5)
            .any(|w| w == [0xEE, 0x84, 0x30, 0x00, 0x40])); // LDE_RXANTD
        assert!(written
            .windows(4)
            .any(|w| w == [0xE7, 0x20, 0x81, 0x00])); // DRX_SFDTOC = 129
    }

    #[test]
    fn init_rejects_wrong_device_id() {
        let mut radio = Dw1000::new(
            MockSpi::new(&[0x00, 0x00, 0x00, 0x00]),
            MockDelay,
        );
        assert_eq!(
            radio.init(&RadioConfig::default()),
            Err(Error::BadDeviceId(0))
        );
    }

    #[test]
    fn u40_encoding_round_trips() {
        for value in [0u64, 1, 0x12_3456_789A, TIMESTAMP_MASK] {
            assert_eq!(bytes_to_u40(u40_to_bytes(value)), value);
        }
    }

    #[test]
    fn send_frame_immediate_returns_tx_timestamp() {
        let tx_timestamp = 0x00_00AB_CDEFu64;
        let mut response = Vec::from([0x80u8, 0x00, 0x00, 0x00]);
        response.extend_from_slice(&u40_to_bytes(tx_timestamp));
        let mut radio = Dw1000::new(MockSpi::new(&response), MockDelay);
        let tx_time = radio.send_frame(&[0x11, 0x22, 0x33], None).unwrap();
        assert_eq!(tx_time, tx_timestamp);
        let written = radio.spi.written;
        assert_eq!(written[0], 0x89); // TX_BUFFER write header
        assert_eq!(&written[1..4], &[0x11, 0x22, 0x33]);
        assert!(written
            .windows(5)
            .any(|window| window == [0x8D, 0x40, 0x00, 0x00, 0x00])); // TRXOFF before TX
        assert!(written
            .windows(5)
            .any(|window| window == [0x8D, 0x02, 0x00, 0x00, 0x00])); // TXSTRT
        assert!(written
            .windows(5)
            .any(|window| window == [0x8D, 0x00, 0x01, 0x00, 0x00])); // RXENAB after TX
    }

    #[test]
    fn send_frame_delayed_writes_dx_time_before_start() {
        let tx_timestamp = 0x00_0012_3456u64;
        let mut response = Vec::from([0x80u8, 0x00, 0x00, 0x00]);
        response.extend_from_slice(&u40_to_bytes(tx_timestamp));
        let mut radio = Dw1000::new(MockSpi::new(&response), MockDelay);
        let scheduled = 0x00_0001_2340u64;
        let tx_time = radio.send_frame(&[0x42], Some(scheduled)).unwrap();
        assert_eq!(tx_time, tx_timestamp);
        let written = radio.spi.written;
        assert!(written
            .windows(6)
            .any(|window| window == [0x8A, 0x40, 0x23, 0x01, 0x00, 0x00]));
    }

    #[test]
    fn receive_frame_strips_fcs_and_returns_rx_timestamp() {
        let rx_timestamp = 0x00_00FE_DCBAu64;
        let raw_len = 12u32; // 10-byte MAC frame plus 2-byte FCS
        let mut response = Vec::from([0x00u8, 0x64, 0x00, 0x00]); // RXFCG|RXDFR|LDEDONE
        response.extend_from_slice(&raw_len.to_le_bytes());
        response.extend_from_slice(&[
            0x41, 0x98, 0x01, 0x0D, 0xF0, 0x02, 0x00, 0x01, 0x00, 0x10, 0xAA, 0xBB,
        ]);
        response.extend_from_slice(&u40_to_bytes(rx_timestamp));
        let mut radio = Dw1000::new(MockSpi::new(&response), MockDelay);
        let mut buffer = [0u8; 32];
        let received = radio.receive_frame(&mut buffer).unwrap();
        assert_eq!(received, Some((10, rx_timestamp)));
        assert_eq!(&buffer[..10], &[0x41, 0x98, 0x01, 0x0D, 0xF0, 0x02, 0x00, 0x01, 0x00, 0x10]);
    }

    #[test]
    fn receive_frame_returns_none_without_rx_good() {
        let mut radio = Dw1000::new(MockSpi::new(&[0, 0, 0, 0]), MockDelay);
        let mut buffer = [0u8; 32];
        assert_eq!(radio.receive_frame(&mut buffer), Ok(None));
    }
}
