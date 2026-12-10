//! Découverte par UDP multicast + broadcast (fallback).
//!
//! Multicast groupe `239.255.42.99:54321` : tous les sockets qui joignent
//! le groupe reçoivent TOUS les paquets. Ceci permet à plusieurs instances
//! (Tauri + CLI) sur la même machine de se voir mutuellement.
//!
//! Le broadcast `255.255.255.255` est aussi envoyé en fallback pour les
//! réseaux qui bloquent le multicast.
//!
//! Format de l'annonce (V4) :
//! `FASTSHARE_V4|instance_id|account_id|device_id|pseudo|port`
//!
//! `instance_id` (u32) permet à une instance de filtrer ses propres
//! annonces. `account_id` + `device_id` identifient la paire de manière
//! durable (cf. `ids.rs`). `pseudo` est pour l'affichage uniquement —
//! il doit être validé par la couche applicative (PairsStore) après
//! connexion TLS.

use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::ids::{AccountId, DeviceId};

pub const PORT_DECOUVERTE: u16 = 54321;
pub const MULTICAST_GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 42, 99);

const PREFIXE: &str = "FASTSHARE_V4";

#[derive(Debug, Clone)]
pub struct Pair {
    pub pseudo: String,
    pub account_id: AccountId,
    pub device_id: DeviceId,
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

    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        let _ = sock.set_multicast_loop_v4(true);
        let _ = sock.set_multicast_ttl_v4(1); // LAN seulement
    }

    let addr: SocketAddr = format!("0.0.0.0:{port}").parse().unwrap();
    sock.bind(&addr.into())?;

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
    account_id: AccountId,
    device_id: DeviceId,
    port: u16,
) -> io::Result<(VisibiliteHandle, mpsc::Receiver<Pair>)> {
    let sock = bind_udp_multicast(PORT_DECOUVERTE)?;
    let jeton = CancellationToken::new();
    let j = jeton.clone();
    let (tx, rx) = mpsc::channel(64);

    let instance_id = {
        use rand::RngCore;
        let mut b = [0u8; 4];
        rand::rngs::OsRng.fill_bytes(&mut b);
        u32::from_ne_bytes(b)
    };

    let handle = tokio::spawn(async move {
        let message = format!(
            "{PREFIXE}|{instance_id}|{}|{}|{pseudo}|{port}",
            account_id.hex(),
            device_id.hex()
        );
        let mut ticker = tokio::time::interval(Duration::from_secs(2));
        let mut buf = [0u8; 1024];
        let mut connus: HashMap<String, SocketAddr> = HashMap::new();
        let dests = destinations();

        loop {
            tokio::select! {
                _ = j.cancelled() => break,
                _ = ticker.tick() => {
                    for dest in &dests {
                        let _ = sock.send_to(message.as_bytes(), dest).await;
                    }
                }
                r = sock.recv_from(&mut buf) => {
                    let (n, addr) = match r { Ok(x) => x, Err(_) => continue };
                    if let Some((inst, pair)) = parser(&buf[..n], addr) {
                        if inst == instance_id { continue; }
                        let cle = format!("{}:{}", pair.account_id.hex(), pair.device_id.hex());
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

pub async fn scanner(
    duree: Duration,
    compte_local: Option<AccountId>,
    device_local: Option<DeviceId>,
) -> io::Result<Vec<Pair>> {
    let sock = bind_udp_multicast(PORT_DECOUVERTE)?;
    let mut pairs: HashMap<String, Pair> = HashMap::new();
    let deadline = tokio::time::Instant::now() + duree;
    let mut buf = [0u8; 1024];

    while tokio::time::Instant::now() < deadline {
        let restant = deadline.saturating_duration_since(tokio::time::Instant::now());
        let attente = restant.min(Duration::from_millis(200));
        if let Ok(Ok((n, addr))) = tokio::time::timeout(attente, sock.recv_from(&mut buf)).await {
            if let Some((_inst, pair)) = parser(&buf[..n], addr) {
                if compte_local == Some(pair.account_id) && device_local == Some(pair.device_id) {
                    continue;
                }
                let cle = format!("{}:{}", pair.account_id.hex(), pair.device_id.hex());
                pairs.insert(cle, pair);
            }
        }
    }
    Ok(pairs.into_values().collect())
}

fn parser(buf: &[u8], addr: SocketAddr) -> Option<(u32, Pair)> {
    let texte = std::str::from_utf8(buf).ok()?.trim();
    let parties: Vec<&str> = texte.split('|').collect();
    if parties.len() != 6 || parties[0] != PREFIXE {
        return None;
    }
    let instance: u32 = parties[1].parse().ok()?;
    let account_id = AccountId::depuis_hex(parties[2])?;
    let device_id = DeviceId::depuis_hex(parties[3])?;
    let pseudo = parties[4].to_string();
    let port: u16 = parties[5].parse().ok()?;
    let adresse = SocketAddr::new(addr.ip(), port);
    Some((
        instance,
        Pair {
            pseudo,
            account_id,
            device_id,
            adresse,
        },
    ))
}
