//! 6-digit PIN SPAKE2 handshake and directional ChaCha20-Poly1305 transport.
//!
//! A human-friendly 6-digit PIN has only $10^6$ possible values, so deriving an
//! encryption key directly from a hash of the PIN would allow any passive Wi-Fi
//! observer to brute-force recorded traffic offline in milliseconds.
//!
//! Instead, both peers run **SPAKE2** over `Ed25519Group`:
//! 1. Neither peer transmits the PIN or any static hash of it.
//! 2. A passive eavesdropper learns zero offline-verifiable information about
//!    the PIN from the 33-byte ephemeral curve points.
//! 3. An active attacker gets at most one online guess per connection before key
//!    confirmation fails and the sender increments its bounded attempt counter.
//! 4. **HKDF-SHA256** binds the transcript (`msg_a || msg_b`) and expands four
//!    domain-separated 256-bit keys: two confirmation tags (`confirm_a`,
//!    `confirm_b`) and two directional **ChaCha20-Poly1305** AEAD keys.

use std::io::{Read, Write};

use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use hkdf::Hkdf;
use sha2::Sha256;
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::error::{Error, Result};

/// Number of decimal digits in a pairing PIN.
pub const PIN_DIGITS: usize = 6;

/// Wire magic identifying the Lemmigrate LAN transfer protocol v1.
const PROTOCOL_MAGIC: &[u8; 8] = b"LMGNET01";

/// SPAKE2 role identity for the Receiver (New PC / Client / Role A).
const CLIENT_IDENTITY: &[u8] = b"lemmigrate-lan-receiver-v1";

/// SPAKE2 role identity for the Sender (Old PC / Server / Role B).
const SERVER_IDENTITY: &[u8] = b"lemmigrate-lan-sender-v1";

/// Maximum encrypted frame payload accepted on the wire (1 MiB) to prevent OOM
/// from malformed or hostile length prefixes.
pub const MAX_FRAME_BYTES: usize = 1024 * 1024;

/// Confirmation status byte sent by the server after checking `confirm_a`.
const CONFIRM_OK: u8 = 0x01;
const CONFIRM_REJECTED: u8 = 0x00;

/// Direction domain bytes embedded into the upper byte of each 96-bit AEAD nonce.
const DIR_CLIENT_TO_SERVER: u8 = 0xA1;
const DIR_SERVER_TO_CLIENT: u8 = 0xB2;

/// Generates a cryptographically uniform 6-digit numeric PIN (`"000000"`..=`"999999"`).
///
/// Uses OS CSPRNG (`getrandom`) with rejection sampling to eliminate modulo bias.
///
/// # Errors
///
/// Returns [`Error::Network`] if the OS random number generator is unavailable.
pub fn generate_pin() -> Result<String> {
    // Largest multiple of 1_000_000 that fits in u32 (4_294 * 1_000_000).
    const LIMIT: u32 = 4_294_000_000;

    loop {
        let mut buf = [0u8; 4];
        getrandom::fill(&mut buf).map_err(|err| Error::Network {
            detail: format!("OS CSPRNG unavailable while generating PIN: {err}"),
        })?;
        let sample = u32::from_le_bytes(buf);
        if sample < LIMIT {
            return Ok(format!("{:06}", sample % 1_000_000));
        }
    }
}

/// Normalises a user-entered 6-digit PIN, stripping spaces and hyphens.
///
/// Accepts inputs such as `"482910"`, `"482-910"`, or `"482 910"`.
///
/// # Errors
///
/// Returns [`Error::PairingFailed`] if the normalised string does not consist of
/// exactly [`PIN_DIGITS`] ASCII decimal digits.
pub fn normalize_pin(raw: &str) -> Result<String> {
    let cleaned: String = raw
        .chars()
        .filter(|ch| !ch.is_ascii_whitespace() && *ch != '-')
        .collect();

    if cleaned.len() != PIN_DIGITS || !cleaned.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::PairingFailed {
            detail: format!("PIN must contain exactly {PIN_DIGITS} digits (0-9)"),
        });
    }

    Ok(cleaned)
}

/// Authenticated, encrypted bidirectional frame channel over any [`Read`] + [`Write`] stream.
pub struct EncryptedChannel<S> {
    stream: S,
    send_cipher: ChaCha20Poly1305,
    recv_cipher: ChaCha20Poly1305,
    send_dir: u8,
    recv_dir: u8,
    send_seq: u64,
    recv_seq: u64,
}

