//! Turmalina's bus contract, `org.celestina.Peripherals1`: its types, a
//! blocking proxy for the window and the shell, and the preview's devices.
#![forbid(unsafe_code)]

pub mod contract;
pub mod fake;
pub mod proxy;

pub use contract::{
    check_bounded, Candidate, ContractError, PairingState, Side, Snapshot, BUS_NAME, INTERFACE,
    MAX_DEVICE_ID, MAX_JSON, MAX_SNAPSHOT, MAX_STRING, OBJECT_PATH, SNAPSHOT_VERSION,
};
pub use proxy::{ChangedSignals, Client, ClientError, PairingSignals};
