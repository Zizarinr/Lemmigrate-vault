# Security Policy

## Supported Versions

Lemmigrate is currently in active pre-1.0 open-source development (`0.x` releases). Security fixes are applied to the latest release on `main`.

| Version | Supported |
| ------- | --------- |
| `0.3.x` | Yes |
| `< 0.3` | No (upgrade to latest release) |

---

## Security Model & Data Sensitivity

### 1. Plaintext Wi-Fi Keys inside `.lmg` Archives
When Wi-Fi migration (`MOD.02`) is enabled, Windows exports wireless profiles via `netsh wlan export profile key=clear`, which embeds network PSKs/passphrases in plaintext XML under `settings/wifi/*.xml` so the target PC can reconnect seamlessly.
- **Treat every `.lmg` archive containing Wi-Fi profiles with the same care as a password export.**
- Delete `.lmg` files from shared USB drives after migration, or disable Wi-Fi export (`--no-wifi` in CLI / uncheck `MOD.02` in GUI).

### 2. Archive Integrity & Path Traversal Protection
- **Mandatory SHA-256 Verification**: `restore` re-computes the SHA-256 digest of every extracted file against `manifest.json` in an isolated staging directory before touching the target user profile. Any missing or modified file aborts the restore (`Error::VerificationFailed`).
- **Path Sanitization**: `manifest::normalize_archive_path` rejects parent-directory traversal (`..`), absolute paths, UNC prefixes, and Windows drive letters (`C:`), preventing zip-slip / tar-slip writes outside the target profile directory.
- **Non-Destructive Default**: Existing files on the target PC are never overwritten unless `--overwrite` (or `SAFE.02` in the GUI) is explicitly enabled.

### 3. Direct LAN / Wi-Fi Transfer (`OP.03`)
- **SPAKE2 PAKE (`Ed25519Group`)**: 6-digit pairing PINs never travel across the network in plaintext or static hashed form. Passive Wi-Fi eavesdroppers cannot perform offline brute-force dictionary attacks against captured handshakes.
- **Authenticated Encryption**: Post-handshake frames are encrypted and authenticated with directional **ChaCha20-Poly1305** keys derived via **HKDF-SHA256** over the full SPAKE2 transcript, using strictly monotonic 64-bit sequence nonces to prevent replay, reordering, or reflection.
- **Online Brute-Force Lockout**: Each sender session aborts automatically after `5` failed PIN handshakes (`MAX_PIN_ATTEMPTS`), and frames are hard-capped at `1 MiB` (`MAX_FRAME_BYTES`) to prevent memory-exhaustion attacks.

---

## Reporting a Vulnerability

**Please do not open a public GitHub issue for security vulnerabilities** (such as path traversal, cryptographic flaws in LAN pairing, command injection, or privilege escalation).

Instead, please report vulnerabilities privately through **[GitHub Private Vulnerability Reporting](https://github.com/Zizarinr/Lemmigrate-vault/security/advisories/new)** on this repository.

Please include:
1. Affected version / commit hash and Windows build.
2. Clear reproduction steps or a minimal proof-of-concept.
3. Impact assessment (what an attacker on the local network or via a crafted `.lmg` file could achieve).

We aim to acknowledge reports within **72 hours** and coordinate a patch and advisory credit with you before public disclosure.
