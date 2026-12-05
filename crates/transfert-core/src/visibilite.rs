//! Découverte par UDP multicast + broadcast (fallback).
//!
//! Multicast groupe `239.255.42.99:54321` : tous les sockets qui joignent
//! le groupe reçoivent TOUS les paquets. Ceci permet à plusieurs instances
//! (Tauri + CLI) sur la même machine de se voir mutuellement.
//!
//! Le broadcast `255.255.255.255` est aussi envoyé en fallback pour les
//! réseaux qui bloquent le multicast.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::identite::DiscoveryId;

pub const PORT_DECOUVERTE: u16 = 54321;
pub const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);

const PREFIXE: &str = "FASTSHARE_V3";

#[derive(Debug, Clone)]
pub struct Pair {
    pub pseudo: String,
    pub discovery_id: DiscoveryId,
    pub adresse: SocketAddr,
}

pub struct VisibiliteHandle {
    jeton: CancellationToken,
    handle: JoinHandle<()>,
}

impl VisibiliteHandle {
    pub fn arreter(self) {
        self.jeton.cancel();
        self.handle.abort();
    }
}

fn bind_udp_multicast(port: u16) -> io::Result<UdpSocket> {
    let sock = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    sock.set_reuse_address(true)?;
    #[cfg(target_os = "linux")]
    sock.set_reuse_port(true)?;
    sock.set_broadcast(true)?;
    sock.set_nonblocking(true)?;

    // Multicast loop = true → plusieurs instances sur le même host se voient
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let _ = sock.set_multicast_loop_v4(true);
        let _ = sock.set_multicast_ttl_v4(1); // LAN seulement
    }

    let addr: SocketAddr = format!("0.0.0.0:{port}").parse().unwrap();
    sock.bind(&addr.into())?;

    // Joindre le groupe multicast (best-effort, fallback broadcast si échec)
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        if let Err(e) = sock.join_multicast_v4(&MULTICAST_GROUP, &Ipv4Addr::UNSPECIFIED) {
            eprintln!("[visibilite] join multicast : {e} (fallback broadcast)");
        }
    }

    UdpSocket::from_std(sock.into())
}

fn destinations() -> [SocketAddr; 2] {
    [
        SocketAddr::from((Ipv4Addr::BROADCAST, PORT_DECOUVERTE)),
        SocketAddr::from((MULTICAST_GROUP, PORT_DECOUVERTE)),
    ]
}

pub fn demarrer_annonce(
    pseudo: String,
    discovery_id: DiscoveryId,
    port: u16,
) -> io::Result<(VisibiliteHandle, mpsc::Receiver<Pair>)> {
    let sock = bind_udp_multicast(PORT_DECOUVERTE)?;
    let jeton = CancellationToken::new();
    let j = jeton.clone();
    let (tx, rx) = mpsc::channel(64);

    let instance_id = {
        use std::io::Read;
        let mut b = [0u8; 4];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut b))
            .map(|_| u32::from_ne_bytes(b))
            .unwrap_or_else(|_| std::process::id())
    };

    let handle = tokio::spawn(async move {
        let message = format!("{PREFIXE}|{instance_id}|{}|{pseudo}|{port}", discovery_id.hex());
        let mut ticker = tokio::time::interval(Duration::from_secs(2));
        let mut buf = [0u8; 1024];
        let mut connus: HashMap<String, SocketAddr> = HashMap::new();
        let dests = destinations();

        loop {
            tokio::select! {
                _ = j.cancelled() => break,
                _ = ticker.tick() => {
                    // Envoi multicast + broadcast (un des deux marchera)
                    for dest in &dests {
                        let _ = sock.send_to(message.as_bytes(), dest).await;
                    }
                }
                r = sock.recv_from(&mut buf) => {
                    let (n, addr) = match r { Ok(x) => x, Err(_) => continue };
                    if let Some((inst, pair)) = parser(&buf[..n], addr) {
                        if inst == instance_id { continue; }
                        let cle = pair.discovery_id.hex();
                        if connus.get(&cle) != Some(&pair.adresse) {
                            connus.insert(cle, pair.adresse);
                            let _ = tx.send(pair).await;
                        }
                    }
                }
            }
        }
    });

    Ok((VisibiliteHandle { jeton, handle }, rx))
}

pub async fn scanner(duree: Duration, discovery_local: Option<DiscoveryId>) -> io::Result<Vec<Pair>> {
    let sock = bind_udp_multicast(PORT_DECOUVERTE)?;
    let mut pairs: HashMap<String, Pair> = HashMap::new();
    let deadline = tokio::time::Instant::now() + duree;
    let mut buf = [0u8; 1024];

    while tokio::time::Instant::now() < deadline {
        let restant = deadline.saturating_duration_since(tokio::time::Instant::now());
        let attente = restant.min(Duration::from_millis(200));
        if let Ok(Ok((n, addr))) = tokio::time::timeout(attente, sock.recv_from(&mut buf)).await {
            if let Some((_inst, pair)) = parser(&buf[..n], addr) {
                if discovery_local == Some(pair.discovery_id) { continue; }
                pairs.insert(pair.discovery_id.hex(), pair);
            }
        }
    }
    Ok(pairs.into_values().collect())
}

fn parser(buf: &[u8], addr: SocketAddr) -> Option<(u32, Pair)> {
    let texte = std::str::from_utf8(buf).ok()?.trim();
    let parties: Vec<&str> = texte.split('|').collect();
    if parties.len() != 5 || parties[0] != PREFIXE {
        return None;
    }
    let instance: u32 = parties[1].parse().ok()?;
    let discovery_id = DiscoveryId::depuis_hex(parties[2])?;
    let pseudo = parties[3].to_string();
    let port: u16 = parties[4].parse().ok()?;
    let adresse = SocketAddr::new(addr.ip(), port);
    Some((instance, Pair { pseudo, discovery_id, adresse }))
}