impl<S: Read + Write> EncryptedChannel<S> {
    /// Performs the Sender (Server / Role B) side of the SPAKE2 PIN handshake.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PairingFailed`] if the PIN is invalid or does not match
    /// the peer's PIN, or an I/O / [`Error::Network`] error on framing failure.
    pub fn handshake_server(mut stream: S, pin: &str) -> Result<Self> {
        let normalized = normalize_pin(pin)?;

        // 1. Exchange protocol magic banner.
        stream.write_all(PROTOCOL_MAGIC)?;
        stream.flush()?;
        let mut peer_magic = [0u8; 8];
        stream.read_exact(&mut peer_magic)?;
        if &peer_magic != PROTOCOL_MAGIC {
            return Err(Error::Network {
                detail: "peer did not speak the Lemmigrate LAN protocol (LMGNET01)".to_string(),
            });
        }

        // 2. SPAKE2 Role B exchange.
        let (spake, msg_b) = Spake2::<Ed25519Group>::start_b(
            &Password::new(normalized.as_bytes()),
            &Identity::new(CLIENT_IDENTITY),
            &Identity::new(SERVER_IDENTITY),
        );
        let msg_a = read_raw_frame(&mut stream, 256)?;
        write_raw_frame(&mut stream, &msg_b)?;
        stream.flush()?;

        let shared = spake.finish(&msg_a).map_err(|_| Error::PairingFailed {
            detail: "SPAKE2 key exchange rejected peer message".to_string(),
        })?;

        let keys = derive_session_keys(&shared, &msg_a, &msg_b)?;

        // 3. Verify client confirmation tag before revealing server confirmation tag.
        let client_tag = read_raw_frame(&mut stream, 64)?;
        if !constant_time_eq(&client_tag, &keys.confirm_a) {
            let _ = write_raw_frame(&mut stream, &[CONFIRM_REJECTED]);
            let _ = stream.flush();
            return Err(Error::PairingFailed {
                detail: "6-digit pairing PIN mismatch".to_string(),
            });
        }

        let mut reply = Vec::with_capacity(1 + keys.confirm_b.len());
        reply.push(CONFIRM_OK);
        reply.extend_from_slice(&keys.confirm_b);
        write_raw_frame(&mut stream, &reply)?;
        stream.flush()?;

        Ok(Self {
            stream,
            send_cipher: ChaCha20Poly1305::new(Key::from_slice(&keys.b_to_a_key)),
            recv_cipher: ChaCha20Poly1305::new(Key::from_slice(&keys.a_to_b_key)),
            send_dir: DIR_SERVER_TO_CLIENT,
            recv_dir: DIR_CLIENT_TO_SERVER,
            send_seq: 0,
            recv_seq: 0,
        })
    }

    /// Performs the Receiver (Client / Role A) side of the SPAKE2 PIN handshake.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PairingFailed`] if the PIN is invalid or rejected by the
    /// sender, or an I/O / [`Error::Network`] error on framing failure.
    pub fn handshake_client(mut stream: S, pin: &str) -> Result<Self> {
        let normalized = normalize_pin(pin)?;

        // 1. Exchange protocol magic banner.
        stream.write_all(PROTOCOL_MAGIC)?;
        stream.flush()?;
        let mut peer_magic = [0u8; 8];
        stream.read_exact(&mut peer_magic)?;
        if &peer_magic != PROTOCOL_MAGIC {
            return Err(Error::Network {
                detail: "peer did not speak the Lemmigrate LAN protocol (LMGNET01)".to_string(),
            });
        }

        // 2. SPAKE2 Role A exchange.
        let (spake, msg_a) = Spake2::<Ed25519Group>::start_a(
            &Password::new(normalized.as_bytes()),
            &Identity::new(CLIENT_IDENTITY),
            &Identity::new(SERVER_IDENTITY),
        );
        write_raw_frame(&mut stream, &msg_a)?;
        stream.flush()?;
        let msg_b = read_raw_frame(&mut stream, 256)?;

        let shared = spake.finish(&msg_b).map_err(|_| Error::PairingFailed {
            detail: "SPAKE2 key exchange rejected peer message".to_string(),
        })?;

        let keys = derive_session_keys(&shared, &msg_a, &msg_b)?;

        // 3. Send client confirmation tag and verify server confirmation response.
        write_raw_frame(&mut stream, &keys.confirm_a)?;
        stream.flush()?;

        let server_reply = read_raw_frame(&mut stream, 64)?;
        if server_reply.first().copied() != Some(CONFIRM_OK)
            || !constant_time_eq(server_reply.get(1..).unwrap_or_default(), &keys.confirm_b)
        {
            return Err(Error::PairingFailed {
                detail: "6-digit pairing PIN rejected by sender".to_string(),
            });
        }

        Ok(Self {
            stream,
            send_cipher: ChaCha20Poly1305::new(Key::from_slice(&keys.a_to_b_key)),
            recv_cipher: ChaCha20Poly1305::new(Key::from_slice(&keys.b_to_a_key)),
            send_dir: DIR_CLIENT_TO_SERVER,
            recv_dir: DIR_SERVER_TO_CLIENT,
            send_seq: 0,
            recv_seq: 0,
        })
    }

