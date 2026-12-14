//! Nexus Share — End-to-end encrypted local Wi-Fi file transfer over dedicated TCP streams.
//!
//! Protocol (`NXSH` v1):
//! - Mutual authentication via HMAC-SHA256 derived from the QR-paired session token.
//! - Per-session forward secrecy via Ephemeral ECDH P-256 (`secp256r1`) + HKDF-SHA256.
//! - Every metadata and payload frame is encrypted and authenticated with AES-256-GCM.
//! - Zero mDNS/BLE discovery beacons (no conflicts with Inex Island or system receivers).
//! - Streams fixed 512 KB chunks straight to `.nxpart` temp files and atomically renames after SHA-256 check.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ring::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, ECDH_P256};
use ring::digest::{self, Context as DigestContext, SHA256};
use ring::hkdf::{self, HKDF_SHA256};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};
use windows_sys::Win32::System::Com::CoTaskMemFree as SysCoTaskMemFree;
use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::companion;
use crate::island_bridge;
use crate::settings::{save_settings, AuraSettings};

pub const PC_SHARE_PORT: u16 = 41782;
pub const PHONE_SHARE_PORT: u16 = 41783;

const MAGIC: &[u8; 4] = b"NXSH";
const PROTO_VER: u8 = 1;
const DIR_PHONE_TO_PC: u8 = 1;
const DIR_PC_TO_PHONE: u8 = 2;

const PUB_KEY_LEN: usize = 65;
const SALT_LEN: usize = 16;
const MAC_LEN: usize = 32;
const CHUNK_SIZE: usize = 512 * 1024;
const MAX_FRAME_BYTES: usize = 1024 * 1024 + 8192;
const IO_BUF_BYTES: usize = 1024 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const IO_TIMEOUT: Duration = Duration::from_secs(30);

const FRAME_MANIFEST: u8 = 0x01;
const FRAME_FILE_START: u8 = 0x02;
const FRAME_FILE_CHUNK: u8 = 0x03;
const FRAME_FILE_END: u8 = 0x04;
const FRAME_SESSION_END: u8 = 0x05;
const FRAME_ACK: u8 = 0x06;

const PREFIX_C2S: [u8; 4] = [b'C', b'2', b'S', 1];
const PREFIX_S2C: [u8; 4] = [b'S', b'2', b'C', 2];

static LISTENER_STARTED: AtomicBool = AtomicBool::new(false);
static TX_BUSY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShareFileEntry {
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub mime: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ManifestPayload {
    device: String,
    total_bytes: u64,
    files: Vec<ShareFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FileStartPayload {
    index: usize,
    name: String,
    size: u64,
    #[serde(default)]
    mime: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShareInfo {
    pub save_dir: String,
    pub port: u16,
    pub phone_port: u16,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShareSummary {
    pub count: usize,
    pub total_bytes: u64,
    pub mbps: f64,
}

#[derive(Debug, Clone, Serialize)]
struct ShareUiEvent {
    kind: &'static str,
    dir: &'static str,
    device: String,
    name: String,
    count: usize,
    pct: u8,
    mbps: f64,
    size_bytes: u64,
    saved_path: String,
    message: String,
}

// ───────────────────────── Cryptography helpers ─────────────────────────

struct SessionKeys {
    c2s: LessSafeKey,
    s2c: LessSafeKey,
}

struct AeadNonceSequence(Nonce);

fn build_nonce(prefix: [u8; 4], seq: u64) -> Nonce {
    let mut raw = [0u8; 12];
    raw[..4].copy_from_slice(&prefix);
    raw[4..].copy_from_slice(&seq.to_le_bytes());
    Nonce::assume_unique_for_key(raw)
}

fn build_aad(frame_type: u8, seq: u64) -> [u8; 9] {
    let mut aad = [0u8; 9];
    aad[0] = frame_type;
    aad[1..].copy_from_slice(&seq.to_le_bytes());
    aad
}

fn token_secret_hash(auth_token: &str) -> digest::Digest {
    digest::digest(&SHA256, auth_token.as_bytes())
}

fn client_proof(token_hash: &[u8], client_pub: &[u8], client_salt: &[u8]) -> hmac::Tag {
    let key = hmac::Key::new(hmac::HMAC_SHA256, token_hash);
    let mut ctx = hmac::Context::with_key(&key);
    ctx.update(b"NXSH1-CLIENT");
    ctx.update(client_pub);
    ctx.update(client_salt);
    ctx.sign()
}

fn server_proof(
    token_hash: &[u8],
    client_pub: &[u8],
    server_pub: &[u8],
    client_salt: &[u8],
    server_salt: &[u8],
) -> hmac::Tag {
    let key = hmac::Key::new(hmac::HMAC_SHA256, token_hash);
    let mut ctx = hmac::Context::with_key(&key);
    ctx.update(b"NXSH1-SERVER");
    ctx.update(client_pub);
    ctx.update(server_pub);
    ctx.update(client_salt);
    ctx.update(server_salt);
    ctx.sign()
}

fn derive_session_keys(
    shared_secret: &[u8],
    token_hash: &[u8],
    client_salt: &[u8],
    server_salt: &[u8],
) -> Result<SessionKeys, String> {
    let mut salt_buf = Vec::with_capacity(token_hash.len() + client_salt.len() + server_salt.len());
    salt_buf.extend_from_slice(token_hash);
    salt_buf.extend_from_slice(client_salt);
    salt_buf.extend_from_slice(server_salt);

    let salt = hkdf::Salt::new(HKDF_SHA256, &salt_buf);
    let prk = salt.extract(shared_secret);

    let c2s = expand_aead_key(&prk, b"nexus-share-c2s-v1")?;
    let s2c = expand_aead_key(&prk, b"nexus-share-s2c-v1")?;
    Ok(SessionKeys { c2s, s2c })
}

struct AeadKeyLen;
impl hkdf::KeyType for AeadKeyLen {
    fn len(&self) -> usize {
        32
    }
}

fn expand_aead_key(prk: &hkdf::Prk, info: &[u8]) -> Result<LessSafeKey, String> {
    let info_slices = [info];
    let okm = prk
        .expand(&info_slices, AeadKeyLen)
        .map_err(|_| "HKDF expand failed".to_string())?;
    let mut key_bytes = [0u8; 32];
    okm.fill(&mut key_bytes)
        .map_err(|_| "HKDF fill failed".to_string())?;
    let unbound = UnboundKey::new(&aead::AES_256_GCM, &key_bytes)
        .map_err(|_| "AEAD key initialization failed".to_string())?;
    Ok(LessSafeKey::new(unbound))
}

fn tune_transfer_stream(stream: &TcpStream) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));
}

fn write_encrypted_frame_buf<W: Write>(
    writer: &mut W,
    key: &LessSafeKey,
    prefix: [u8; 4],
    seq: &mut u64,
    frame_type: u8,
    plaintext: &[u8],
    scratch: &mut Vec<u8>,
) -> Result<(), String> {
    if plaintext.len() > MAX_FRAME_BYTES.saturating_sub(16) {
        return Err("Frame exceeds maximum size".into());
    }
    let cur_seq = *seq;
    *seq = cur_seq.checked_add(1).ok_or("Frame sequence overflow")?;

    scratch.clear();
    scratch.extend_from_slice(plaintext);
    let nonce = build_nonce(prefix, cur_seq);
    let aad = build_aad(frame_type, cur_seq);
    key.seal_in_place_append_tag(nonce, Aad::from(&aad), scratch)
        .map_err(|_| "AES-GCM encryption failed".to_string())?;

    let ct_len = u32::try_from(scratch.len()).map_err(|_| "Encrypted frame too large")?;
    let mut hdr = [0u8; 5];
    hdr[0] = frame_type;
    hdr[1..].copy_from_slice(&ct_len.to_le_bytes());
    writer
        .write_all(&hdr)
        .and_then(|_| writer.write_all(scratch))
        .map_err(|e| format!("Socket write failed: {e}"))
}

fn write_encrypted_frame<W: Write>(
    writer: &mut W,
    key: &LessSafeKey,
    prefix: [u8; 4],
    seq: &mut u64,
    frame_type: u8,
    plaintext: &[u8],
) -> Result<(), String> {
    let mut scratch = Vec::with_capacity(plaintext.len() + 32);
    write_encrypted_frame_buf(writer, key, prefix, seq, frame_type, plaintext, &mut scratch)
}

fn read_encrypted_frame_into<'a, R: Read>(
    reader: &mut R,
    key: &LessSafeKey,
    prefix: [u8; 4],
    seq: &mut u64,
    scratch: &'a mut Vec<u8>,
) -> Result<(u8, &'a [u8]), String> {
    let mut hdr = [0u8; 5];
    reader
        .read_exact(&mut hdr)
        .map_err(|e| format!("Socket read header failed: {e}"))?;
    let frame_type = hdr[0];
    let ct_len = u32::from_le_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
    if !(16..=MAX_FRAME_BYTES).contains(&ct_len) {
        return Err(format!("Invalid encrypted frame length: {ct_len}"));
    }

    scratch.resize(ct_len, 0);
    reader
        .read_exact(scratch)
        .map_err(|e| format!("Socket read payload failed: {e}"))?;

    let cur_seq = *seq;
    *seq = cur_seq.checked_add(1).ok_or("Frame sequence overflow")?;
    let nonce = AeadNonceSequence(build_nonce(prefix, cur_seq)).0;
    let aad = build_aad(frame_type, cur_seq);
    let plain = key
        .open_in_place(nonce, Aad::from(&aad), scratch)
        .map_err(|_| "AEAD authentication failed (tampered or mismatched key)".to_string())?;
    Ok((frame_type, plain))
}

