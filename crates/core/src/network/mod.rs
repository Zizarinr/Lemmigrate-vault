//! Direct PC-to-PC LAN / Wi-Fi migration engine (Phase 3 — `v0.3`).
//!
//! Enables transferring a `.lmg` migration archive directly between two Windows
//! machines over local Wi-Fi, hotspot, or Ethernet without an intermediate USB
//! drive:
//!
//! - **Discovery ([`discovery`])**: Zero-configuration mDNS/DNS-SD advertisement
//!   and browsing under `_lemmigrate._tcp.local.`, paired with automatic local
//!   IPv4 endpoint detection for networks that block multicast (AP isolation).
//! - **Security ([`crypto`])**: 6-digit PIN pairing using **SPAKE2**
//!   (`Ed25519Group`) password-authenticated key exchange, **HKDF-SHA256**
//!   directional key schedule + explicit key confirmation, and
//!   **ChaCha20-Poly1305** authenticated encryption with monotonic sequence
//!   nonces.
//! - **Resumable Streaming ([`transfer`])**: Chunked encrypted TCP streaming
//!   with `.part` + `.part.meta` byte-offset resumption and end-to-end SHA-256
//!   verification.

pub mod crypto;
pub mod discovery;
pub mod transfer;

pub use crypto::{PIN_DIGITS, generate_pin, normalize_pin};
pub use discovery::{
    DiscoveredPeer, MdnsAdvertiser, SERVICE_TYPE, detect_device_name, discover_peers,
    local_ipv4_addresses,
};
pub use transfer::{
    DEFAULT_CHUNK_BYTES, MAX_PIN_ATTEMPTS, ReceiveOptions, ReceiveReport, SendOptions, SendReport,
    SenderReady, receive_archive, receive_archive_with_progress, send_archive,
    send_archive_with_progress,
};