    /// Encrypts and writes one authenticated frame to the underlying stream.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Network`] if `plaintext` exceeds [`MAX_FRAME_BYTES`] or
    /// the sequence counter overflows, or an I/O error if writing fails.
    pub fn send_frame(&mut self, plaintext: &[u8]) -> Result<()> {
        if plaintext.len() > MAX_FRAME_BYTES {
            return Err(Error::Network {
                detail: format!(
                    "outbound frame of {} bytes exceeds maximum {MAX_FRAME_BYTES}",
                    plaintext.len()
                ),
            });
        }

        let nonce_bytes = build_nonce(self.send_dir, self.send_seq);
        self.send_seq = self.send_seq.checked_add(1).ok_or_else(|| Error::Network {
            detail: "AEAD outbound sequence counter exhausted".to_string(),
        })?;

        let ciphertext = self
            .send_cipher
            .encrypt(Nonce::from_slice(&nonce_bytes), plaintext)
            .map_err(|_| Error::PairingFailed {
                detail: "AEAD frame encryption failed".to_string(),
            })?;

        write_raw_frame(&mut self.stream, &ciphertext)?;
        Ok(())
    }

    /// Flushes the underlying transport stream.
    ///
    /// # Errors
    ///
    /// Returns an I/O error if flushing fails.
    pub fn flush(&mut self) -> Result<()> {
        self.stream.flush()?;
        Ok(())
    }

    /// Reads, authenticates, and decrypts the next frame from the peer.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PairingFailed`] if the Poly1305 authentication tag fails
    /// verification (indicating tampering or out-of-order frames), or an I/O /
    /// [`Error::Network`] error if reading fails.
    pub fn recv_frame(&mut self) -> Result<Vec<u8>> {
        // Ciphertext carries a 16-byte Poly1305 authentication tag.
        let ciphertext = read_raw_frame(&mut self.stream, MAX_FRAME_BYTES + 16)?;
        let nonce_bytes = build_nonce(self.recv_dir, self.recv_seq);
        self.recv_seq = self.recv_seq.checked_add(1).ok_or_else(|| Error::Network {
            detail: "AEAD inbound sequence counter exhausted".to_string(),
        })?;

        self.recv_cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())
            .map_err(|_| Error::PairingFailed {
                detail: "AEAD authentication tag mismatch on received frame".to_string(),
            })
    }

    /// Returns a shared reference to the underlying stream.
    #[must_use]
    pub const fn get_ref(&self) -> &S {
        &self.stream
    }
}

struct SessionKeys {
    a_to_b_key: [u8; 32],
    b_to_a_key: [u8; 32],
    confirm_a: [u8; 32],
    confirm_b: [u8; 32],
}