#[cfg_attr(not(test), allow(dead_code))]
fn read_encrypted_frame<R: Read>(
    reader: &mut R,
    key: &LessSafeKey,
    prefix: [u8; 4],
    seq: &mut u64,
) -> Result<(u8, Vec<u8>), String> {
    let mut scratch = Vec::new();
    let (ft, plain) = read_encrypted_frame_into(reader, key, prefix, seq, &mut scratch)?;
    Ok((ft, plain.to_vec()))
}

// ───────────────────────── Filename & Path Safety ─────────────────────────

pub fn sanitize_filename(raw: &str) -> String {
    let leaf = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let filtered: String = leaf
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = filtered.trim().trim_end_matches(['.', ' ']).to_string();
    let base = if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "nexus-file".to_string()
    } else {
        trimmed
    };

    let stem = base.split('.').next().unwrap_or("");
    let upper = stem.to_ascii_uppercase();
    let reserved = matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if reserved {
        format!("_{base}")
    } else {
        base
    }
}

pub fn unique_dest_path(dir: &Path, safe_name: &str) -> PathBuf {
    let candidate = dir.join(safe_name);
    if !candidate.exists() && !part_path_for(&candidate).exists() {
        return candidate;
    }

    let path_obj = Path::new(safe_name);
    let stem = path_obj
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("nexus-file");
    let ext = path_obj.extension().and_then(|e| e.to_str());

    for n in 1..10_000u32 {
        let name = match ext {
            Some(e) if !e.is_empty() => format!("{stem} ({n}).{e}"),
            _ => format!("{stem} ({n})"),
        };
        let next = dir.join(name);
        if !next.exists() && !part_path_for(&next).exists() {
            return next;
        }
    }
    dir.join(format!("{stem}-{}", uuid::Uuid::new_v4().simple()))
}

fn part_path_for(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".nxpart");
    PathBuf::from(os)
}

pub fn default_save_dir() -> PathBuf {
    let mut raw: windows_sys::core::PWSTR = std::ptr::null_mut();
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut raw) };
    let base = if hr == 0 && !raw.is_null() {
        let mut len = 0usize;
        unsafe {
            while *raw.add(len) != 0 {
                len += 1;
            }
        }
        let slice = unsafe { std::slice::from_raw_parts(raw, len) };
        let path = PathBuf::from(String::from_utf16_lossy(slice));
        unsafe { SysCoTaskMemFree(raw as *const _) };
        path
    } else {
        std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("Downloads")
    };
    base.join("Nexus Share")
}

pub fn resolve_save_dir(settings: &AuraSettings) -> PathBuf {
    let configured = settings
        .companion
        .share_save_dir
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from);
    configured.unwrap_or_else(default_save_dir)
}

// ───────────────────────── Events & Pipe Emissions ─────────────────────────

fn emit_share_ui(app: Option<&AppHandle>, ev: ShareUiEvent) {
    if let Some(a) = app {
        let _ = a.emit("nexus-share-event", &ev);
    }
}

