//! The safe serial API over the enabled backends.

use crate::backend;
use crate::{Result, SerialConfig};

/// The implementation behind a [`SerialPort`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backend {
    /// wjwwood/serial (C++), bound with ferrobridge (feature `fb`).
    #[cfg(feature = "fb")]
    Ferrobridge,
    /// The pure Rust `serialport` crate (feature `serialport`).
    #[cfg(feature = "serialport")]
    Serialport,
}

impl Backend {
    /// Every enabled backend, the default first.
    pub const ALL: &'static [Backend] = &[
        #[cfg(feature = "fb")]
        Backend::Ferrobridge,
        #[cfg(feature = "serialport")]
        Backend::Serialport,
    ];
}

impl Default for Backend {
    /// `Ferrobridge` when the `fb` feature is enabled, `Serialport` otherwise.
    fn default() -> Self {
        Backend::ALL[0]
    }
}

/// A serial port found on the system.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortDescription {
    /// The device path to open.
    pub path: String,
    /// A human-readable name (e.g. the USB product), empty if unknown.
    pub description: String,
    /// The hardware identity (e.g. `USB VID:PID=2341:0043 SNR=…`), as the backend reports it.
    pub hardware_id: String,
}

/// An open serial port.
///
/// With the `fb` backend it holds a C++ object and is not `Send`: create, use and drop it on one
/// thread (ADR-0001).
pub struct SerialPort {
    inner: Inner,
}

enum Inner {
    #[cfg(feature = "fb")]
    Fb(backend::fb::Port),
    #[cfg(feature = "serialport")]
    Serialport(backend::serialport::Port),
}

impl SerialPort {
    /// Opens a port with the default backend.
    ///
    /// # Errors
    ///
    /// [`ErrorKind::NotFound`](crate::ErrorKind::NotFound) if the port does not exist, `InvalidConfig`
    /// if the backend does not support a setting, `Io` for other failures.
    pub fn open(config: &SerialConfig) -> Result<SerialPort> {
        SerialPort::open_with(Backend::default(), config)
    }

    /// Opens a port with `backend`.
    ///
    /// # Errors
    ///
    /// As [`SerialPort::open`].
    pub fn open_with(backend: Backend, config: &SerialConfig) -> Result<SerialPort> {
        let inner = match backend {
            #[cfg(feature = "fb")]
            Backend::Ferrobridge => Inner::Fb(backend::fb::Port::open(config)?),
            #[cfg(feature = "serialport")]
            Backend::Serialport => Inner::Serialport(backend::serialport::Port::open(config)?),
        };
        Ok(SerialPort { inner })
    }

    /// The backend of this port.
    pub fn backend(&self) -> Backend {
        match self.inner {
            #[cfg(feature = "fb")]
            Inner::Fb(_) => Backend::Ferrobridge,
            #[cfg(feature = "serialport")]
            Inner::Serialport(_) => Backend::Serialport,
        }
    }

    /// Reads what has arrived into `buf`, waiting at most the read timeout; `Ok(0)` if nothing came.
    ///
    /// # Errors
    ///
    /// `Io` if the operating system reports an error.
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
        match &mut self.inner {
            #[cfg(feature = "fb")]
            Inner::Fb(port) => port.read(buf),
            #[cfg(feature = "serialport")]
            Inner::Serialport(port) => port.read(buf),
        }
    }

    /// Writes all of `data`.
    ///
    /// # Errors
    ///
    /// `Io` if the operating system reports an error or the port stops accepting data.
    pub fn write_all(&mut self, data: &[u8]) -> Result<()> {
        match &mut self.inner {
            #[cfg(feature = "fb")]
            Inner::Fb(port) => port.write_all(data),
            #[cfg(feature = "serialport")]
            Inner::Serialport(port) => port.write_all(data),
        }
    }

    /// The number of bytes waiting to be read.
    ///
    /// # Errors
    ///
    /// `Io` if the operating system reports an error.
    pub fn bytes_available(&mut self) -> Result<usize> {
        match &mut self.inner {
            #[cfg(feature = "fb")]
            Inner::Fb(port) => port.bytes_available(),
            #[cfg(feature = "serialport")]
            Inner::Serialport(port) => port.bytes_available(),
        }
    }
}

impl std::fmt::Debug for SerialPort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SerialPort")
            .field("backend", &self.backend())
            .finish_non_exhaustive()
    }
}

/// The serial ports the default backend finds.
///
/// # Errors
///
/// If the backend cannot enumerate ports.
pub fn list_ports() -> Result<Vec<PortDescription>> {
    list_ports_with(Backend::default())
}

/// The serial ports `backend` finds.
///
/// # Errors
///
/// If the backend cannot enumerate ports.
pub fn list_ports_with(backend: Backend) -> Result<Vec<PortDescription>> {
    match backend {
        #[cfg(feature = "fb")]
        Backend::Ferrobridge => backend::fb::list_ports(),
        #[cfg(feature = "serialport")]
        Backend::Serialport => backend::serialport::list_ports(),
    }
}
