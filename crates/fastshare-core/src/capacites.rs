//! Détection automatique des capacités hardware + benchmark disque.
//!
//! Chaque binaire (CLI, Tauri) calcule ses Capacites au démarrage.
//! Cache dans ~/.fastshare/capacites.json, invalidé si version change,
//! cache > 30 jours, CPU différent, SSD↔HDD différent, RAM ±10%.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const CACHE_VERSION: u32 = 1;

fn default_pipelining() -> usize { 2 }
const TAILLE_CHUNK_MIN: usize = 4 * 1024 * 1024;
const TAILLE_CHUNK_MAX: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capacites {
    pub version: u32,
    pub ram_mb: u64,
    pub cpu_count: usize,
    pub disque_est_ssd: bool,
    pub chunk_size: usize,
    pub bufwriter_capacity: usize,
    pub channel_capacity: usize,
    #[serde(default = "default_pipelining")]
    pub pipelining_depth: usize,
    #[serde(default)]
    pub debit_lecture_mbs: u64,
    #[serde(default)]
    pub debit_ecriture_mbs: u64,
    pub calcule_le: u64,
}

impl Capacites {
    /// Détection instantanée (0 I/O disque). Fallback si benchmark indisponible.
    pub fn detecter() -> Self {
        let ram_mb = lire_ram_mb();
        let cpu_count = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4);
        let disque_est_ssd = detecter_ssd();

        let (chunk_size, bufwriter_capacity, channel_capacity, pipelining_depth) =
            Self::calculer_parametres(ram_mb, cpu_count, disque_est_ssd, 0);

