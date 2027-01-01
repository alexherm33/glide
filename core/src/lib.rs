//! Glide's transfer engine.
//!
//! This crate knows nothing about the desktop shell. The web server only ever
//! reaches what is defined here, so remote devices have no path to privileged
//! desktop functionality.

pub mod certificate;
pub mod engine;
pub mod error;
pub mod events;
pub mod network;
pub mod pairing;
pub mod preview;
pub mod security;
pub mod server;
pub mod settings;
pub mod storage;
pub mod transfers;
pub mod util;

pub use engine::{Engine, EngineOptions, Snapshot};
pub use error::{Error, Result};
pub use events::{Audience, Event};
pub use settings::Settings;
