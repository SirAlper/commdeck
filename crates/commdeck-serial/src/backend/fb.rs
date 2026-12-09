//! The `fb` backend: wjwwood/serial through the committed ferrobridge bridge and the facade.

use std::time::Duration;

use crate::generated::{
    self, PortList, Serial, Timeout, bytesize_t, flowcontrol_t, parity_t, stopbits_t,
};
use crate::{
    DataBits, ErrorKind, FlowControl, Parity, PortDescription, Result, SerialConfig, SerialError,
    StopBits,
};

/// An open port. Not `Send`: the C++ object stays on the thread that created it (ADR-0001).
pub(crate) struct Port {
    serial: Serial,
}

impl Port {
    /// Opens the port: wjwwood/serial's constructor opens it when given a path.
    pub(crate) fn open(config: &SerialConfig) -> Result<Port> {
        let timeout = Timeout::simpleTimeout(timeout_ms(config.read_timeout)).map_err(error)?;
        let serial = Serial::new(
            &config.path,
            config.baud_rate,
            timeout,
            bytesize(config.data_bits),
            parity(config.parity),
            stopbits(config.stop_bits),
            flowcontrol(config.flow_control),
        )
        .map_err(error)?;
        Ok(Port { serial })
    }

    pub(crate) fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        let len = buf.len().min(u32::MAX as usize);
        // FB-015: the facade's free functions take `Pin<&mut ffi::Serial>`, not the wrapper.
        let n = generated::read_into(self.serial.pin_mut(), &mut buf[..len]).map_err(error)?;
        Ok(n as usize)
    }

    pub(crate) fn write_all(&mut self, mut data: &[u8]) -> Result<()> {
        while !data.is_empty() {
            let len = data.len().min(u32::MAX as usize);
            let n = generated::write_bytes(self.serial.pin_mut(), &data[..len]).map_err(error)?
                as usize;
            if n == 0 {
                return Err(SerialError::new(ErrorKind::Io, "serial write timed out"));
            }
            data = &data[n..];
        }
        Ok(())
    }

    pub(crate) fn bytes_available(&mut self) -> Result<usize> {
        let n = generated::bytes_available(self.serial.pin_mut()).map_err(error)?;
        Ok(n as usize)
    }
}

/// The serial ports wjwwood/serial finds (through the facade's `PortList`, FB-006).
pub(crate) fn list_ports() -> Result<Vec<PortDescription>> {
    let list = PortList::new().map_err(error)?;
    (0..list.size().map_err(error)?)
        .map(|i| {
            Ok(PortDescription {
                path: list.port(i).map_err(error)?,
                description: list.description(i).map_err(error)?,
                hardware_id: list.hardware_id(i).map_err(error)?,
            })
        })
        .collect()
}

pub(crate) fn bytesize(bits: DataBits) -> bytesize_t {
    match bits {
        DataBits::Five => bytesize_t::fivebits,
        DataBits::Six => bytesize_t::sixbits,
        DataBits::Seven => bytesize_t::sevenbits,
        DataBits::Eight => bytesize_t::eightbits,
    }
}

pub(crate) fn parity(parity: Parity) -> parity_t {
    match parity {
        Parity::None => parity_t::parity_none,
        Parity::Odd => parity_t::parity_odd,
        Parity::Even => parity_t::parity_even,
        Parity::Mark => parity_t::parity_mark,
        Parity::Space => parity_t::parity_space,
    }
}

pub(crate) fn stopbits(bits: StopBits) -> stopbits_t {
    match bits {
        StopBits::One => stopbits_t::stopbits_one,
        StopBits::OnePointFive => stopbits_t::stopbits_one_point_five,
        StopBits::Two => stopbits_t::stopbits_two,
    }
}

pub(crate) fn flowcontrol(flow: FlowControl) -> flowcontrol_t {
    match flow {
        FlowControl::None => flowcontrol_t::flowcontrol_none,
        FlowControl::Software => flowcontrol_t::flowcontrol_software,
        FlowControl::Hardware => flowcontrol_t::flowcontrol_hardware,
    }
}

/// The read timeout in whole milliseconds, as `serial::Timeout::simpleTimeout` takes it.
pub(crate) fn timeout_ms(timeout: Duration) -> u32 {
    u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX)
}