        Self {
            version: CACHE_VERSION,
            ram_mb,
            cpu_count,
            disque_est_ssd,
            chunk_size,
            bufwriter_capacity,
            channel_capacity,
            pipelining_depth,
            debit_lecture_mbs: 0,
            debit_ecriture_mbs: 0,
            calcule_le: maintenant_unix(),
        }
    }

    /// Détection + benchmark disque (100 MB write + 100 MB read). ~1-2 s.
    pub fn benchmark(chemin_disque: &Path) -> Self {
        let mut cap = Self::detecter();
        if let Err(e) = cap.mesurer_debits(chemin_disque) {
            eprintln!("[capacites] benchmark ignoré : {e}");
            return cap;
        }
        let (chunk_size, bufwriter_capacity, channel_capacity, pipelining_depth) = Self::calculer_parametres(
            cap.ram_mb, cap.cpu_count, cap.disque_est_ssd, cap.debit_ecriture_mbs,
        );
        cap.chunk_size = chunk_size;
        cap.bufwriter_capacity = bufwriter_capacity;
        cap.channel_capacity = channel_capacity;
        cap.pipelining_depth = pipelining_depth;
        cap
    }

    pub fn charger_ou_detecter() -> Self {
        let chemin = chemin_cache();
        if let Some(c) = charger_cache(&chemin) {
            if Self::cache_est_valide(&c) {
                return c;
            }
        }
        Self::detecter()
    }

    pub fn charger_ou_benchmark(chemin_disque: &Path) -> Self {
        let chemin = chemin_cache();
        if let Some(c) = charger_cache(&chemin) {
            if Self::cache_est_valide(&c) {
                return c;
            }
        }
        let cap = Self::benchmark(chemin_disque);
        let _ = cap.sauvegarder(&chemin);
        cap
    }

    pub fn sauvegarder(&self, chemin: &Path) -> Result<(), String> {
        if let Some(p) = chemin.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(chemin, json).map_err(|e| e.to_string())
    }

    pub fn resume(&self) -> String {
        let type_disque = if self.disque_est_ssd { "SSD" } else { "HDD" };
        let mut s = format!(
            "Capacités détectées :\n\
             \x20 RAM      : {} Mo\n\
             \x20 CPU      : {} cœurs\n\
             \x20 Disque   : {}\n",
            self.ram_mb, self.cpu_count, type_disque
        );
        if self.debit_lecture_mbs > 0 || self.debit_ecriture_mbs > 0 {
            s.push_str(&format!(
                "\nMesures benchmark (100 Mo) :\n\
                 \x20 Lecture  : {} Mo/s\n\
                 \x20 Écriture : {} Mo/s\n",
                self.debit_lecture_mbs, self.debit_ecriture_mbs
            ));
        }
        s.push_str(&format!(
            "\nParamètres retenus :\n\
             \x20 chunk_size       : {} Mo\n\
             \x20 bufwriter        : {} Mo\n\
             \x20 channel_capacity : {}\n\
             \x20 Buffer total     : {} Mo\n",
            self.chunk_size / 1_048_576,
            self.bufwriter_capacity / 1_048_576,
            self.channel_capacity,
            (self.chunk_size * self.channel_capacity) / 1_048_576,
        ));
        s
    }

    fn cache_est_valide(c: &Capacites) -> bool {
        if c.version != CACHE_VERSION {
            return false;
        }
        if maintenant_unix().saturating_sub(c.calcule_le) > 30 * 24 * 3600 {
            return false;
        }
        let actuel = Self::detecter();
        if actuel.cpu_count != c.cpu_count || actuel.disque_est_ssd != c.disque_est_ssd {
            return false;
        }
        let diff_ram = (actuel.ram_mb as i64 - c.ram_mb as i64).unsigned_abs();
        diff_ram <= c.ram_mb / 10
    }

    fn calculer_parametres(
        ram_mb: u64,
        _cpu: usize,
        disque_est_ssd: bool,
        ecriture_mbs: u64,
    ) -> (usize, usize, usize, usize) {
        let mut chunk_size = if ram_mb < 2048 {
            4 * 1024 * 1024
        } else if ram_mb < 4096 {
            8 * 1024 * 1024
        } else if disque_est_ssd && ram_mb >= 8192 {
            32 * 1024 * 1024
        } else {
            16 * 1024 * 1024
        };

        // Si le benchmark montre un disque lent en écriture, réduire le chunk
        if ecriture_mbs > 0 && ecriture_mbs < 100 {
            chunk_size = chunk_size.min(8 * 1024 * 1024);
        }
        let chunk_size = chunk_size.clamp(TAILLE_CHUNK_MIN, TAILLE_CHUNK_MAX);

        let bufwriter_capacity = chunk_size;
        let channel_capacity = match ram_mb {
            r if r < 2048 => 4,
            r if r < 8192 => 8,
            _ => 16,
        };
        // Pipelining : profondeur du canal disk selon le CPU
        let pipelining_depth = match _cpu {
            c if c >= 8 => 4,
            c if c >= 4 => 2,
            _ => 1,
        };
        (chunk_size, bufwriter_capacity, channel_capacity, pipelining_depth)
    }

    fn mesurer_debits(&mut self, chemin_disque: &Path) -> Result<(), String> {
        std::fs::create_dir_all(chemin_disque).map_err(|e| e.to_string())?;
        let fichier = chemin_disque.join(".fastshare_bench.tmp");
        const TAILLE_TEST: u64 = 100 * 1024 * 1024;
        const CHUNK: usize = 16 * 1024 * 1024;
        let buf = vec![0u8; CHUNK];

        let debut = std::time::Instant::now();
        {
            use std::io::Write;
            let mut f = std::fs::File::create(&fichier).map_err(|e| e.to_string())?;
            let mut ecrit = 0u64;
            while ecrit < TAILLE_TEST {
                f.write_all(&buf).map_err(|e| e.to_string())?;
                ecrit += CHUNK as u64;
            }
            f.sync_all().map_err(|e| e.to_string())?;
        }
        let duree = debut.elapsed().as_secs_f64();
        self.debit_ecriture_mbs = ((TAILLE_TEST as f64 / 1_048_576.0) / duree) as u64;

        let debut = std::time::Instant::now();
        {
            use std::io::Read;
            let mut f = std::fs::File::open(&fichier).map_err(|e| e.to_string())?;
            let mut buf_read = vec![0u8; CHUNK];
            let mut lu = 0u64;
            while lu < TAILLE_TEST {
                let n = f.read(&mut buf_read).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                lu += n as u64;
            }
        }
        let duree = debut.elapsed().as_secs_f64();
        self.debit_lecture_mbs = ((TAILLE_TEST as f64 / 1_048_576.0) / duree) as u64;

        let _ = std::fs::remove_file(&fichier);
        Ok(())
    }
}

pub fn chemin_cache() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".fastshare")
        .join("capacites.json")
}

fn charger_cache(chemin: &Path) -> Option<Capacites> {
    let data = std::fs::read(chemin).ok()?;
    serde_json::from_slice(&data).ok()
}

fn lire_ram_mb() -> u64 {
    if let Ok(s) = std::fs::read_to_string("/proc/meminfo") {
        for line in s.lines() {
            if line.starts_with("MemTotal:") {
                let kb: u64 = line
                    .split_whitespace()
                    .nth(1)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(0);
                if kb > 0 {
                    return kb / 1024;
                }
            }
        }
    }
    4096
}

fn detecter_ssd() -> bool {
    // Priorité au SSD : si au moins un disque non-virtuel est SSD, on le choisit
    let mut a_hdd = false;
    if let Ok(entries) = std::fs::read_dir("/sys/block") {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("loop")
                || name.starts_with("ram")
                || name.starts_with("dm-")
                || name.starts_with("zram")
            {
                continue;
            }
            let rot_path = entry.path().join("queue").join("rotational");
            if let Ok(s) = std::fs::read_to_string(&rot_path) {
                if s.trim() == "0" {
                    return true; // SSD trouvé → priorité
                }
                if s.trim() == "1" {
                    a_hdd = true;
                }
            }
        }
    }
    if a_hdd {
        return false;
    }
    true // défaut optimiste
}

fn maintenant_unix() -> u64 {
    use std::time::{SystemTime, UNIX_EPOCH};
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