fn summarize_name(name: &str, count: usize) -> String {
    if count <= 1 {
        name.to_string()
    } else {
        format!("{count} files ({name})")
    }
}

fn calc_mbps(bytes: u64, elapsed: Duration) -> f64 {
    let secs = elapsed.as_secs_f64();
    if secs <= 0.001 || bytes == 0 {
        0.0
    } else {
        (bytes as f64 / (1024.0 * 1024.0)) / secs
    }
}

fn percent_of(done: u64, total: u64) -> u8 {
    (done.min(total) as u128 * 100)
        .checked_div(total as u128)
        .map(|p| p as u8)
        .unwrap_or(100)
}

// ───────────────────────── Encrypted Handshake ─────────────────────────

fn server_handshake(
    stream: &mut TcpStream,
    expected_dir: u8,
    auth_token: &str,
    module_enabled: bool,
) -> Result<(u8, SessionKeys), String> {
    let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT));

    let mut hello = [0u8; 4 + 1 + 1 + PUB_KEY_LEN + SALT_LEN + MAC_LEN];
    stream
        .read_exact(&mut hello)
        .map_err(|e| format!("Handshake read failed: {e}"))?;

    if &hello[0..4] != MAGIC || hello[4] != PROTO_VER {
        let _ = stream.write_all(&[1]);
        return Err("Unsupported Nexus Share header".into());
    }
    let dir = hello[5];
    if expected_dir != 0 && dir != expected_dir {
        let _ = stream.write_all(&[2]);
        return Err("Unexpected transfer direction".into());
    }
    if !module_enabled || auth_token.is_empty() {
        let _ = stream.write_all(&[2]);
        return Err("Phone Link is disabled or unpaired".into());
    }

    let client_pub = &hello[6..6 + PUB_KEY_LEN];
    let client_salt = &hello[6 + PUB_KEY_LEN..6 + PUB_KEY_LEN + SALT_LEN];
    let client_mac = &hello[6 + PUB_KEY_LEN + SALT_LEN..];

    let tok_hash = token_secret_hash(auth_token);
    let expected_mac = client_proof(tok_hash.as_ref(), client_pub, client_salt);
    if !constant_time_eq(expected_mac.as_ref(), client_mac) {
        let _ = stream.write_all(&[1]);
        return Err("Unauthorized Nexus Share client".into());
    }

    let rng = SystemRandom::new();
    let my_priv = EphemeralPrivateKey::generate(&ECDH_P256, &rng)
        .map_err(|_| "P-256 key generation failed".to_string())?;
    let my_pub = my_priv
        .compute_public_key()
        .map_err(|_| "P-256 public key compute failed".to_string())?;
    let my_pub_bytes = my_pub.as_ref();
    if my_pub_bytes.len() != PUB_KEY_LEN {
        return Err("Unexpected P-256 public key size".into());
    }

    let mut server_salt = [0u8; SALT_LEN];
    rng.fill(&mut server_salt)
        .map_err(|_| "CSPRNG fill failed".to_string())?;

    let shared_secret = agreement::agree_ephemeral(
        my_priv,
        &UnparsedPublicKey::new(&ECDH_P256, client_pub),
        |material| material.to_vec(),
    )
    .map_err(|_| "ECDH agreement failed (invalid peer key)".to_string())?;

    let s_proof = server_proof(
        tok_hash.as_ref(),
        client_pub,
        my_pub_bytes,
        client_salt,
        &server_salt,
    );

    let mut reply = Vec::with_capacity(1 + PUB_KEY_LEN + SALT_LEN + MAC_LEN);
    reply.push(0u8);
    reply.extend_from_slice(my_pub_bytes);
    reply.extend_from_slice(&server_salt);
    reply.extend_from_slice(s_proof.as_ref());
    stream
        .write_all(&reply)
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Handshake reply write failed: {e}"))?;

    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    let keys = derive_session_keys(&shared_secret, tok_hash.as_ref(), client_salt, &server_salt)?;
    Ok((dir, keys))
}

