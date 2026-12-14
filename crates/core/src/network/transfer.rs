//! Resumable encrypted `.lmg` streaming over TCP.
//!
//! Once two peers pair via [`EncryptedChannel`],
//! the sender transmits a JSON `TransferOffer` containing the `.lmg` size,
//! outer SHA-256 digest, device name, and OS string.
//!
//! If the receiving machine already holds an interrupted `<output>.part` +
//! `<output>.part.meta` pair matching the exact same `archive_sha256` and
//! `archive_bytes`, it replies with `resume_offset = existing_part_len` so the
//! sender seeks forward and streams only the remaining bytes.
//!
//! At EOF, the receiver verifies the complete `.part` file against
//! `archive_sha256` before atomically renaming it into place and sending an
//! encrypted acknowledgement back to the sender.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result, ResultExt as _};
use crate::hasher;
use crate::network::crypto::{EncryptedChannel, normalize_pin};
use crate::network::discovery::{MdnsAdvertiser, detect_device_name, local_ipv4_addresses};
use crate::progress::{CancelToken, NoopProgress, ProgressEvent, ProgressPhase, ProgressSink};

/// Plaintext chunk size per encrypted AEAD frame (256 KiB).
pub const DEFAULT_CHUNK_BYTES: usize = 256 * 1024;

/// Maximum wrong-PIN attempts tolerated by one sender session before locking out
/// online PIN guessing.
pub const MAX_PIN_ATTEMPTS: usize = 5;

/// Frame type tags inside the AEAD stream.
const FRAME_DATA: u8 = 0x01;
const FRAME_EOF: u8 = 0x00;

/// Read/write socket timeout on active transfers so a dead cable does not hang forever.
const SOCKET_IO_TIMEOUT: Duration = Duration::from_secs(20);

/// Poll interval while waiting for an incoming TCP peer connection.
const ACCEPT_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Configuration for serving an existing `.lmg` archive over the local network.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendOptions {
    /// Path to the `.lmg` archive to transmit.
    pub archive_path: PathBuf,
    /// Local TCP bind address (use `0.0.0.0:0` for an OS-assigned port).
    pub bind_addr: SocketAddr,
    /// 6-digit pairing PIN shared out-of-band with the receiving PC.
    pub pin: String,
    /// Human-readable name of this source PC (defaults to [`detect_device_name`]).
    pub device_name: String,
    /// Human-readable OS label of this source PC.
    pub source_os: String,
    /// Whether to broadcast an mDNS `_lemmigrate._tcp.local.` service record.
    pub advertise_mdns: bool,
    /// Maximum failed PIN handshakes allowed before aborting (`MAX_PIN_ATTEMPTS`).
    pub max_pin_attempts: usize,
}

impl SendOptions {
    /// Builds default LAN sender options bound to `0.0.0.0:0` with mDNS enabled.
    #[must_use]
    pub fn new(archive_path: PathBuf, pin: String, source_os: String) -> Self {
        Self {
            archive_path,
            bind_addr: SocketAddr::from(([0, 0, 0, 0], 0)),
            pin,
            device_name: detect_device_name(),
            source_os,
            advertise_mdns: true,
            max_pin_attempts: MAX_PIN_ATTEMPTS,
        }
    }
}

/// Snapshot emitted as soon as the sender has bound its TCP port and computed
/// the archive's SHA-256 digest, so a CLI or GUI can display the PIN and IP:port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SenderReady {
    /// Unique 8-hex-character session ID announced via mDNS.
    pub session_id: String,
    /// Normalised 6-digit pairing PIN.
    pub pin: String,
    /// Bound TCP port listening for the target PC.
    pub bind_port: u16,
    /// Detected non-loopback local IPv4 addresses for manual fallback display.
    pub local_ips: Vec<String>,
    /// Whether mDNS multicast announcement succeeded.
    pub mdns_active: bool,
    /// Total `.lmg` archive size in bytes.
    pub archive_bytes: u64,
    /// Lowercase hex SHA-256 digest of the `.lmg` file.
    pub archive_sha256: String,
}

