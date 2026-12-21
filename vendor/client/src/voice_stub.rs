//! Rusted patch: stand-in for `voice/` when the `voice` feature is off.
//! Voice chat needs an audio backend the vendored voice crate doesn't have on
//! Linux yet, and its Opus build needs CMake. Calls are refused, nothing else
//! changes. Keeps the same API as `voice/mod.rs`.

use crate::{Event, Sink};
use model::SteamId;
use model::voice::{VoiceEvent, VoiceOp};
use net::{Connection, Packet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionTest {
    pub answer_ms: u64,
    pub connect_ms: u64,
    pub server_ice_lite: bool,
    pub steam_confirmed: bool,
}

const UNAVAILABLE: &str = "Voice chat isn't available in this build.";

pub struct Voice {
    sink: Sink,
}

impl Voice {
    pub fn spawn(sink: Sink) -> Self {
        Self { sink }
    }
    pub fn set_connection(&self, _conn: Connection, _me: SteamId) {}
    pub fn disconnected(&self) {}
    pub fn op(&self, op: VoiceOp) {
        offline(op, &self.sink);
    }
    /// Voice notifications are swallowed so they aren't logged as unknown.
    pub fn route(&self, name: &str, _p: &Packet, _may_ring: impl Fn(SteamId) -> bool) -> bool {
        name.contains("VoiceChat") || name.starts_with("VoiceChat.")
    }
    pub fn connection_test(&self, _conn: Connection, sink: Sink) {
        sink(Event::VoiceConnectionTest(Err(UNAVAILABLE.into())));
    }
}

pub(crate) fn offline(op: VoiceOp, sink: &Sink) {
    if op == VoiceOp::ListDevices {
        sink(Event::Voice(VoiceEvent::Devices { inputs: Vec::new(), outputs: Vec::new() }));
    }
}
