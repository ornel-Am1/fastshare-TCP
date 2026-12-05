use std::path::Path;
use transfert_core::capacites::Capacites;

fn main() {
    println!("════════════ DÉTECTION INSTANTANÉE ════════════\n");
    let cap = Capacites::detecter();
    println!("{}", cap.resume());

    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    let defaut = format!("{}/Téléchargements/FastShare", home);
    let chemin = std::env::args().nth(1).unwrap_or(defaut);

    println!("\n════════════ BENCHMARK DISQUE (1-2 s) ════════════\n");
    println!("Cible : {}\n", chemin);
    let cap_bench = Capacites::benchmark(Path::new(&chemin));
    println!("{}", cap_bench.resume());

    println!("\n════════════ CACHE ════════════\n");
    let cache = transfert_core::capacites::chemin_cache();
    match cap_bench.sauvegarder(&cache) {
        Ok(()) => println!("Sauvegardé : {}", cache.display()),
        Err(e) => println!("Échec sauvegarde : {e}"),
    }

    println!("\n════════════ RECHARGEMENT DEPUIS CACHE ════════════\n");
    let reloaded = Capacites::charger_ou_detecter();
    println!("version       : v{}", reloaded.version);
    println!("ram_mb        : {}", reloaded.ram_mb);
    println!("cpu_count     : {}", reloaded.cpu_count);
    println!("ssd           : {}", reloaded.disque_est_ssd);
    println!("chunk_size    : {} Mo", reloaded.chunk_size / 1_048_576);
    println!("channel       : {}", reloaded.channel_capacity);
    println!("calcule_le    : {}", reloaded.calcule_le);
}
