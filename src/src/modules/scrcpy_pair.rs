//! Wireless ADB mDNS discovery, 6-digit pairing code (`adb pair`), and QR pairing.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use nexus_mirror_engine::{AdbClient, WirelessConfig};

use super::{adb_client, adb_out, ensure_enabled, is_enabled, save_wireless_config};

static QR_GEN: AtomicU64 = AtomicU64::new(0);
static QR_STATE: Mutex<(u64, String, String)> = Mutex::new((0, String::new(), String::new()));

fn qr_set(id: u64, state: &str, msg: &str) {
    let mut g = QR_STATE.lock().unwrap();
    if QR_GEN.load(Ordering::SeqCst) == id {
        *g = (id, state.to_string(), msg.to_string());
    }
}

fn qr_live(id: u64) -> bool {
    is_enabled() && QR_GEN.load(Ordering::SeqCst) == id
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MdnsHints {
    pub ip: Option<String>,
    pub connect_port: Option<u16>,
    pub pair_port: Option<u16>,
}

pub fn parse_ipv4_endpoint(addr: &str) -> Option<(String, u16)> {
    let trimmed = addr.trim();
    if trimmed.starts_with('[') {
        return None;
    }
    let (ip, port_s) = trimmed.rsplit_once(':')?;
    if ip.parse::<std::net::Ipv4Addr>().is_err() {
        return None;
    }
    let port = port_s.parse::<u16>().ok().filter(|&p| p > 0)?;
    Some((ip.to_string(), port))
}

pub fn parse_mdns_hints(text: &str) -> MdnsHints {
    let mut out = MdnsHints::default();
    for (_, addr) in mdns_rows(text, "_adb-tls-connect._tcp") {
        if let Some((ip, port)) = parse_ipv4_endpoint(&addr) {
            out.ip.get_or_insert(ip);
            out.connect_port.get_or_insert(port);
            break;
        }
    }
    for (_, addr) in mdns_rows(text, "_adb-tls-pairing._tcp") {
        if let Some((ip, port)) = parse_ipv4_endpoint(&addr) {
            out.ip.get_or_insert(ip);
            out.pair_port.get_or_insert(port);
            break;
        }
    }
    out
}

/// Discovers the phone's current IPv4 address and wireless ADB connect/pairing ports via mDNS.
pub async fn sc_mdns_hints() -> MdnsHints {
    if !is_enabled() {
        return MdnsHints::default();
    }
    let Ok(adb) = adb_client() else {
        return MdnsHints::default();
    };
    let text = adb_out(&adb, &["mdns", "services"]).await;
    parse_mdns_hints(&text)
}

/// Finds `<service> <type> <ip:port>` rows in `adb mdns services` output.
fn mdns_rows(text: &str, kind: &str) -> Vec<(String, String)> {
    let clean_kind = kind.trim_end_matches('.');
    text.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() >= 3 && p[1].trim_end_matches('.') == clean_kind {
                Some((p[0].to_string(), p[2].to_string()))
            } else {
                None
            }
        })
        .collect()
}

/// Picks the pairing service advertised for this QR: prefers exact/substring name match,
/// or falls back to a newly-appeared `_adb-tls-pairing._tcp` entry (some OEM ROMs ignore QR `S:`).
/// Prefers IPv4 endpoints over IPv6 literals when multiple rows appear.
fn pick_pairing_addr(
    rows: &[(String, String)],
    name: &str,
    baseline: &std::collections::HashSet<String>,
    allow_sole_existing: bool,
) -> Option<String> {
    let matches: Vec<&(String, String)> = rows
        .iter()
        .filter(|(n, _)| n == name || n.contains(name) || name.contains(n.as_str()))
        .collect();
    if let Some((_, addr)) = matches.iter().find(|(_, a)| !a.starts_with('[')) {
        return Some(addr.clone());
    }
    if let Some((_, addr)) = matches.first() {
        return Some(addr.clone());
    }
    let fresh: Vec<&(String, String)> = rows
        .iter()
        .filter(|(n, a)| !baseline.contains(&format!("{n}|{a}")))
        .collect();
    if let Some((_, addr)) = fresh.iter().find(|(_, a)| !a.starts_with('[')) {
        if fresh.iter().filter(|(_, a)| !a.starts_with('[')).count() == 1 {
            return Some(addr.clone());
        }
    } else if fresh.len() == 1 {
        return Some(fresh[0].1.clone());
    }
    if allow_sole_existing {
        let v4: Vec<&(String, String)> = rows.iter().filter(|(_, a)| !a.starts_with('[')).collect();
        if v4.len() == 1 {
            return Some(v4[0].1.clone());
        }
    }
    None
}

