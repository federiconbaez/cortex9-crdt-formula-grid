use crdt_formula_grid::adapters::filestore::FileStore;
use crdt_formula_grid::adapters::memnet::MemNet;
use crdt_formula_grid::app::replica::Replica;
use crdt_formula_grid::app::sim::{digest, run, SimConfig};
use crdt_formula_grid::domain::cell::CellId;
use std::process::ExitCode;

fn arg(name: &str, default: u64) -> u64 {
    let args: Vec<String> = std::env::args().collect();
    args.iter()
        .position(|a| a == name)
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn main() -> ExitCode {
    let cfg = SimConfig {
        replicas: arg("--replicas", 3) as usize,
        ops: arg("--ops", 10_000) as usize,
        seed: arg("--seed", 42),
        side: 8,
    };
    let rep = match run(&cfg) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("réplicas            {}", cfg.replicas);
    println!("operaciones         {}", rep.ops);
    println!(
        "entregas            {} ({} duplicadas por la red)",
        rep.delivered, rep.duplicated
    );
    println!("celdas vivas        {}", rep.live_cells);
    println!("ciclos al escribir  {}", rep.local_cycles);
    println!(
        "ciclos al fusionar  {} (aparecen al recibir operaciones remotas)",
        rep.merge_cycles
    );
    println!("cuarentenas finales {}", rep.quarantined);
    println!("huella de la hoja   {:016x}", rep.digest);
    println!(
        "convergencia        {}",
        if rep.converged { "OK" } else { "FALLA" }
    );

    // Persistencia: una réplica en disco se reconstruye idéntica.
    let dir = std::path::Path::new("demo-out");
    let _ = std::fs::create_dir_all(dir);
    let path = dir.join("replica-1.jsonl");
    let _ = std::fs::remove_file(&path);
    let net = MemNet::new(1, cfg.seed, 0, 0);
    let persisted = (|| {
        let mut r = Replica::open(1, net.endpoint(0), FileStore::open(&path)?)?;
        r.write(CellId::parse("A1").expect("A1"), "21")?;
        r.write(CellId::parse("A2").expect("A2"), "=A1*2")?;
        let before = digest(&r.sheet());
        let again = Replica::open(1, net.endpoint(0), FileStore::open(&path)?)?;
        Ok::<bool, crdt_formula_grid::ports::PortError>(before == digest(&again.sheet()))
    })();
    let restored = matches!(persisted, Ok(true));
    println!(
        "restauración disco  {}",
        if restored { "OK" } else { "FALLA" }
    );

    if rep.converged && restored {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
