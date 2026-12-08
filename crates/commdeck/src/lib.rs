//! CommDeck: a desktop communications manager. The binary is a thin `main`; everything
//! it shows lives here so it can be tested with `egui_kittest` and driven from tests.

pub mod app;
pub mod bridges;
pub mod connections;
pub mod hex;
pub mod log;
pub mod mqtt;
pub mod net_tool;
pub mod serial_form;
pub mod terminal;
pub mod traffic;

pub use app::CommDeckApp;
