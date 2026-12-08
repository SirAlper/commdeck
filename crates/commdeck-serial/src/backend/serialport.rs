//! The `serialport` backend: the pure Rust `serialport` crate.

use std::io::{Read, Write};

use crate::{
    DataBits, ErrorKind, FlowControl, Parity, PortDescription, Result, SerialConfig, SerialError,
    StopBits,
};

/// An open port.
pub(crate) struct Port {
    port: Box<dyn serialport::SerialPort>,
}

impl Port {
    pub(crate) fn open(config: &SerialConfig) -> Result<Port> {
        let port = serialport::new(&config.path, config.baud_rate)
            .data_bits(data_bits(config.data_bits))
            .parity(parity(config.parity)?)
            .stop_bits(stop_bits(config.stop_bits)?)
            .flow_control(flow_control(config.flow_control))
            .timeout(config.read_timeout)
            .open()
            .map_err(error)?;
        Ok(Port { port })
    }

    /// A read that times out is `Ok(0)`, as with the `fb` backend (`serialport` reports it as an error).
    pub(crate) fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        match self.port.read(buf) {
            Ok(n) => Ok(n),
            Err(e) if e.kind() == std::io::ErrorKind::TimedOut => Ok(0),
            Err(e) => Err(io_error(&e)),
        }
    }

    pub(crate) fn write_all(&mut self, data: &[u8]) -> Result<()> {
        self.port.write_all(data).map_err(|e| io_error(&e))?;
        self.port.flush().map_err(|e| io_error(&e))
    }

    pub(crate) fn bytes_available(&mut self) -> Result<usize> {
        Ok(self.port.bytes_to_read().map_err(error)? as usize)
    }
}

/// The serial ports `serialport` finds.
pub(crate) fn list_ports() -> Result<Vec<PortDescription>> {
    let ports = serialport::available_ports().map_err(error)?;
    Ok(ports
        .into_iter()
        .map(|port| {
            let (description, hardware_id) = match port.port_type {
                serialport::SerialPortType::UsbPort(usb) => (
                    usb.product.unwrap_or_default(),
                    format!(
                        "USB VID:PID={:04x}:{:04x} SNR={}",
                        usb.vid,
                        usb.pid,
                        usb.serial_number.unwrap_or_default()
                    ),
                ),
                other => (String::new(), format!("{other:?}")),
            };
            PortDescription {
                path: port.port_name,
                description,
                hardware_id,
            }
        })
        .collect())
}

fn io_error(error: &std::io::Error) -> SerialError {
    let kind = if error.kind() == std::io::ErrorKind::NotFound {
        ErrorKind::NotFound
    } else {
        ErrorKind::Io
    };
    SerialError::new(kind, error.to_string())
}

pub(crate) fn data_bits(bits: DataBits) -> serialport::DataBits {
    match bits {
        DataBits::Five => serialport::DataBits::Five,
        DataBits::Six => serialport::DataBits::Six,
        DataBits::Seven => serialport::DataBits::Seven,
        DataBits::Eight => serialport::DataBits::Eight,
    }
}

/// `serialport` has no mark or space parity.
pub(crate) fn parity(parity: Parity) -> Result<serialport::Parity> {
    match parity {
        Parity::None => Ok(serialport::Parity::None),
        Parity::Odd => Ok(serialport::Parity::Odd),
        Parity::Even => Ok(serialport::Parity::Even),
        Parity::Mark | Parity::Space => Err(SerialError::new(
            ErrorKind::InvalidConfig,
            format!("the serialport backend does not support {parity:?} parity"),
        )),
    }
}

/// `serialport` has no 1.5 stop bits.
pub(crate) fn stop_bits(bits: StopBits) -> Result<serialport::StopBits> {
    match bits {
        StopBits::One => Ok(serialport::StopBits::One),
        StopBits::Two => Ok(serialport::StopBits::Two),
        StopBits::OnePointFive => Err(SerialError::new(
            ErrorKind::InvalidConfig,
            "the serialport backend does not support 1.5 stop bits",
        )),
    }
}

pub(crate) fn flow_control(flow: FlowControl) -> serialport::FlowControl {
    match flow {
        FlowControl::None => serialport::FlowControl::None,
        FlowControl::Software => serialport::FlowControl::Software,
        FlowControl::Hardware => serialport::FlowControl::Hardware,
    }
}

/// Maps a `serialport` error to a [`SerialError`], keeping its text.
pub(crate) fn error(error: serialport::Error) -> SerialError {
    let kind = match error.kind() {
        serialport::ErrorKind::NoDevice => ErrorKind::NotFound,
        serialport::ErrorKind::Io(std::io::ErrorKind::NotFound) => ErrorKind::NotFound,
        serialport::ErrorKind::Io(_) => ErrorKind::Io,
        serialport::ErrorKind::InvalidInput => ErrorKind::InvalidConfig,
        serialport::ErrorKind::Unknown => ErrorKind::Backend,
    };
    SerialError::new(kind, error.description)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_bits_map_one_to_one() {
        assert_eq!(data_bits(DataBits::Five), serialport::DataBits::Five);
        assert_eq!(data_bits(DataBits::Six), serialport::DataBits::Six);
        assert_eq!(data_bits(DataBits::Seven), serialport::DataBits::Seven);
        assert_eq!(data_bits(DataBits::Eight), serialport::DataBits::Eight);
    }

    #[test]
    fn parity_maps_or_is_rejected() {
        assert_eq!(parity(Parity::None), Ok(serialport::Parity::None));
        assert_eq!(parity(Parity::Odd), Ok(serialport::Parity::Odd));
        assert_eq!(parity(Parity::Even), Ok(serialport::Parity::Even));
        for unsupported in [Parity::Mark, Parity::Space] {
            let error = parity(unsupported).unwrap_err();
            assert_eq!(error.kind(), ErrorKind::InvalidConfig);
        }
    }

    #[test]
    fn stop_bits_map_or_are_rejected() {
        assert_eq!(stop_bits(StopBits::One), Ok(serialport::StopBits::One));
        assert_eq!(stop_bits(StopBits::Two), Ok(serialport::StopBits::Two));
        assert_eq!(
            stop_bits(StopBits::OnePointFive).unwrap_err().kind(),
            ErrorKind::InvalidConfig
        );
    }

    #[test]
    fn flow_control_maps_one_to_one() {
        assert_eq!(
            flow_control(FlowControl::None),
            serialport::FlowControl::None
        );
        assert_eq!(
            flow_control(FlowControl::Software),
            serialport::FlowControl::Software
        );
        assert_eq!(
            flow_control(FlowControl::Hardware),
            serialport::FlowControl::Hardware
        );
    }

    #[test]
    fn errors_keep_their_kind_and_text() {
        let not_found = error(serialport::Error::new(
            serialport::ErrorKind::NoDevice,
            "no such device",
        ));
        assert_eq!(not_found.kind(), ErrorKind::NotFound);
        assert_eq!(not_found.message(), "no such device");
        let io = error(serialport::Error::new(
            serialport::ErrorKind::Io(std::io::ErrorKind::BrokenPipe),
            "broken pipe",
        ));
        assert_eq!(io.kind(), ErrorKind::Io);
        let invalid = error(serialport::Error::new(
            serialport::ErrorKind::InvalidInput,
            "bad baud",
        ));
        assert_eq!(invalid.kind(), ErrorKind::InvalidConfig);
    }
}