/// The start of the text wjwwood/serial throws when `open(2)` fails with `ENOENT`
/// (`THROW (IOException, errno)` in `impl/unix.cc`, formatted by `IOException`).
const ENOENT_PREFIX: &str = "IO Exception (2):";

/// Maps a ferrobridge error to a [`SerialError`], keeping its text.
///
/// ferrobridge passes only `what()` of a C++ exception, not its class (FB-022), so a missing port
/// is recognised by the text wjwwood/serial formats for `ENOENT`.
pub(crate) fn error(error: ferrobridge::Error) -> SerialError {
    let kind = match &error {
        ferrobridge::Error::Cpp { message, .. } if message.starts_with(ENOENT_PREFIX) => {
            ErrorKind::NotFound
        }
        ferrobridge::Error::Cpp { .. } => ErrorKind::Io,
        _ => ErrorKind::Backend,
    };
    SerialError::new(kind, error.to_string())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn data_bits_map_to_bytesize() {
        assert_eq!(bytesize(DataBits::Five), bytesize_t::fivebits);
        assert_eq!(bytesize(DataBits::Six), bytesize_t::sixbits);
        assert_eq!(bytesize(DataBits::Seven), bytesize_t::sevenbits);
        assert_eq!(bytesize(DataBits::Eight), bytesize_t::eightbits);
    }

    #[test]
    fn parity_maps_to_parity_t() {
        assert_eq!(parity(Parity::None), parity_t::parity_none);
        assert_eq!(parity(Parity::Odd), parity_t::parity_odd);
        assert_eq!(parity(Parity::Even), parity_t::parity_even);
        assert_eq!(parity(Parity::Mark), parity_t::parity_mark);
        assert_eq!(parity(Parity::Space), parity_t::parity_space);
    }

    #[test]
    fn stop_bits_map_to_stopbits_t() {
        assert_eq!(stopbits(StopBits::One), stopbits_t::stopbits_one);
        assert_eq!(
            stopbits(StopBits::OnePointFive),
            stopbits_t::stopbits_one_point_five
        );
        assert_eq!(stopbits(StopBits::Two), stopbits_t::stopbits_two);
    }

    #[test]
    fn flow_control_maps_to_flowcontrol_t() {
        assert_eq!(
            flowcontrol(FlowControl::None),
            flowcontrol_t::flowcontrol_none
        );
        assert_eq!(
            flowcontrol(FlowControl::Software),
            flowcontrol_t::flowcontrol_software
        );
        assert_eq!(
            flowcontrol(FlowControl::Hardware),
            flowcontrol_t::flowcontrol_hardware
        );
    }

    #[test]
    fn timeouts_are_whole_milliseconds_clamped_to_u32() {
        assert_eq!(timeout_ms(Duration::from_millis(20)), 20);
        assert_eq!(timeout_ms(Duration::from_micros(20_900)), 20);
        assert_eq!(timeout_ms(Duration::ZERO), 0);
        assert_eq!(timeout_ms(Duration::from_secs(u64::MAX)), u32::MAX);
    }

    #[test]
    fn a_missing_port_is_not_found_and_keeps_the_cpp_text() {
        // The text wjwwood/serial throws for ENOENT (M0 T0.4).
        let message = "IO Exception (2): No such file or directory, file vendor/serial/src/impl/unix.cc, line 151.";
        let error = error(ferrobridge::Error::Cpp {
            item: "serial::Serial::Serial",
            message: message.into(),
        });
        assert_eq!(error.kind(), ErrorKind::NotFound);
        assert_eq!(
            error.message(),
            format!("serial::Serial::Serial: {message}")
        );
    }

    #[test]
    fn other_cpp_exceptions_are_io_errors() {
        let error = error(ferrobridge::Error::Cpp {
            item: "commdeck_serial::read_into",
            message: "Serial::read".into(),
        });
        assert_eq!(error.kind(), ErrorKind::Io);
    }

    #[test]
    fn non_exception_errors_are_backend_errors() {
        let error = error(ferrobridge::Error::NullPointer {
            item: "serial::Serial::Serial",
        });
        assert_eq!(error.kind(), ErrorKind::Backend);
    }
}
