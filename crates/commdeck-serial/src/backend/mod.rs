//! The backends behind the safe API.

#[cfg(feature = "fb")]
pub(crate) mod fb;
#[cfg(feature = "serialport")]
pub(crate) mod serialport;