/// Final outcome of a completed LAN send session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendReport {
    /// Socket address of the receiving PC that completed the transfer.
    pub peer_addr: String,
    /// Total size of the `.lmg` archive in bytes.
    pub archive_bytes: u64,
    /// Number of payload bytes transmitted during the final connection.
    pub bytes_streamed: u64,
    /// Byte offset from which the receiver resumed (`0` for a fresh transfer).
    pub resumed_from_bytes: u64,
    /// Outer SHA-256 digest verified by the receiver.
    pub archive_sha256: String,
}

/// Configuration for connecting to a sender PC and downloading its `.lmg` archive.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReceiveOptions {
    /// `HOST:PORT` or `IP:PORT` endpoint of the sender PC.
    pub peer_addr: String,
    /// 6-digit pairing PIN displayed on the sender PC.
    pub pin: String,
    /// Destination path where the verified `.lmg` archive will be saved.
    pub output_path: PathBuf,
    /// Number of automatic reconnect attempts if Wi-Fi drops mid-stream.
    pub max_retries: usize,
}

impl ReceiveOptions {
    /// Builds default receiver options with 3 automatic mid-stream resume retries.
    #[must_use]
    pub fn new(peer_addr: String, pin: String, output_path: PathBuf) -> Self {
        Self {
            peer_addr,
            pin,
            output_path,
            max_retries: 3,
        }
    }
}