fn derive_session_keys(shared: &[u8], msg_a: &[u8], msg_b: &[u8]) -> Result<SessionKeys> {
    let mut transcript = Vec::with_capacity(PROTOCOL_MAGIC.len() + msg_a.len() + msg_b.len());
    transcript.extend_from_slice(PROTOCOL_MAGIC);
    transcript.extend_from_slice(msg_a);
    transcript.extend_from_slice(msg_b);

    let hk = Hkdf::<Sha256>::new(Some(&transcript), shared);
    let mut a_to_b_key = [0u8; 32];
    let mut b_to_a_key = [0u8; 32];
    let mut confirm_a = [0u8; 32];
    let mut confirm_b = [0u8; 32];

    let expand_err = || Error::Network {
        detail: "HKDF-SHA256 expansion failed".to_string(),
    };
    hk.expand(b"lemmigrate/v1/key/a-to-b", &mut a_to_b_key)
        .map_err(|_| expand_err())?;
    hk.expand(b"lemmigrate/v1/key/b-to-a", &mut b_to_a_key)
        .map_err(|_| expand_err())?;
    hk.expand(b"lemmigrate/v1/confirm/a", &mut confirm_a)
        .map_err(|_| expand_err())?;
    hk.expand(b"lemmigrate/v1/confirm/b", &mut confirm_b)
        .map_err(|_| expand_err())?;

    Ok(SessionKeys {
        a_to_b_key,
        b_to_a_key,
        confirm_a,
        confirm_b,
    })
}

const fn build_nonce(direction: u8, seq: u64) -> [u8; 12] {
    let s = seq.to_be_bytes();
    [
        direction, 0, 0, 0, s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn write_raw_frame<W: Write>(writer: &mut W, payload: &[u8]) -> Result<()> {
    let len = u32::try_from(payload.len()).map_err(|_| Error::Network {
        detail: "frame payload length exceeds u32::MAX".to_string(),
    })?;
    writer.write_all(&len.to_be_bytes())?;
    writer.write_all(payload)?;
    Ok(())
}

fn read_raw_frame<R: Read>(reader: &mut R, max_len: usize) -> Result<Vec<u8>> {
    let mut len_buf = [0u8; 4];
    reader.read_exact(&mut len_buf)?;
    let len = usize::try_from(u32::from_be_bytes(len_buf)).map_err(|_| Error::Network {
        detail: "frame length cannot fit in platform usize".to_string(),
    })?;

    if len > max_len {
        return Err(Error::Network {
            detail: format!("inbound frame length {len} exceeds limit {max_len}"),
        });
    }

    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::net::{TcpListener, TcpStream};
    use std::thread;

    #[test]
    fn generates_and_normalizes_six_digit_pins() {
        let pin = generate_pin().unwrap();
        assert_eq!(pin.len(), 6);
        assert!(pin.bytes().all(|b| b.is_ascii_digit()));

        assert_eq!(normalize_pin("482-910").unwrap(), "482910");
        assert_eq!(normalize_pin(" 482 910 ").unwrap(), "482910");
        assert!(normalize_pin("12345").is_err());
        assert!(normalize_pin("1234567").is_err());
        assert!(normalize_pin("12a456").is_err());
    }

    #[test]
    fn spake2_handshake_succeeds_with_matching_pin_and_streams_bidirectional_frames() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (sock, _) = listener.accept().unwrap();
            let mut chan = EncryptedChannel::handshake_server(sock, "739-204").unwrap();
            let hello = chan.recv_frame().unwrap();
            assert_eq!(hello, b"hello from new laptop");
            chan.send_frame(b"archive chunk #1").unwrap();
            chan.send_frame(b"archive chunk #2").unwrap();
            chan.flush().unwrap();
        });

        let client_sock = TcpStream::connect(addr).unwrap();
        let mut client = EncryptedChannel::handshake_client(client_sock, "739 204").unwrap();
        client.send_frame(b"hello from new laptop").unwrap();
        client.flush().unwrap();

        assert_eq!(client.recv_frame().unwrap(), b"archive chunk #1");
        assert_eq!(client.recv_frame().unwrap(), b"archive chunk #2");
        server.join().unwrap();
    }

    #[test]
    fn spake2_handshake_rejects_mismatched_pin_on_both_sides() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let server = thread::spawn(move || {
            let (sock, _) = listener.accept().unwrap();
            let err = EncryptedChannel::handshake_server(sock, "111222")
                .err()
                .expect("expected PIN mismatch error");
            assert!(matches!(err.root(), Error::PairingFailed { .. }));
        });

        let client_sock = TcpStream::connect(addr).unwrap();
        let err = EncryptedChannel::handshake_client(client_sock, "999888")
            .err()
            .expect("expected client PIN rejection");
        assert!(matches!(err.root(), Error::PairingFailed { .. }));
        server.join().unwrap();
    }
}
