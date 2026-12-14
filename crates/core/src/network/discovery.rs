//! Zero-configuration mDNS/DNS-SD LAN discovery and local IPv4 probing.
//!
//! Advertises active Lemmigrate sender sessions under [`SERVICE_TYPE`]
//! (`_lemmigrate._tcp.local.`) so a receiving laptop on the same Wi-Fi, hotspot,
//! or Ethernet switch discovers the sender automatically without typing IP
//! addresses.
//!
//! When multicast UDP 5353 is blocked by router AP isolation or strict Windows
//! Firewall rules, [`MdnsAdvertiser::register`] degrades cleanly to `None` and
//! [`local_ipv4_addresses`] provides the direct LAN IPv4 address so users can
//! connect via manual `IP:PORT` + 6-digit PIN fallback.

use std::collections::BTreeMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::{Duration, Instant};

use mdns_sd::{RecvTimeoutError, ResolvedService, ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::progress::CancelToken;

/// DNS-SD service type registered on the local link (RFC 6763: <= 15 chars).
pub const SERVICE_TYPE: &str = "_lemmigrate._tcp.local.";

/// Polling quantum while browsing mDNS so [`CancelToken`] stays responsive.
const BROWSE_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Metadata describing an active Lemmigrate sender discovered on the local network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredPeer {
    /// Short hexadecimal session identifier unique to one sender invocation.
    pub session_id: String,
    /// Human-readable computer name of the sender (e.g. `"LAPTOP-ZIA"`).
    pub device_name: String,
    /// Sender operating system label (e.g. `"Windows 11 (build 26200)"`).
    pub source_os: String,
    /// Reachable IPv4 addresses sorted with private LAN subnets first.
    pub addresses: Vec<String>,
    /// TCP port on which the sender is listening for SPAKE2 pairing.
    pub port: u16,
    /// Size of the `.lmg` archive offered by the sender, in bytes.
    pub archive_bytes: u64,
}

impl DiscoveredPeer {
    /// Returns the preferred `IP:PORT` socket endpoint string for connecting to
    /// this peer, or `None` if no IPv4 address was resolved.
    #[must_use]
    pub fn preferred_endpoint(&self) -> Option<String> {
        self.addresses
            .first()
            .map(|ip| format!("{ip}:{}", self.port))
    }
}

/// Returns the local machine's `NetBIOS` / host name for display to LAN peers.
#[must_use]
pub fn detect_device_name() -> String {
    for key in ["COMPUTERNAME", "HOSTNAME"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
    }
    "WINDOWS-PC".to_string()
}

/// Probes the machine's outbound non-loopback IPv4 addresses using UDP routing
/// table lookups (transmitting zero packets on the network).
#[must_use]
pub fn local_ipv4_addresses() -> Vec<Ipv4Addr> {
    // Representative targets across RFC 1918 private LAN ranges and public internet
    // so Windows selects the active Wi-Fi, hotspot, or Ethernet interface even on
    // an isolated offline switch with no default gateway.
    const PROBE_TARGETS: [Ipv4Addr; 5] = [
        Ipv4Addr::new(192, 168, 1, 1),
        Ipv4Addr::new(192, 168, 137, 1), // Windows Mobile Hotspot subnet
        Ipv4Addr::new(10, 0, 0, 1),
        Ipv4Addr::new(172, 16, 0, 1),
        Ipv4Addr::new(1, 1, 1, 1),
    ];

    let mut found = Vec::new();
    for target in PROBE_TARGETS {
        let Ok(sock) = UdpSocket::bind(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) else {
            continue;
        };
        if sock
            .connect(SocketAddr::V4(SocketAddrV4::new(target, 9)))
            .is_ok()
            && let Ok(SocketAddr::V4(local)) = sock.local_addr()
        {
            let ip = *local.ip();
            if !ip.is_unspecified() && !ip.is_loopback() && !found.contains(&ip) {
                found.push(ip);
            }
        }
    }

    sort_ipv4_candidates(&mut found);
    found
}

/// RAII guard keeping an mDNS service announcement alive until the transfer ends.
pub struct MdnsAdvertiser {
    daemon: ServiceDaemon,
    fullname: String,
}

impl MdnsAdvertiser {
    /// Attempts to announce a sender session on `_lemmigrate._tcp.local.`.
    ///
    /// Returns `None` rather than failing if multicast sockets are blocked on
    /// the host, allowing direct `IP:PORT` connections to proceed uninterrupted.
    #[must_use]
    pub fn register(
        session_id: &str,
        device_name: &str,
        source_os: &str,
        port: u16,
        archive_bytes: u64,
    ) -> Option<Self> {
        let daemon = ServiceDaemon::new().ok()?;
        let sanitized_host = sanitize_dns_label(device_name);
        let host_name = format!("{sanitized_host}-{session_id}.local.");
        let instance_name = format!("Lemmigrate-{session_id}");
        let bytes_str = archive_bytes.to_string();

        let properties = [
            ("sid", session_id),
            ("device", truncate_ascii_safe(device_name, 64)),
            ("os", truncate_ascii_safe(source_os, 64)),
            ("bytes", bytes_str.as_str()),
            ("ver", "1"),
        ];

        let mut service = ServiceInfo::new(
            SERVICE_TYPE,
            &instance_name,
            &host_name,
            (),
            port,
            &properties[..],
        )
        .ok()?
        .enable_addr_auto();

        // Session IDs are CSPRNG-unique, so skipping the initial conflict probe
        // makes the peer appear immediately on the receiving laptop's scan.
        service.set_requires_probe(false);

        let fullname = service.get_fullname().to_string();
        daemon.register(service).ok()?;

        Some(Self { daemon, fullname })
    }
}

impl Drop for MdnsAdvertiser {
    fn drop(&mut self) {
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
    }
}

/// Browses the local network for active Lemmigrate senders for `timeout`.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] if `cancel` is triggered during the scan, or
/// [`Error::Network`] if the mDNS browse socket cannot be initialized.
pub fn discover_peers(timeout: Duration, cancel: &CancelToken) -> Result<Vec<DiscoveredPeer>> {
    cancel.check()?;
    let daemon = ServiceDaemon::new().map_err(|err| Error::Network {
        detail: format!("failed to start mDNS discovery daemon: {err}"),
    })?;

    let receiver = daemon.browse(SERVICE_TYPE).map_err(|err| Error::Network {
        detail: format!("failed to browse mDNS service `{SERVICE_TYPE}`: {err}"),
    })?;

    let deadline = Instant::now() + timeout;
    let mut peers: BTreeMap<String, DiscoveredPeer> = BTreeMap::new();

    while let Some(remaining) = deadline.checked_duration_since(Instant::now()) {
        cancel.check()?;
        if remaining.is_zero() {
            break;
        }
        let wait = remaining.min(BROWSE_POLL_INTERVAL);
        match receiver.recv_timeout(wait) {
            Ok(ServiceEvent::ServiceResolved(resolved)) => {
                if let Some(peer) = peer_from_resolved(&resolved) {
                    peers.insert(peer.session_id.clone(), peer);
                }
            }
            Ok(ServiceEvent::ServiceRemoved(_ty, fullname)) => {
                peers.retain(|_sid, p| !fullname.contains(&p.session_id));
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    let _ = daemon.stop_browse(SERVICE_TYPE);
    let _ = daemon.shutdown();

    Ok(peers.into_values().collect())
}

fn peer_from_resolved(resolved: &ResolvedService) -> Option<DiscoveredPeer> {
    let mut ipv4s: Vec<Ipv4Addr> = resolved
        .get_addresses_v4()
        .into_iter()
        .filter(|ip| !ip.is_unspecified() && !ip.is_loopback())
        .collect();

    if ipv4s.is_empty() {
        return None;
    }
    sort_ipv4_candidates(&mut ipv4s);

    let session_id = resolved
        .get_property_val_str("sid")
        .filter(|s| !s.is_empty())
        .map_or_else(|| resolved.get_fullname().to_string(), ToString::to_string);

    let device_name = resolved
        .get_property_val_str("device")
        .filter(|s| !s.is_empty())
        .unwrap_or("Windows PC")
        .to_string();

    let source_os = resolved
        .get_property_val_str("os")
        .filter(|s| !s.is_empty())
        .unwrap_or("Windows")
        .to_string();

    let archive_bytes = resolved
        .get_property_val_str("bytes")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);

    Some(DiscoveredPeer {
        session_id,
        device_name,
        source_os,
        addresses: ipv4s.into_iter().map(|ip| ip.to_string()).collect(),
        port: resolved.get_port(),
        archive_bytes,
    })
}

fn sort_ipv4_candidates(ips: &mut [Ipv4Addr]) {
    ips.sort_by_key(|ip| (ipv4_priority(*ip), ip.octets()));
}

const fn ipv4_priority(ip: Ipv4Addr) -> u8 {
    let [a, b, ..] = ip.octets();
    if a == 192 && b == 168 {
        0 // Home Wi-Fi & Windows Mobile Hotspot
    } else if a == 10 {
        1 // Enterprise / campus LAN
    } else if a == 172 && b >= 16 && b <= 31 {
        2 // RFC 1918 /12 block (note: WSL/Hyper-V vEthernet also lives here)
    } else if a == 169 && b == 254 {
        3 // Direct Ethernet cable link-local (APIPA)
    } else {
        4
    }
}

fn sanitize_dns_label(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
        if out.len() >= 32 {
            break;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "lemmigrate-pc".to_string()
    } else {
        trimmed.to_string()
    }
}

fn truncate_ascii_safe(input: &str, max_bytes: usize) -> &str {
    if input.len() <= max_bytes {
        return input;
    }
    let mut end = max_bytes;
    while end > 0 && !input.is_char_boundary(end) {
        end -= 1;
    }
    &input[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prioritizes_private_lan_and_direct_cable_ipv4_addresses() {
        let mut ips = vec![
            Ipv4Addr::new(169, 254, 10, 5),
            Ipv4Addr::new(172, 24, 0, 1),
            Ipv4Addr::new(192, 168, 1, 42),
            Ipv4Addr::new(10, 20, 30, 40),
        ];
        sort_ipv4_candidates(&mut ips);
        assert_eq!(
            ips,
            vec![
                Ipv4Addr::new(192, 168, 1, 42),
                Ipv4Addr::new(10, 20, 30, 40),
                Ipv4Addr::new(172, 24, 0, 1),
                Ipv4Addr::new(169, 254, 10, 5),
            ]
        );
    }

    #[test]
    fn sanitizes_arbitrary_windows_computer_names_into_valid_dns_labels() {
        assert_eq!(sanitize_dns_label("LAPTOP_ZIA 01!"), "laptop-zia-01");
        assert_eq!(sanitize_dns_label("..."), "lemmigrate-pc");
    }

    #[test]
    fn preferred_endpoint_formats_first_ipv4_and_port() {
        let peer = DiscoveredPeer {
            session_id: "ab12cd34".to_string(),
            device_name: "LAPTOP-OLD".to_string(),
            source_os: "Windows 11".to_string(),
            addresses: vec!["192.168.1.15".to_string(), "10.0.0.5".to_string()],
            port: 51234,
            archive_bytes: 1024,
        };
        assert_eq!(
            peer.preferred_endpoint().as_deref(),
            Some("192.168.1.15:51234")
        );
    }
}