fn client_handshake(stream: &mut TcpStream, dir: u8, auth_token: &str) -> Result<SessionKeys, String> {
    let _ = stream.set_read_timeout(Some(HANDSHAKE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(HANDSHAKE_TIMEOUT));

    let rng = SystemRandom::new();
    let my_priv = EphemeralPrivateKey::generate(&ECDH_P256, &rng)
        .map_err(|_| "P-256 key generation failed".to_string())?;
    let my_pub = my_priv
        .compute_public_key()
        .map_err(|_| "P-256 public key compute failed".to_string())?;
    let client_pub = my_pub.as_ref();
    if client_pub.len() != PUB_KEY_LEN {
        return Err("Unexpected P-256 public key length".into());
    }

    let mut client_salt = [0u8; SALT_LEN];
    rng.fill(&mut client_salt)
        .map_err(|_| "CSPRNG fill failed".to_string())?;

    let tok_hash = token_secret_hash(auth_token);
    let c_mac = client_proof(tok_hash.as_ref(), client_pub, &client_salt);

    let mut hello = Vec::with_capacity(4 + 1 + 1 + PUB_KEY_LEN + SALT_LEN + MAC_LEN);
    hello.extend_from_slice(MAGIC);
    hello.push(PROTO_VER);
    hello.push(dir);
    hello.extend_from_slice(client_pub);
    hello.extend_from_slice(&client_salt);
    hello.extend_from_slice(c_mac.as_ref());
    stream
        .write_all(&hello)
        .and_then(|_| stream.flush())
        .map_err(|e| format!("Client handshake send failed: {e}"))?;

    let mut status = [0u8; 1];
    stream
        .read_exact(&mut status)
        .map_err(|e| format!("Handshake response failed: {e}"))?;
    if status[0] != 0 {
        return Err(match status[0] {
            1 => "Phone rejected session token (unpaired?)".into(),
            2 => "Phone link receiver busy or disabled".into(),
            code => format!("Handshake failed with status {code}"),
        });
    }

    let mut rest = [0u8; PUB_KEY_LEN + SALT_LEN + MAC_LEN];
    stream
        .read_exact(&mut rest)
        .map_err(|e| format!("Server key read failed: {e}"))?;
    let server_pub = &rest[0..PUB_KEY_LEN];
    let server_salt = &rest[PUB_KEY_LEN..PUB_KEY_LEN + SALT_LEN];
    let server_mac = &rest[PUB_KEY_LEN + SALT_LEN..];

    let expected_s_mac = server_proof(
        tok_hash.as_ref(),
        client_pub,
        server_pub,
        &client_salt,
        server_salt,
    );
    if !constant_time_eq(expected_s_mac.as_ref(), server_mac) {
        return Err("Server identity proof verification failed".into());
    }

    let shared_secret = agreement::agree_ephemeral(
        my_priv,
        &UnparsedPublicKey::new(&ECDH_P256, server_pub),
        |material| material.to_vec(),
    )
    .map_err(|_| "ECDH agreement failed".to_string())?;

    let _ = stream.set_read_timeout(Some(IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(IO_TIMEOUT));

    derive_session_keys(&shared_secret, tok_hash.as_ref(), &client_salt, server_salt)
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ───────────────────────── Incoming Transfer Receiver ─────────────────────────

pub fn start_share_server(state: Arc<Mutex<AuraSettings>>) {
    if LISTENER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::Builder::new()
        .name("NexusShareServer".to_string())
        .spawn(move || {
            let listener = match TcpListener::bind(("0.0.0.0", PC_SHARE_PORT)) {
                Ok(l) => l,
                Err(err) => {
                    eprintln!("Nexus Share could not bind :{PC_SHARE_PORT}: {err}");
                    LISTENER_STARTED.store(false, Ordering::SeqCst);
                    return;
                }
            };
            println!("Nexus Share encrypted listener ready on 0.0.0.0:{PC_SHARE_PORT}");
            for stream in listener.incoming().flatten() {
                let st = state.clone();
                std::thread::Builder::new()
                    .name("NexusShareRx".to_string())
                    .spawn(move || {
                        if let Err(err) = handle_incoming_connection(stream, &st) {
                            eprintln!("Nexus Share Rx rejected/failed: {err}");
                        }
                    })
                    .ok();
            }
        })
        .expect("Failed to spawn NexusShareServer");
}

fn handle_incoming_connection(
    mut stream: TcpStream,
    state: &Arc<Mutex<AuraSettings>>,
) -> Result<ShareSummary, String> {
    let (auth_token, paired_device, enabled, save_dir) = {
        let s = state.lock().map_err(|_| "Settings lock poisoned".to_string())?;
        (
            s.companion.auth_token.clone().unwrap_or_default(),
            s.companion
                .paired_device
                .clone()
                .unwrap_or_else(|| "Phone".to_string()),
            s.module_enabled("companion"),
            resolve_save_dir(&s),
        )
    };

    let (_dir, keys) = server_handshake(&mut stream, DIR_PHONE_TO_PC, &auth_token, enabled)?;
    receive_encrypted_session(stream, keys, &save_dir, &paired_device, state)
}

fn receive_encrypted_session(
    stream: TcpStream,
    keys: SessionKeys,
    save_dir: &Path,
    default_device: &str,
    state: &Arc<Mutex<AuraSettings>>,
) -> Result<ShareSummary, String> {
    fs::create_dir_all(save_dir).map_err(|e| format!("Failed to create save dir: {e}"))?;
    tune_transfer_stream(&stream);
    if let Ok(peer) = stream.peer_addr() {
        let ip = peer.ip().to_string();
        if ip != "127.0.0.1" && !ip.starts_with("::1") {
            let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
            if s.companion.auth_token.is_some() && s.companion.last_phone_ip.as_deref() != Some(&ip) {
                s.companion.last_phone_ip = Some(ip);
                save_settings(&mut s);
            }
        }
    }

    let app = companion::get_app_handle();
    let emit_island = {
        let s = state.lock().unwrap_or_else(|e| e.into_inner());
        s.island_animations && s.companion.island_animation
    };
    let save_dir_str = save_dir.to_string_lossy().to_string();

    let mut tcp_rx = BufReader::with_capacity(IO_BUF_BYTES, stream);
    let mut rx_scratch = Vec::with_capacity(CHUNK_SIZE + 64);
    let mut rx_seq = 0u64;
    let mut tx_seq = 0u64;
    let manifest: ManifestPayload = {
        let (ft, manifest_bytes) =
            read_encrypted_frame_into(&mut tcp_rx, &keys.c2s, PREFIX_C2S, &mut rx_seq, &mut rx_scratch)?;
        if ft != FRAME_MANIFEST {
            return Err("Expected encrypted manifest frame".into());
        }
        serde_json::from_slice(manifest_bytes).map_err(|e| format!("Invalid manifest: {e}"))?
    };
    if manifest.files.is_empty() {
        return Err("Manifest contains no files".into());
    }

    let sender_device = if manifest.device.trim().is_empty() {
        default_device.to_string()
    } else {
        manifest.device.clone()
    };
    let count = manifest.files.len();
    let first_name = sanitize_filename(&manifest.files[0].name);
    let summary_label = summarize_name(&first_name, count);
    let total_expected: u64 = manifest.files.iter().map(|f| f.size).sum();

    if emit_island {
        island_bridge::notify_share_start("rx", &sender_device, &summary_label, count, total_expected);
    }
    emit_share_ui(
        app.as_ref(),
        ShareUiEvent {
            kind: "start",
            dir: "rx",
            device: sender_device.clone(),
            name: summary_label.clone(),
            count,
            pct: 0,
            mbps: 0.0,
            size_bytes: total_expected,
            saved_path: String::new(),
            message: String::new(),
        },
    );

    let started = Instant::now();
    let mut total_written: u64 = 0;
    let mut last_pct: u8 = 0;
    let mut last_emit = Instant::now();
    let mut first_saved_path = PathBuf::new();

    for file_idx in 0..count {
        let file_meta: FileStartPayload = {
            let (ft, start_bytes) = read_encrypted_frame_into(
                &mut tcp_rx,
                &keys.c2s,
                PREFIX_C2S,
                &mut rx_seq,
                &mut rx_scratch,
            )?;
            if ft != FRAME_FILE_START {
                return notify_rx_fail(app.as_ref(), emit_island, "Expected FileStart frame");
            }
            serde_json::from_slice(start_bytes)
                .map_err(|e| format!("Invalid FileStart metadata: {e}"))?
        };
        let safe_name = sanitize_filename(&file_meta.name);
        let final_path = unique_dest_path(save_dir, &safe_name);
        let temp_path = part_path_for(&final_path);

        let file = File::create(&temp_path).map_err(|e| format!("Create temp file failed: {e}"))?;
        let mut writer = BufWriter::with_capacity(IO_BUF_BYTES, file);
        let mut hasher = DigestContext::new(&SHA256);
        let mut file_written: u64 = 0;

        loop {
            let (pkt_type, payload) = match read_encrypted_frame_into(
                &mut tcp_rx,
                &keys.c2s,
                PREFIX_C2S,
                &mut rx_seq,
                &mut rx_scratch,
            ) {
                Ok(v) => v,
                Err(e) => {
                    drop(writer);
                    let _ = fs::remove_file(&temp_path);
                    return notify_rx_fail(app.as_ref(), emit_island, &e);
                }
            };
            match pkt_type {
                FRAME_FILE_CHUNK => {
                    file_written = file_written.saturating_add(payload.len() as u64);
                    if file_written > file_meta.size {
                        drop(writer);
                        let _ = fs::remove_file(&temp_path);
                        return notify_rx_fail(
                            app.as_ref(),
                            emit_island,
                            "Sender exceeded declared file size",
                        );
                    }
                    hasher.update(payload);
                    if let Err(e) = writer.write_all(payload) {
                        drop(writer);
                        let _ = fs::remove_file(&temp_path);
                        return notify_rx_fail(app.as_ref(), emit_island, &format!("Disk write error: {e}"));
                    }
                    total_written = total_written.saturating_add(payload.len() as u64);
                    let pct = percent_of(total_written, total_expected);
                    if pct >= last_pct.saturating_add(2)
                        || last_emit.elapsed() >= Duration::from_millis(140)
                    {
                        last_pct = pct;
                        last_emit = Instant::now();
                        let mbps = calc_mbps(total_written, started.elapsed());
                        if emit_island {
                            island_bridge::notify_share_progress(
                                "rx",
                                &safe_name,
                                pct,
                                mbps,
                                file_idx + 1,
                                count,
                            );
                        }
                        emit_share_ui(
                            app.as_ref(),
                            ShareUiEvent {
                                kind: "progress",
                                dir: "rx",
                                device: sender_device.clone(),
                                name: safe_name.clone(),
                                count,
                                pct,
                                mbps,
                                size_bytes: total_written,
                                saved_path: String::new(),
                                message: String::new(),
                            },
                        );
                    }
                }
                FRAME_FILE_END => {
                    if file_written != file_meta.size {
                        drop(writer);
                        let _ = fs::remove_file(&temp_path);
                        return notify_rx_fail(app.as_ref(), emit_island, "File truncated before FileEnd");
                    }
                    if payload.len() != 32 {
                        drop(writer);
                        let _ = fs::remove_file(&temp_path);
                        return notify_rx_fail(app.as_ref(), emit_island, "Missing SHA-256 digest in FileEnd");
                    }
                    let actual_digest = hasher.finish();
                    if !constant_time_eq(actual_digest.as_ref(), payload) {
                        drop(writer);
                        let _ = fs::remove_file(&temp_path);
                        return notify_rx_fail(app.as_ref(), emit_island, "SHA-256 file integrity mismatch");
                    }
                    if let Err(e) = writer.flush() {
                        drop(writer);
                        let _ = fs::remove_file(&temp_path);
                        return notify_rx_fail(app.as_ref(), emit_island, &format!("Flush failed: {e}"));
                    }
                    drop(writer);
                    fs::rename(&temp_path, &final_path).map_err(|e| {
                        let _ = fs::remove_file(&temp_path);
                        format!("Rename failed: {e}")
                    })?;
                    if first_saved_path.as_os_str().is_empty() {
                        first_saved_path = final_path;
                    }
                    break;
                }
                other => {
                    drop(writer);
                    let _ = fs::remove_file(&temp_path);
                    return notify_rx_fail(app.as_ref(), emit_island, &format!("Unexpected frame {other}"));
                }
            }
        }
    }

    let (end_ft, _) = read_encrypted_frame_into(
        &mut tcp_rx,
        &keys.c2s,
        PREFIX_C2S,
        &mut rx_seq,
        &mut rx_scratch,
    )?;
    if end_ft != FRAME_SESSION_END {
        return notify_rx_fail(app.as_ref(), emit_island, "Expected SessionEnd frame");
    }

    let mut stream = tcp_rx.into_inner();
    write_encrypted_frame(&mut stream, &keys.s2c, PREFIX_S2C, &mut tx_seq, FRAME_ACK, b"OK")?;
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Both);

    let mbps = calc_mbps(total_written, started.elapsed());
    let saved_str = first_saved_path.to_string_lossy().to_string();
    if emit_island {
        island_bridge::notify_share_done(
            "rx",
            &sender_device,
            &summary_label,
            &saved_str,
            &save_dir_str,
            total_written,
            count,
            mbps,
        );
    }
    emit_share_ui(
        app.as_ref(),
        ShareUiEvent {
            kind: "done",
            dir: "rx",
            device: sender_device,
            name: summary_label,
            count,
            pct: 100,
            mbps,
            size_bytes: total_written,
            saved_path: saved_str,
            message: String::new(),
        },
    );

    Ok(ShareSummary {
        count,
        total_bytes: total_written,
        mbps,
    })
}

fn notify_rx_fail<T>(app: Option<&AppHandle>, emit_island: bool, msg: &str) -> Result<T, String> {
    if emit_island {
        island_bridge::notify_share_fail("rx", msg);
    }
    emit_share_ui(
        app,
        ShareUiEvent {
            kind: "fail",
            dir: "rx",
            device: String::new(),
            name: String::new(),
            count: 0,
            pct: 0,
            mbps: 0.0,
            size_bytes: 0,
            saved_path: String::new(),
            message: msg.to_string(),
        },
    );
    Err(msg.to_string())
}

// ───────────────────────── Outgoing Transfer Client ─────────────────────────

fn collect_files(paths: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in paths {
        let p = PathBuf::from(raw);
        collect_path_recursive(&p, 0, &mut seen, &mut out)?;
    }
    if out.is_empty() {
        return Err("No valid files selected".into());
    }
    Ok(out)
}

fn collect_path_recursive(
    p: &Path,
    depth: u8,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if depth > 16 {
        return Ok(());
    }
    let meta = fs::symlink_metadata(p).map_err(|e| format!("Cannot inspect {}: {e}", p.display()))?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_file() {
        if let Ok(canon) = p.canonicalize() {
            if seen.insert(canon) {
                out.push(p.to_path_buf());
            }
        }
    } else if meta.is_dir() {
        let entries = fs::read_dir(p).map_err(|e| format!("Read folder failed: {e}"))?;
        for entry in entries.flatten() {
            collect_path_recursive(&entry.path(), depth + 1, seen, out)?;
        }
    }
    Ok(())
}

pub fn send_files_to_addr(
    addr: SocketAddr,
    auth_token: &str,
    pc_name: &str,
    device_name: &str,
    paths: &[String],
    app: Option<&AppHandle>,
    emit_island: bool,
) -> Result<ShareSummary, String> {
    let files = collect_files(paths)?;
    let mut entries = Vec::with_capacity(files.len());
    let mut total_bytes: u64 = 0;
    for p in &files {
        let meta = fs::metadata(p).map_err(|e| format!("Read metadata failed: {e}"))?;
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("file")
            .to_string();
        let size = meta.len();
        total_bytes = total_bytes.saturating_add(size);
        entries.push(ShareFileEntry {
            name,
            size,
            mime: String::new(),
        });
    }

    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
        .map_err(|_| "Phone receiver unavailable — open Nexus Companion or turn on Background Receive".to_string())?;
    let keys = client_handshake(&mut stream, DIR_PC_TO_PHONE, auth_token)?;
    tune_transfer_stream(&stream);

    let count = entries.len();
    let summary_label = summarize_name(&entries[0].name, count);
    if emit_island {
        island_bridge::notify_share_start("tx", device_name, &summary_label, count, total_bytes);
    }
    emit_share_ui(
        app,
        ShareUiEvent {
            kind: "start",
            dir: "tx",
            device: device_name.to_string(),
            name: summary_label.clone(),
            count,
            pct: 0,
            mbps: 0.0,
            size_bytes: total_bytes,
            saved_path: String::new(),
            message: String::new(),
        },
    );

    let mut tcp_tx = BufWriter::with_capacity(IO_BUF_BYTES, stream);
    let mut tx_scratch = Vec::with_capacity(CHUNK_SIZE + 64);
    let mut tx_seq = 0u64;
    let mut rx_seq = 0u64;
    let manifest = ManifestPayload {
        device: pc_name.to_string(),
        total_bytes,
        files: entries.clone(),
    };
    let manifest_json = serde_json::to_vec(&manifest).map_err(|e| e.to_string())?;
    write_encrypted_frame_buf(
        &mut tcp_tx,
        &keys.c2s,
        PREFIX_C2S,
        &mut tx_seq,
        FRAME_MANIFEST,
        &manifest_json,
        &mut tx_scratch,
    )?;

    let started = Instant::now();
    let mut sent_total: u64 = 0;
    let mut last_pct: u8 = 0;
    let mut last_emit = Instant::now();
    let mut chunk_buf = vec![0u8; CHUNK_SIZE];

    for (idx, (path, entry)) in files.iter().zip(entries.iter()).enumerate() {
        let start_json = serde_json::to_vec(&FileStartPayload {
            index: idx,
            name: entry.name.clone(),
            size: entry.size,
            mime: String::new(),
        })
        .map_err(|e| e.to_string())?;
        write_encrypted_frame_buf(
            &mut tcp_tx,
            &keys.c2s,
            PREFIX_C2S,
            &mut tx_seq,
            FRAME_FILE_START,
            &start_json,
            &mut tx_scratch,
        )?;

        let file = File::open(path).map_err(|e| format!("Open {} failed: {e}", path.display()))?;
        let mut reader = BufReader::with_capacity(IO_BUF_BYTES, file);
        let mut hasher = DigestContext::new(&SHA256);

        loop {
            let n = reader
                .read(&mut chunk_buf)
                .map_err(|e| format!("Read file failed: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&chunk_buf[..n]);
            write_encrypted_frame_buf(
                &mut tcp_tx,
                &keys.c2s,
                PREFIX_C2S,
                &mut tx_seq,
                FRAME_FILE_CHUNK,
                &chunk_buf[..n],
                &mut tx_scratch,
            )?;
            sent_total = sent_total.saturating_add(n as u64);
            let pct = percent_of(sent_total, total_bytes);
            if pct >= last_pct.saturating_add(2)
                || last_emit.elapsed() >= Duration::from_millis(140)
            {
                last_pct = pct;
                last_emit = Instant::now();
                let mbps = calc_mbps(sent_total, started.elapsed());
                if emit_island {
                    island_bridge::notify_share_progress("tx", &entry.name, pct, mbps, idx + 1, count);
                }
                emit_share_ui(
                    app,
                    ShareUiEvent {
                        kind: "progress",
                        dir: "tx",
                        device: device_name.to_string(),
                        name: entry.name.clone(),
                        count,
                        pct,
                        mbps,
                        size_bytes: sent_total,
                        saved_path: String::new(),
                        message: String::new(),
                    },
                );
            }
        }

        let file_digest = hasher.finish();
        write_encrypted_frame_buf(
            &mut tcp_tx,
            &keys.c2s,
            PREFIX_C2S,
            &mut tx_seq,
            FRAME_FILE_END,
            file_digest.as_ref(),
            &mut tx_scratch,
        )?;
    }

    write_encrypted_frame_buf(
        &mut tcp_tx,
        &keys.c2s,
        PREFIX_C2S,
        &mut tx_seq,
        FRAME_SESSION_END,
        &[],
        &mut tx_scratch,
    )?;
    let mut stream = tcp_tx
        .into_inner()
        .map_err(|e| format!("Flush failed: {}", e.error()))?;
    stream.flush().map_err(|e| format!("Flush failed: {e}"))?;

    let (ack_ft, ack_body) =
        read_encrypted_frame(&mut stream, &keys.s2c, PREFIX_S2C, &mut rx_seq)?;
    if ack_ft != FRAME_ACK || ack_body != b"OK" {
        return Err("Phone did not confirm encrypted receipt".into());
    }

    let mbps = calc_mbps(sent_total, started.elapsed());
    if emit_island {
        island_bridge::notify_share_done(
            "tx",
            device_name,
            &summary_label,
            "",
            "",
            sent_total,
            count,
            mbps,
        );
    }
    emit_share_ui(
        app,
        ShareUiEvent {
            kind: "done",
            dir: "tx",
            device: device_name.to_string(),
            name: summary_label,
            count,
            pct: 100,
            mbps,
            size_bytes: sent_total,
            saved_path: String::new(),
            message: String::new(),
        },
    );

    Ok(ShareSummary {
        count,
        total_bytes: sent_total,
        mbps,
    })
}

// ───────────────────────── Native Win32 Pickers & Explorer ─────────────────────────

fn pick_with_dialog(pick_folder: bool) -> Result<Vec<String>, String> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST,
        FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };

    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let res = unsafe {
            let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let did_init = hr.is_ok();
            let result = (|| -> Result<Vec<String>, String> {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
                        .map_err(|e| format!("File dialog init failed: {e}"))?;
                let opts = dialog
                    .GetOptions()
                    .map_err(|e| format!("GetOptions failed: {e}"))?;
                let flags = if pick_folder {
                    FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM
                } else {
                    FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM
                };
                dialog
                    .SetOptions(opts | flags)
                    .map_err(|e| format!("SetOptions failed: {e}"))?;

                if dialog.Show(None).is_err() {
                    return Ok(Vec::new());
                }

                let mut out = Vec::new();
                if pick_folder {
                    if let Ok(item) = dialog.GetResult() {
                        if let Ok(pwstr) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                            out.push(pwstr.to_string().unwrap_or_default());
                            CoTaskMemFree(Some(pwstr.0 as *const _));
                        }
                    }
                } else if let Ok(arr) = dialog.GetResults() {
                    let n = arr.GetCount().unwrap_or(0);
                    for i in 0..n {
                        if let Ok(item) = arr.GetItemAt(i) {
                            if let Ok(pwstr) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                                let s = pwstr.to_string().unwrap_or_default();
                                if !s.is_empty() {
                                    out.push(s);
                                }
                                CoTaskMemFree(Some(pwstr.0 as *const _));
                            }
                        }
                    }
                }
                Ok(out)
            })();
            if did_init {
                CoUninitialize();
            }
            result
        };
        let _ = tx.send(res);
    });
    rx.recv().map_err(|e| format!("Dialog thread error: {e}"))?
}

