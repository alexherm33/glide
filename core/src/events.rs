use crate::{
    certificate::Step,
    network::ServerInfo,
    pairing::{Device, PairRequest, PairingInfo},
    storage::history::HistoryEntry,
    transfers::{Progress, Transfer},
};
use serde::Serialize;

/// Who may receive an event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Audience {
    Desktop,
    Device(String),
    /// The desktop and one device.
    Both(String),
    Everyone,
}

impl Audience {
    pub fn desktop(&self) -> bool {
        !matches!(self, Audience::Device(_))
    }

    pub fn device(&self, id: &str) -> bool {
        match self {
            Audience::Desktop => false,
            Audience::Device(d) | Audience::Both(d) => d == id,
            Audience::Everyone => true,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMessage {
    pub id: String,
    pub device_id: String,
    pub device_name: String,
    /// True when the desktop wrote the message.
    pub from_desktop: bool,
    pub text: String,
    pub at: u64,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Control {
    Pause,
    Resume,
    Retry,
}

#[derive(Clone, Debug, Serialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    /// Progress of a request for an automatic certificate.
    Certificate {
        step: Step,
    },
    Server {
        server: ServerInfo,
    },
    Pairing {
        pairing: Option<PairingInfo>,
    },
    PairRequest {
        request: PairRequest,
    },
    PairRequestClosed {
        id: String,
    },
    Devices {
        devices: Vec<Device>,
    },
    DeviceConnected {
        device: Device,
    },
    /// New or changed transfers.
    Transfers {
        transfers: Vec<Transfer>,
    },
    TransfersRemoved {
        ids: Vec<String>,
    },
    Progress {
        items: Vec<Progress>,
    },
    Control {
        id: String,
        action: Control,
    },
    Text {
        message: TextMessage,
    },
    /// A run of the iPhone shortcut has ended.
    PhotosReceived {
        device_name: String,
        count: u32,
    },
    AskDestination {
        batch: String,
        device_name: String,
        count: usize,
        size: u64,
    },
    History {
        entries: Vec<HistoryEntry>,
    },
    /// The computer's name or limits changed.
    Config,
    /// The receiver missed events and must load the full state again.
    Resync,
}

#[derive(Clone, Debug)]
pub struct Envelope {
    pub audience: Audience,
    pub event: Event,
}