/// Final outcome of a completed LAN receive session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceiveReport {
    /// Path to the verified `.lmg` archive on disk.
    pub output_path: PathBuf,
    /// Computer name reported by the source PC.
    pub source_device: String,
    /// Windows version label reported by the source PC.
    pub source_os: String,
    /// Total size of the `.lmg` archive in bytes.
    pub archive_bytes: u64,
    /// Number of payload bytes downloaded across this invocation.
    pub bytes_received: u64,
    /// Initial byte offset resumed from an earlier `.part` file (`0` when fresh).
    pub resumed_from_bytes: u64,
    /// Verified outer SHA-256 digest of the `.lmg` file.
    pub archive_sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TransferOffer {
    file_name: String,
    archive_bytes: u64,
    archive_sha256: String,
    device_name: String,
    source_os: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TransferAccept {
    resume_offset: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TransferAck {
    verified: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PartMetadata {
    archive_bytes: u64,
    archive_sha256: String,
}

/// Serves an archive over TCP using default no-op progress and an uncancelled token.
///
/// # Errors
///
/// Returns an error if the archive is missing, the TCP socket cannot bind, PIN
/// pairing fails repeatedly, or the transfer is aborted.
pub fn send_archive(options: &SendOptions) -> Result<SendReport> {
    send_archive_with_progress(options, &|_| {}, &NoopProgress, &CancelToken::new())
}

/// Serves an `.lmg` archive over encrypted TCP, advertising via mDNS (when
/// enabled), surviving transient Wi-Fi drops via resume, and streaming
/// [`ProgressEvent`] updates.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] on cancellation, [`Error::MissingFile`] if
/// `options.archive_path` does not exist, [`Error::PairingFailed`] if failed PIN
/// attempts reach `max_pin_attempts`, or an I/O / [`Error::Network`] error.
pub fn send_archive_with_progress(
    options: &SendOptions,
    on_ready: &dyn Fn(&SenderReady),
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<SendReport> {
    cancel.check()?;
    let pin = normalize_pin(&options.pin)?;

    if !options.archive_path.is_file() {
        return Err(Error::MissingFile {
            message: "no archive to send at".to_string(),
            path: options.archive_path.clone(),
        });
    }

    let archive_bytes = fs::metadata(&options.archive_path)
        .with_context(|| format!("failed to stat `{}`", options.archive_path.display()))?
        .len();
    let archive_sha256 = hasher::hash_file_with_cancel(&options.archive_path, cancel)
        .with_context(|| format!("failed to hash `{}`", options.archive_path.display()))?;

    let listener = TcpListener::bind(options.bind_addr)
        .with_context(|| format!("failed to bind TCP listener on `{}`", options.bind_addr))?;
    listener
        .set_nonblocking(true)
        .context("failed to configure non-blocking TCP listener")?;
    let bind_port = listener
        .local_addr()
        .context("failed to query bound TCP port")?
        .port();

    let session_id = random_session_id()?;
    let local_ips: Vec<String> = local_ipv4_addresses()
        .into_iter()
        .map(|ip| ip.to_string())
        .collect();

    let advertiser = if options.advertise_mdns {
        MdnsAdvertiser::register(
            &session_id,
            &options.device_name,
            &options.source_os,
            bind_port,
            archive_bytes,
        )
    } else {
        None
    };

    let ready = SenderReady {
        session_id,
        pin: pin.clone(),
        bind_port,
        local_ips: local_ips.clone(),
        mdns_active: advertiser.is_some(),
        archive_bytes,
        archive_sha256: archive_sha256.clone(),
    };
    on_ready(&ready);

    let endpoint_hint = local_ips.first().map_or_else(
        || format!("0.0.0.0:{bind_port}"),
        |ip| format!("{ip}:{bind_port}"),
    );
    sink.on_progress(
        &ProgressEvent::phase(ProgressPhase::WaitingForPeer)
            .with_totals(1, archive_bytes)
            .with_item(&endpoint_hint),
    );

    let file_name = options.archive_path.file_name().map_or_else(
        || "migration.lmg".to_string(),
        |n| n.to_string_lossy().into_owned(),
    );

    let offer = TransferOffer {
        file_name,
        archive_bytes,
        archive_sha256,
        device_name: options.device_name.clone(),
        source_os: options.source_os.clone(),
    };

    let ctx = ServeContext {
        pin: &pin,
        max_attempts: options.max_pin_attempts.max(1),
        archive_path: &options.archive_path,
        offer: &offer,
        endpoint_hint: &endpoint_hint,
    };

    let result = accept_and_serve_loop(&listener, &ctx, sink, cancel);
    // Keep the mDNS RAII announcement alive until the accept loop returns.
    drop(advertiser);
    result
}

struct ServeContext<'a> {
    pin: &'a str,
    max_attempts: usize,
    archive_path: &'a Path,
    offer: &'a TransferOffer,
    endpoint_hint: &'a str,
}

fn accept_and_serve_loop(
    listener: &TcpListener,
    ctx: &ServeContext<'_>,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<SendReport> {
    let mut failed_pins = 0usize;

    loop {
        cancel.check()?;
        let (stream, peer_addr) = match listener.accept() {
            Ok(pair) => pair,
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(ACCEPT_POLL_INTERVAL);
                continue;
            }
            Err(err) => return Err(Error::Io(err).with_context("TCP accept failed")),
        };

        // Switch the accepted client socket back to blocking mode with bounded I/O timeouts.
        stream.set_nonblocking(false)?;
        let _ = stream.set_nodelay(true);
        let _ = stream.set_read_timeout(Some(SOCKET_IO_TIMEOUT));
        let _ = stream.set_write_timeout(Some(SOCKET_IO_TIMEOUT));

        let mut channel = match EncryptedChannel::handshake_server(stream, ctx.pin) {
            Ok(chan) => chan,
            Err(err) if matches!(err.root(), Error::PairingFailed { .. }) => {
                failed_pins += 1;
                if failed_pins >= ctx.max_attempts {
                    return Err(Error::PairingFailed {
                        detail: format!(
                            "aborting sender after {failed_pins} invalid PIN attempt(s)"
                        ),
                    });
                }
                continue;
            }
            Err(_) => {
                // Ignore stray LAN scanner probes or dropped pre-handshake sockets.
                continue;
            }
        };

        match serve_paired_peer(
            &mut channel,
            ctx.archive_path,
            ctx.offer,
            peer_addr,
            sink,
            cancel,
        ) {
            Ok(report) => {
                sink.on_progress(&ProgressEvent::phase(ProgressPhase::Completed));
                return Ok(report);
            }
            Err(err) if err.is_cancelled() => return Err(err),
            Err(_) => {
                // Mid-stream Wi-Fi drop: stay alive in WaitingForPeer so the
                // receiver can reconnect and resume from its `.part` offset!
                sink.on_progress(
                    &ProgressEvent::phase(ProgressPhase::WaitingForPeer)
                        .with_totals(1, ctx.offer.archive_bytes)
                        .with_item(ctx.endpoint_hint),
                );
            }
        }
    }
}

fn serve_paired_peer(
    channel: &mut EncryptedChannel<TcpStream>,
    archive_path: &Path,
    offer: &TransferOffer,
    peer_addr: SocketAddr,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<SendReport> {
    let offer_json = serde_json::to_vec(offer)?;
    channel.send_frame(&offer_json)?;
    channel.flush()?;

    let accept_bytes = channel.recv_frame()?;
    let accept: TransferAccept = serde_json::from_slice(&accept_bytes)?;
    if accept.resume_offset > offer.archive_bytes {
        return Err(Error::Network {
            detail: format!(
                "receiver requested invalid resume offset {} (archive size is {})",
                accept.resume_offset, offer.archive_bytes
            ),
        });
    }

    let mut file = File::open(archive_path)?;
    if accept.resume_offset > 0 {
        file.seek(SeekFrom::Start(accept.resume_offset))?;
    }

    let mut position = accept.resume_offset;
    let mut bytes_streamed = 0u64;
    let peer_label = peer_addr.to_string();

    sink.on_progress(
        &ProgressEvent::phase(ProgressPhase::SendingArchive)
            .with_totals(1, offer.archive_bytes)
            .with_done(0, position)
            .with_item(&peer_label),
    );

    let mut frame_buf = vec![0u8; 1 + DEFAULT_CHUNK_BYTES];
    frame_buf[0] = FRAME_DATA;

    while position < offer.archive_bytes {
        cancel.check()?;
        let n = file.read(&mut frame_buf[1..])?;
        if n == 0 {
            return Err(Error::Network {
                detail: "archive file shrank while streaming".to_string(),
            });
        }

        channel.send_frame(&frame_buf[..=n])?;
        let chunk_len = n as u64;
        position += chunk_len;
        bytes_streamed += chunk_len;

        sink.on_progress(
            &ProgressEvent::phase(ProgressPhase::SendingArchive)
                .with_totals(1, offer.archive_bytes)
                .with_done(0, position)
                .with_item(&peer_label),
        );
    }

    channel.send_frame(&[FRAME_EOF])?;
    channel.flush()?;

    let ack_bytes = channel.recv_frame()?;
    let ack: TransferAck = serde_json::from_slice(&ack_bytes)?;
    if !ack.verified {
        return Err(Error::Network {
            detail: "receiver reported SHA-256 verification failure on transferred archive"
                .to_string(),
        });
    }

    Ok(SendReport {
        peer_addr: peer_label,
        archive_bytes: offer.archive_bytes,
        bytes_streamed,
        resumed_from_bytes: accept.resume_offset,
        archive_sha256: offer.archive_sha256.clone(),
    })
}

/// Connects to a sender PC and downloads its `.lmg` archive with default no-op
/// progress.
///
/// # Errors
///
/// Returns an error if connecting fails, the 6-digit PIN is wrong, or the
/// received archive fails SHA-256 verification.
pub fn receive_archive(options: &ReceiveOptions) -> Result<ReceiveReport> {
    receive_archive_with_progress(options, &NoopProgress, &CancelToken::new())
}

/// Connects to a sender PC, authenticates with the 6-digit PIN via SPAKE2,
/// downloads (or resumes) the `.lmg` archive over encrypted TCP, and verifies
/// its full SHA-256 digest before placing it at `options.output_path`.
///
/// # Errors
///
/// Returns [`Error::Cancelled`] on cancellation, [`Error::PairingFailed`] on an
/// invalid PIN or tampered frame, or [`Error::Network`] / I/O errors if the
/// transfer cannot complete after `options.max_retries` reconnect attempts.
pub fn receive_archive_with_progress(
    options: &ReceiveOptions,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<ReceiveReport> {
    cancel.check()?;
    let pin = normalize_pin(&options.pin)?;
    let target_addr = resolve_peer_socket(&options.peer_addr)?;

    if let Some(parent) = options.output_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create `{}`", parent.display()))?;
    }

    let part_path = part_file_path(&options.output_path);
    let meta_path = part_meta_path(&options.output_path);

    let mut attempt = 0usize;
    let mut initial_resume_offset: Option<u64> = None;
    let mut total_downloaded_this_call = 0u64;

    loop {
        cancel.check()?;
        let outcome = receive_single_attempt(
            target_addr,
            &pin,
            &part_path,
            &meta_path,
            &mut initial_resume_offset,
            &mut total_downloaded_this_call,
            sink,
            cancel,
        );

        match outcome {
            Ok(offer) => {
                // Verify the complete `.part` archive before atomically moving it into place.
                sink.on_progress(
                    &ProgressEvent::phase(ProgressPhase::VerifyingChecksums)
                        .with_totals(1, offer.archive_bytes)
                        .with_item(options.output_path.display().to_string()),
                );
                let actual_sha256 = hasher::hash_file_with_cancel(&part_path, cancel)?;
                if !actual_sha256.eq_ignore_ascii_case(&offer.archive_sha256) {
                    let _ = fs::remove_file(&part_path);
                    let _ = fs::remove_file(&meta_path);
                    return Err(Error::Network {
                        detail: format!(
                            "transferred archive SHA-256 mismatch (expected {}, got {actual_sha256})",
                            offer.archive_sha256
                        ),
                    });
                }

                if options.output_path.exists() {
                    fs::remove_file(&options.output_path).with_context(|| {
                        format!("failed to replace `{}`", options.output_path.display())
                    })?;
                }
                fs::rename(&part_path, &options.output_path).with_context(|| {
                    format!(
                        "failed to finalize `{}` -> `{}`",
                        part_path.display(),
                        options.output_path.display()
                    )
                })?;
                let _ = fs::remove_file(&meta_path);

                sink.on_progress(&ProgressEvent::phase(ProgressPhase::Completed));
                return Ok(ReceiveReport {
                    output_path: options.output_path.clone(),
                    source_device: offer.device_name,
                    source_os: offer.source_os,
                    archive_bytes: offer.archive_bytes,
                    bytes_received: total_downloaded_this_call,
                    resumed_from_bytes: initial_resume_offset.unwrap_or(0),
                    archive_sha256: offer.archive_sha256,
                });
            }
            Err(err) if err.is_cancelled() || matches!(err.root(), Error::PairingFailed { .. }) => {
                // Never auto-retry a wrong PIN or user cancellation.
                return Err(err);
            }
            Err(err) => {
                if attempt >= options.max_retries {
                    return Err(err.with_context(format!(
                        "LAN transfer interrupted after {} reconnect attempt(s); partial progress saved at `{}`",
                        attempt,
                        part_path.display()
                    )));
                }
                attempt += 1;
                thread::sleep(Duration::from_millis(350));
            }
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal single-connection attempt helper threading resume state across retries"
)]
fn receive_single_attempt(
    target_addr: SocketAddr,
    pin: &str,
    part_path: &Path,
    meta_path: &Path,
    initial_resume_offset: &mut Option<u64>,
    total_downloaded: &mut u64,
    sink: &dyn ProgressSink,
    cancel: &CancelToken,
) -> Result<TransferOffer> {
    let stream = TcpStream::connect_timeout(&target_addr, Duration::from_secs(6))
        .with_context(|| format!("failed to connect to sender at `{target_addr}`"))?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(SOCKET_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_IO_TIMEOUT));

    let mut channel = EncryptedChannel::handshake_client(stream, pin)?;
    let offer_bytes = channel.recv_frame()?;
    let offer: TransferOffer = serde_json::from_slice(&offer_bytes)?;

    let resume_offset = inspect_existing_part(part_path, meta_path, &offer);
    if initial_resume_offset.is_none() {
        *initial_resume_offset = Some(resume_offset);
    }

    let mut part_file = if resume_offset > 0 {
        let mut f = OpenOptions::new().read(true).write(true).open(part_path)?;
        f.seek(SeekFrom::Start(resume_offset))?;
        f
    } else {
        let meta = PartMetadata {
            archive_bytes: offer.archive_bytes,
            archive_sha256: offer.archive_sha256.clone(),
        };
        fs::write(meta_path, serde_json::to_vec(&meta)?)?;
        File::create(part_path)?
    };

    let accept = TransferAccept { resume_offset };
    channel.send_frame(&serde_json::to_vec(&accept)?)?;
    channel.flush()?;

    let mut position = resume_offset;
    let label = format!("{} ({})", offer.device_name, offer.file_name);
    sink.on_progress(
        &ProgressEvent::phase(ProgressPhase::ReceivingArchive)
            .with_totals(1, offer.archive_bytes)
            .with_done(0, position)
            .with_item(&label),
    );

    loop {
        cancel.check()?;
        let frame = channel.recv_frame()?;
        let Some((&tag, payload)) = frame.split_first() else {
            return Err(Error::Network {
                detail: "received empty transfer frame".to_string(),
            });
        };

        match tag {
            FRAME_DATA => {
                part_file.write_all(payload)?;
                let len = payload.len() as u64;
                position += len;
                *total_downloaded += len;

                if position > offer.archive_bytes {
                    return Err(Error::Network {
                        detail: "sender transmitted more bytes than declared in TransferOffer"
                            .to_string(),
                    });
                }

                sink.on_progress(
                    &ProgressEvent::phase(ProgressPhase::ReceivingArchive)
                        .with_totals(1, offer.archive_bytes)
                        .with_done(0, position)
                        .with_item(&label),
                );
            }
            FRAME_EOF => {
                part_file.flush()?;
                part_file.sync_all()?;
                if position != offer.archive_bytes {
                    return Err(Error::Network {
                        detail: format!(
                            "premature EOF at byte {position} of {}",
                            offer.archive_bytes
                        ),
                    });
                }

                // Confirm receipt after verifying the outer digest so the sender knows
                // the full archive landed intact.
                let digest = hasher::hash_file_with_cancel(part_path, cancel)?;
                let verified = digest.eq_ignore_ascii_case(&offer.archive_sha256);
                let ack = TransferAck { verified };
                let _ = channel.send_frame(&serde_json::to_vec(&ack)?);
                let _ = channel.flush();

                return Ok(offer);
            }
            other => {
                return Err(Error::Network {
                    detail: format!("unknown frame tag 0x{other:02x}"),
                });
            }
        }
    }
}

fn inspect_existing_part(part_path: &Path, meta_path: &Path, offer: &TransferOffer) -> u64 {
    let Ok(meta_bytes) = fs::read(meta_path) else {
        return 0;
    };
    let Ok(meta) = serde_json::from_slice::<PartMetadata>(&meta_bytes) else {
        return 0;
    };
    if meta.archive_bytes != offer.archive_bytes
        || !meta
            .archive_sha256
            .eq_ignore_ascii_case(&offer.archive_sha256)
    {
        return 0;
    }

    fs::metadata(part_path)
        .ok()
        .map(|m| m.len())
        .filter(|&len| len > 0 && len <= offer.archive_bytes)
        .unwrap_or(0)
}

fn part_file_path(output: &Path) -> PathBuf {
    let mut os = output.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn part_meta_path(output: &Path) -> PathBuf {
    let mut os = output.as_os_str().to_os_string();
    os.push(".part.meta");
    PathBuf::from(os)
}

fn resolve_peer_socket(peer_addr: &str) -> Result<SocketAddr> {
    let trimmed = peer_addr.trim();
    let mut addrs = trimmed.to_socket_addrs().map_err(|err| Error::Network {
        detail: format!("invalid sender address `{trimmed}` (expected IP:PORT): {err}"),
    })?;

    // Prefer IPv4 endpoints when resolving hostnames on dual-stack Windows LANs.
    let all: Vec<SocketAddr> = addrs.by_ref().collect();
    all.iter()
        .copied()
        .find(SocketAddr::is_ipv4)
        .or_else(|| all.first().copied())
        .ok_or_else(|| Error::Network {
            detail: format!("could not resolve sender address `{trimmed}`"),
        })
}

fn random_session_id() -> Result<String> {
    let mut bytes = [0u8; 4];
    getrandom::fill(&mut bytes).map_err(|err| Error::Network {
        detail: format!("OS CSPRNG unavailable while generating session ID: {err}"),
    })?;
    Ok(format!(
        "{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::mpsc;

    use crate::manifest::{MANIFEST_FILE_NAME, Manifest};
    use crate::packager;

    fn build_sample_archive(dir: &Path) -> PathBuf {
        let staging = dir.join("staging");
        fs::create_dir_all(staging.join("files/Documents")).unwrap();
        // ~700 KiB payload so transfer spans multiple 256 KiB AEAD chunks.
        let payload: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        let doc = staging.join("files/Documents/dataset.bin");
        fs::write(&doc, &payload).unwrap();

        let mut manifest = Manifest::new("Windows 11 (build 26200)");
        manifest
            .add_file("files/Documents/dataset.bin", &doc)
            .unwrap();
        manifest
            .write_to(&staging.join(MANIFEST_FILE_NAME))
            .unwrap();

        let archive = dir.join("sample.lmg");
        packager::pack(&staging, &archive).unwrap();
        archive
    }

    #[test]
    fn streams_encrypted_archive_end_to_end_and_survives_wrong_pin_first() {
        let dir = tempfile::tempdir().unwrap();
        let source_lmg = build_sample_archive(dir.path());
        let dest_lmg = dir.path().join("received/migrated.lmg");

        let mut send_opts = SendOptions::new(
            source_lmg,
            "604829".to_string(),
            "Windows 11 (build 26200)".to_string(),
        );
        send_opts.bind_addr = SocketAddr::from(([127, 0, 0, 1], 0));
        send_opts.advertise_mdns = false;
        send_opts.device_name = "LAPTOP-OLD".to_string();

        let (ready_tx, ready_rx) = mpsc::channel();
        let sender_thread = thread::spawn(move || {
            send_archive_with_progress(
                &send_opts,
                &|ready| {
                    let _ = ready_tx.send(ready.clone());
                },
                &NoopProgress,
                &CancelToken::new(),
            )
            .unwrap()
        });

        let ready = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let endpoint = format!("127.0.0.1:{}", ready.bind_port);

        // 1. First attempt with a wrong PIN must fail with PairingFailed while sender stays up.
        let bad_opts =
            ReceiveOptions::new(endpoint.clone(), "000000".to_string(), dest_lmg.clone());
        let bad_err = receive_archive(&bad_opts).unwrap_err();
        assert!(matches!(bad_err.root(), Error::PairingFailed { .. }));
        assert!(!dest_lmg.exists());

        // 2. Second attempt with the genuine PIN succeeds and verifies end-to-end.
        let good_opts = ReceiveOptions::new(endpoint, "604-829".to_string(), dest_lmg.clone());
        let recv_report = receive_archive(&good_opts).unwrap();
        let send_report = sender_thread.join().unwrap();

        assert_eq!(recv_report.source_device, "LAPTOP-OLD");
        assert_eq!(recv_report.resumed_from_bytes, 0);
        assert_eq!(recv_report.archive_bytes, send_report.archive_bytes);
        assert_eq!(recv_report.archive_sha256, send_report.archive_sha256);

        let summary = packager::inspect(&dest_lmg).unwrap();
        assert_eq!(summary.user_file_count, 1);
    }

    #[test]
    fn resumes_interrupted_part_file_from_saved_byte_offset() {
        let dir = tempfile::tempdir().unwrap();
        let source_lmg = build_sample_archive(dir.path());
        let full_bytes = fs::read(&source_lmg).unwrap();
        let full_sha = hasher::hash_file(&source_lmg).unwrap();

        let dest_lmg = dir.path().join("resumed.lmg");
        let cut = full_bytes.len() / 2;

        // Pre-seed `.part` and `.part.meta` simulating a Wi-Fi drop at 50%.
        fs::write(part_file_path(&dest_lmg), &full_bytes[..cut]).unwrap();
        fs::write(
            part_meta_path(&dest_lmg),
            serde_json::to_vec(&PartMetadata {
                archive_bytes: full_bytes.len() as u64,
                archive_sha256: full_sha.clone(),
            })
            .unwrap(),
        )
        .unwrap();

        let mut send_opts = SendOptions::new(
            source_lmg,
            "918273".to_string(),
            "Windows 11 (build 26200)".to_string(),
        );
        send_opts.bind_addr = SocketAddr::from(([127, 0, 0, 1], 0));
        send_opts.advertise_mdns = false;

        let (ready_tx, ready_rx) = mpsc::channel();
        let sender_thread = thread::spawn(move || {
            send_archive_with_progress(
                &send_opts,
                &|ready| {
                    let _ = ready_tx.send(ready.clone());
                },
                &NoopProgress,
                &CancelToken::new(),
            )
            .unwrap()
        });

        let ready = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let recv_opts = ReceiveOptions::new(
            format!("127.0.0.1:{}", ready.bind_port),
            "918273".to_string(),
            dest_lmg.clone(),
        );

        let recv_report = receive_archive(&recv_opts).unwrap();
        let send_report = sender_thread.join().unwrap();

        assert_eq!(recv_report.resumed_from_bytes, cut as u64);
        assert_eq!(send_report.resumed_from_bytes, cut as u64);
        assert_eq!(
            send_report.bytes_streamed,
            (full_bytes.len() - cut) as u64,
            "only the remaining tail bytes should be transmitted over TCP"
        );
        assert_eq!(hasher::hash_file(&dest_lmg).unwrap(), full_sha);
        assert!(!part_file_path(&dest_lmg).exists());
        assert!(!part_meta_path(&dest_lmg).exists());
    }

    #[test]
    fn sender_aborts_promptly_when_cancel_token_is_triggered() {
        let dir = tempfile::tempdir().unwrap();
        let source_lmg = build_sample_archive(dir.path());

        let mut send_opts =
            SendOptions::new(source_lmg, "123456".to_string(), "Windows 11".to_string());
        send_opts.bind_addr = SocketAddr::from(([127, 0, 0, 1], 0));
        send_opts.advertise_mdns = false;

        let cancel = CancelToken::new();
        let cancel_clone = cancel.clone();
        let (ready_tx, ready_rx) = mpsc::channel();

        let handle = thread::spawn(move || {
            send_archive_with_progress(
                &send_opts,
                &|ready| {
                    let _ = ready_tx.send(ready.bind_port);
                },
                &NoopProgress,
                &cancel_clone,
            )
        });

        let _port = ready_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        cancel.cancel();

        let err = handle.join().unwrap().unwrap_err();
        assert!(err.is_cancelled());
    }
}