fn open_dir_in_explorer(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("Cannot access folder: {e}"))?;
    let wide_op: Vec<u16> = "open\0".encode_utf16().collect();
    let wide_path: Vec<u16> = dir
        .as_os_str()
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            wide_op.as_ptr(),
            wide_path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
    Ok(())
}

// ───────────────────────── Tauri Commands ─────────────────────────

#[tauri::command]
pub fn nexus_share_get_info(state: State<'_, Arc<Mutex<AuraSettings>>>) -> ShareInfo {
    let s = state.lock().unwrap_or_else(|e| e.into_inner());
    ShareInfo {
        save_dir: resolve_save_dir(&s).to_string_lossy().to_string(),
        port: PC_SHARE_PORT,
        phone_port: PHONE_SHARE_PORT,
        active: TX_BUSY.load(Ordering::SeqCst),
    }
}

#[tauri::command]
pub async fn nexus_share_pick_files() -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(|| pick_with_dialog(false))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn nexus_share_choose_save_dir(
    state: State<'_, Arc<Mutex<AuraSettings>>>,
) -> Result<Option<String>, String> {
    let picked = tokio::task::spawn_blocking(|| pick_with_dialog(true))
        .await
        .map_err(|e| e.to_string())??;
    let Some(dir) = picked.into_iter().next().filter(|s| !s.trim().is_empty()) else {
        return Ok(None);
    };
    fs::create_dir_all(&dir).map_err(|e| format!("Invalid save folder: {e}"))?;
    let mut s = state.lock().map_err(|_| "Settings lock poisoned".to_string())?;
    s.companion.share_save_dir = Some(dir.clone());
    save_settings(&mut s);
    Ok(Some(dir))
}