async fn connect_after_pair(adb: &AdbClient, ip: &str, qr_id: Option<u64>) -> Result<String, String> {
    let is_live = || qr_id.map(qr_live).unwrap_or_else(is_enabled);
    // Let modern ADB auto-connect over `_adb-tls-connect._tcp` first (avoids duplicate device rows).
    let auto_wait = Instant::now() + Duration::from_millis(3200);
    while Instant::now() < auto_wait {
        if !is_live() {
            return Ok("cancelled".into());
        }
        if let Ok(devs) = adb.list_devices().await {
            if let Some(d) = devs.into_iter().find(|d| d.state == "device" && d.is_wireless) {
                return Ok(d.serial);
            }
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    }

    // Fallback: connect explicitly over mDNS connect port or :5555 without persisting ephemeral ports.
    let until = Instant::now() + Duration::from_secs(26);
    while Instant::now() < until {
        if !is_live() {
            return Ok("cancelled".into());
        }
        if let Ok(devs) = adb.list_devices().await {
            if let Some(d) = devs.into_iter().find(|d| d.state == "device" && d.is_wireless) {
                return Ok(d.serial);
            }
        }
        let t = adb_out(adb, &["mdns", "services"]).await;
        for (_, addr) in mdns_rows(&t, "_adb-tls-connect._tcp") {
            if addr.starts_with(&format!("{ip}:")) || ip.is_empty() {
                let r = adb_out(adb, &["connect", &addr]).await;
                if r.contains("connected to") || r.contains("already connected") {
                    if let Some((conn_ip, port)) = addr.split_once(':') {
                        if let Ok(p) = port.parse::<u16>() {
                            if p == 5555 {
                                save_wireless_config(&WirelessConfig {
                                    ip: conn_ip.to_string(),
                                    port: p,
                                    model: "Paired Phone".to_string(),
                                    auto_reconnect: true,
                                    last_connected_at: format!("{:?}", std::time::SystemTime::now()),
                                });
                            }
                        }
                    }
                    return Ok(addr);
                }
            }
        }
        if !ip.is_empty() {
            let r = adb_out(adb, &["connect", &format!("{ip}:5555")]).await;
            if r.contains("connected to") || r.contains("already connected") {
                save_wireless_config(&WirelessConfig {
                    ip: ip.to_string(),
                    port: 5555,
                    model: "Paired Phone".to_string(),
                    auto_reconnect: true,
                    last_connected_at: format!("{:?}", std::time::SystemTime::now()),
                });
                return Ok(format!("{ip}:5555"));
            }
        }
        tokio::time::sleep(Duration::from_millis(800)).await;
    }
    Err("Paired, but the phone did not appear. Keep Wireless debugging on and try Connect.".into())
}

pub fn validate_pair_inputs(ip: &str, port: u16, code: &str) -> Result<(String, u16, String), String> {
    let clean_ip = ip.trim();
    if clean_ip.parse::<std::net::Ipv4Addr>().is_err() {
        return Err("Enter a valid phone IPv4 address (e.g. 192.168.1.10)".into());
    }
    if port == 0 {
        return Err("Enter the pairing port shown under 'Pair with pairing code'".into());
    }
    let clean_code: String = code.chars().filter(|c| c.is_ascii_digit()).collect();
    if clean_code.len() != 6 {
        return Err("Enter the 6-digit Wi-Fi pairing code".into());
    }
    Ok((clean_ip.to_string(), port, clean_code))
}

/// Pairs with Android Wireless Debugging using the 6-digit pairing code and pairing port, then connects.
pub async fn sc_pair_code(ip: String, port: u16, code: String) -> Result<String, String> {
    ensure_enabled()?;
    let (clean_ip, clean_port, clean_code) = validate_pair_inputs(&ip, port, &code)?;
    let adb = adb_client()?;
    let _ = adb_out(&adb, &["start-server"]).await;
    let target = format!("{clean_ip}:{clean_port}");
    let out = adb_out(&adb, &["pair", &target, &clean_code]).await;
    if !out.contains("Successfully paired") && !out.to_ascii_lowercase().contains("already paired") {
        let msg = out.trim();
        return Err(if msg.is_empty() {
            "Pairing failed — check pairing port & 6-digit code".into()
        } else {
            msg.to_string()
        });
    }
    connect_after_pair(&adb, &clean_ip, None).await
}

async fn qr_task(id: u64, name: String, pw: String) {
    let adb = match adb_client() {
        Ok(a) => a,
        Err(e) => return qr_set(id, "error", &e),
    };
    let _ = adb_out(&adb, &["start-server"]).await;
    let initial = adb_out(&adb, &["mdns", "services"]).await;
    let baseline: std::collections::HashSet<String> = mdns_rows(&initial, "_adb-tls-pairing._tcp")
        .into_iter()
        .map(|(n, a)| format!("{n}|{a}"))
        .collect();
    qr_set(id, "waiting", "Scan in Wireless debugging → Pair with QR");
    let deadline = Instant::now() + Duration::from_secs(120);
    let mut polls = 0u32;
    let pair_addr = loop {
        if !qr_live(id) {
            return;
        }
        if Instant::now() > deadline {
            return qr_set(id, "error", "QR timed out — try 'Pair with code' below or reopen Pair with QR.");
        }
        let t = adb_out(&adb, &["mdns", "services"]).await;
        let rows = mdns_rows(&t, "_adb-tls-pairing._tcp");
        if let Some(addr) = pick_pairing_addr(&rows, &name, &baseline, polls >= 2) {
            break addr;
        }
        polls = polls.saturating_add(1);
        tokio::time::sleep(Duration::from_millis(800)).await;
    };
    qr_set(id, "pairing", &format!("Phone detected ({pair_addr}). Pairing…"));
    let out = adb_out(&adb, &["pair", &pair_addr, &pw]).await;
    if !out.contains("Successfully paired") && !out.to_ascii_lowercase().contains("already paired") {
        return qr_set(id, "error", out.trim());
    }
    let ip = pair_addr.split(':').next().unwrap_or("").to_string();
    qr_set(id, "pairing", "Paired! Connecting to phone…");
    match connect_after_pair(&adb, &ip, Some(id)).await {
        Ok(serial) if serial == "cancelled" => {}
        Ok(serial) => qr_set(id, "done", &serial),
        Err(e) => qr_set(id, "error", &e),
    }
}

pub fn sc_qr_start_matrix() -> Result<(usize, Vec<bool>), String> {
    ensure_enabled()?;
    let id = QR_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let u = uuid::Uuid::new_v4();
    let name = format!("nexus-{}", &u.simple().to_string()[..6]);
    let pw = format!("{:06}", u.as_u128() % 1_000_000);
    let data = format!("WIFI:T:ADB;S:{name};P:{pw};;");
    let code = qrcode::QrCode::new(data.as_bytes()).map_err(|e| e.to_string())?;
    let w = code.width();
    let bits = code.to_colors().into_iter().map(|c| c == qrcode::Color::Dark).collect();
    *QR_STATE.lock().unwrap() = (id, "waiting".into(), "Scan in Wireless debugging → Pair with QR".into());
    crate::runtime::spawn(qr_task(id, name, pw));
    Ok((w, bits))
}

/// Returns [state, message]. state: waiting | pairing | done (message = ip:port) | error | idle
pub fn sc_qr_status() -> (String, String) {
    if !is_enabled() {
        return ("idle".into(), String::new());
    }
    let g = QR_STATE.lock().unwrap();
    if g.1.is_empty() {
        ("idle".into(), String::new())
    } else {
        (g.1.clone(), g.2.clone())
    }
}

pub fn sc_qr_cancel() {
    QR_GEN.fetch_add(1, Ordering::SeqCst);
    *QR_STATE.lock().unwrap() = (0, String::new(), String::new());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_pairing_addr_matches_name_or_new_service_only() {
        let mut base = std::collections::HashSet::new();
        base.insert("old-phone|192.168.0.99:40000".to_string());
        let rows = vec![
            ("old-phone".into(), "192.168.0.99:40000".into()),
            ("adb-b0f33732-XRdQL6".into(), "192.168.0.155:37825".into()),
        ];
        assert_eq!(
            pick_pairing_addr(&rows, "nexus-abc123", &base, false).as_deref(),
            Some("192.168.0.155:37825")
        );
        assert_eq!(
            pick_pairing_addr(&rows, "old-phone", &base, false).as_deref(),
            Some("192.168.0.99:40000")
        );
        let only_existing = vec![("adb-b0f33732-XRdQL6".into(), "192.168.0.155:37825".into())];
        let mut same_base = std::collections::HashSet::new();
        same_base.insert("adb-b0f33732-XRdQL6|192.168.0.155:37825".to_string());
        assert_eq!(pick_pairing_addr(&only_existing, "nexus-abc123", &same_base, false), None);
        assert_eq!(
            pick_pairing_addr(&only_existing, "nexus-abc123", &same_base, true).as_deref(),
            Some("192.168.0.155:37825")
        );
    }

    #[test]
    fn validate_pair_inputs_checks_ip_port_and_six_digit_code() {
        assert_eq!(
            validate_pair_inputs("192.168.0.155", 37825, "540572").unwrap(),
            ("192.168.0.155".to_string(), 37825, "540572".to_string())
        );
        assert!(validate_pair_inputs("bad-ip", 37825, "540572").is_err());
        assert!(validate_pair_inputs("192.168.0.155", 0, "540572").is_err());
        assert!(validate_pair_inputs("192.168.0.155", 37825, "12345").is_err());
    }

    #[test]
    fn parse_mdns_hints_extracts_ipv4_connect_and_pair_ports() {
        let sample = "\
List of discovered mdns services
adb-x\t_adb-tls-connect._tcp\t[fe80::1]:42483
adb-x\t_adb-tls-connect._tcp\t192.168.0.155:42483
adb-x\t_adb-tls-pairing._tcp\t192.168.0.155:35409
";
        let h = parse_mdns_hints(sample);
        assert_eq!(h.ip.as_deref(), Some("192.168.0.155"));
        assert_eq!(h.connect_port, Some(42483));
        assert_eq!(h.pair_port, Some(35409));
    }
}