#[tauri::command]
pub fn nexus_share_open_save_dir(state: State<'_, Arc<Mutex<AuraSettings>>>) -> Result<(), String> {
    let dir = {
        let s = state.lock().map_err(|_| "Settings lock poisoned".to_string())?;
        resolve_save_dir(&s)
    };
    open_dir_in_explorer(&dir)
}

#[tauri::command]
pub async fn nexus_share_send_files(
    paths: Vec<String>,
    state: State<'_, Arc<Mutex<AuraSettings>>>,
    app: AppHandle,
) -> Result<ShareSummary, String> {
    if paths.is_empty() {
        return Err("No files provided".into());
    }
    if TX_BUSY.swap(true, Ordering::SeqCst) {
        return Err("Another Nexus Share send is already running".into());
    }

    let (enabled, auth_token, ip, device_name, emit_island) = {
        let s = state.lock().map_err(|_| {
            TX_BUSY.store(false, Ordering::SeqCst);
            "Settings lock poisoned".to_string()
        })?;
        (
            s.module_enabled("companion"),
            s.companion.auth_token.clone().unwrap_or_default(),
            companion::resolve_phone_ip(&s),
            s.companion
                .paired_device
                .clone()
                .unwrap_or_else(|| "Phone".to_string()),
            s.island_animations && s.companion.island_animation,
        )
    };

    if !enabled || auth_token.is_empty() {
        TX_BUSY.store(false, Ordering::SeqCst);
        return Err("Phone Link must be enabled and paired first".into());
    }
    let Some(ip_str) = ip else {
        TX_BUSY.store(false, Ordering::SeqCst);
        return Err("Phone IP unknown yet — open Nexus Companion on your phone once".into());
    };
    let addr: SocketAddr = format!("{ip_str}:{PHONE_SHARE_PORT}")
        .parse()
        .map_err(|e| {
            TX_BUSY.store(false, Ordering::SeqCst);
            format!("Invalid phone address: {e}")
        })?;
    let pc_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".to_string());

    let result = tokio::task::spawn_blocking(move || {
        // Nudge phone UDP listener when app is open in background before dialing TCP receiver.
        let _ = crate::trackpad::push_udp_to_phone("{\"type\":\"share_wake\"}");
        send_files_to_addr(addr, &auth_token, &pc_name, &device_name, &paths, Some(&app), emit_island)
    })
    .await
    .map_err(|e| e.to_string())?;

    TX_BUSY.store(false, Ordering::SeqCst);
    if emit_island {
        if let Err(ref msg) = result {
            island_bridge::notify_share_fail("tx", msg);
        }
    }
    result
}

// ───────────────────────── Tests ─────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn sanitize_filename_strips_traversal_controls_and_reserved() {
        assert_eq!(sanitize_filename("../../Windows/system32/evil.exe"), "evil.exe");
        assert_eq!(sanitize_filename(r"a\b\c\photo.jpg"), "photo.jpg");
        assert_eq!(sanitize_filename("con.txt"), "_con.txt");
        assert_eq!(sanitize_filename("nul"), "_nul");
        assert_eq!(sanitize_filename(".."), "nexus-file");
        assert_eq!(sanitize_filename("  hello\x07:world?.mp4  "), "hello__world_.mp4");
    }

    #[test]
    fn unique_dest_path_avoids_overwriting_existing_files() {
        let dir = std::env::temp_dir().join(format!("nexus_uniq_{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let first = unique_dest_path(&dir, "clip.mp4");
        assert_eq!(first, dir.join("clip.mp4"));
        fs::write(&first, b"1").unwrap();

        let second = unique_dest_path(&dir, "clip.mp4");
        assert_eq!(second, dir.join("clip (1).mp4"));
        fs::write(part_path_for(&second), b"partial").unwrap();

        let third = unique_dest_path(&dir, "clip.mp4");
        assert_eq!(third, dir.join("clip (2).mp4"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn aead_frame_roundtrip_and_tamper_or_reorder_rejected() {
        let secret = [0x42u8; 32];
        let tok_hash = token_secret_hash("secret-token-12345");
        let keys = derive_session_keys(&secret, tok_hash.as_ref(), &[1u8; 16], &[2u8; 16]).unwrap();

        let mut wire = Vec::new();
        let mut tx_seq = 0u64;
        write_encrypted_frame(&mut wire, &keys.c2s, PREFIX_C2S, &mut tx_seq, FRAME_FILE_CHUNK, b"hello encrypted world").unwrap();
        write_encrypted_frame(&mut wire, &keys.c2s, PREFIX_C2S, &mut tx_seq, FRAME_SESSION_END, b"").unwrap();

        // Tampered byte must fail AEAD authentication.
        let mut tampered = wire.clone();
        tampered[8] ^= 0xFF;
        let mut bad_cur = Cursor::new(tampered);
        let mut rx_seq = 0u64;
        assert!(read_encrypted_frame(&mut bad_cur, &keys.c2s, PREFIX_C2S, &mut rx_seq).is_err());

        // Out-of-order / wrong seq must fail AAD + nonce verification.
        let mut wrong_seq_cur = Cursor::new(wire.clone());
        let mut wrong_seq = 1u64;
        assert!(read_encrypted_frame(&mut wrong_seq_cur, &keys.c2s, PREFIX_C2S, &mut wrong_seq).is_err());

        // Untampered stream succeeds cleanly.
        let mut ok_cur = Cursor::new(wire);
        let mut ok_seq = 0u64;
        let (t1, p1) = read_encrypted_frame(&mut ok_cur, &keys.c2s, PREFIX_C2S, &mut ok_seq).unwrap();
        let (t2, p2) = read_encrypted_frame(&mut ok_cur, &keys.c2s, PREFIX_C2S, &mut ok_seq).unwrap();
        assert_eq!(t1, FRAME_FILE_CHUNK);
        assert_eq!(p1, b"hello encrypted world");
        assert_eq!(t2, FRAME_SESSION_END);
        assert!(p2.is_empty());
    }

    #[test]
    fn loopback_encrypted_file_transfer_and_wrong_token_rejection() {
        let base_tmp = std::env::temp_dir().join(format!("nexus_xfer_{}", uuid::Uuid::new_v4().simple()));
        let src_dir = base_tmp.join("src");
        let dst_dir = base_tmp.join("dst");
        fs::create_dir_all(&src_dir).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();

        let src_file = src_dir.join("sample_video.bin");
        let payload: Vec<u8> = (0..1_200_000usize).map(|i| (i % 251) as u8).collect();
        fs::write(&src_file, &payload).unwrap();

        let token = "pair-token-abcdef0123456789";
        let mut cfg = AuraSettings::default();
        cfg.companion.auth_token = Some(token.to_string());
        cfg.companion.paired_device = Some("RMX5070".to_string());
        cfg.companion.share_save_dir = Some(dst_dir.to_string_lossy().to_string());
        let state = Arc::new(Mutex::new(cfg));

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        // 1. Unauthorized client with wrong token must be rejected during handshake.
        let st_bad = state.clone();
        let srv_bad = std::thread::spawn(move || {
            let (sock, _) = listener.accept().unwrap();
            let err_res = handle_incoming_connection(sock, &st_bad);
            assert!(err_res.is_err());
        });
        let bad_res = send_files_to_addr(
            addr,
            "wrong-token-00000000",
            "TEST-PC",
            "RMX5070",
            &[src_file.to_string_lossy().to_string()],
            None,
            false,
        );
        assert!(bad_res.is_err());
        srv_bad.join().unwrap();

        // 2. Valid bidirectional transfer over real TCP loopback using client-mode handshake.
        let listener2 = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr2 = listener2.local_addr().unwrap();
        let st_ok = state.clone();
        let dst_clone = dst_dir.clone();
        let srv_ok = std::thread::spawn(move || {
            let (mut sock, _) = listener2.accept().unwrap();
            let (_, keys) = server_handshake(&mut sock, DIR_PC_TO_PHONE, token, true).unwrap();
            receive_encrypted_session(sock, keys, &dst_clone, "RMX5070", &st_ok).unwrap()
        });

        let tx_summary = send_files_to_addr(
            addr2,
            token,
            "TEST-PC",
            "RMX5070",
            &[src_file.to_string_lossy().to_string()],
            None,
            false,
        )
        .unwrap();
        let rx_summary = srv_ok.join().unwrap();

        assert_eq!(tx_summary.count, 1);
        assert_eq!(rx_summary.count, 1);
        assert_eq!(tx_summary.total_bytes, payload.len() as u64);
        assert_eq!(rx_summary.total_bytes, payload.len() as u64);
        let saved = fs::read(dst_dir.join("sample_video.bin")).unwrap();
        assert_eq!(saved, payload);

        let _ = fs::remove_dir_all(&base_tmp);
    }
}
