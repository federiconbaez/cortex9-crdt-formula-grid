//! Simulación reproducible de N réplicas sobre `MemNet`.
use super::replica::Replica;
use crate::adapters::memnet::{MemEndpoint, MemNet, Rng};
use crate::domain::cell::CellId;
use crate::domain::crdt::Op;
use crate::domain::sheet::Sheet;
use crate::ports::{OpStore, PortError};
use std::cell::RefCell;
use std::rc::Rc;

/// Almacén en memoria compartible (para simular reinicios sin disco).
#[derive(Clone, Default)]
pub struct MemStore(pub Rc<RefCell<Vec<Op>>>);

impl OpStore for MemStore {
    fn append(&mut self, op: &Op) -> Result<(), PortError> {
        self.0.borrow_mut().push(op.clone());
        Ok(())
    }
    fn load(&self) -> Result<Vec<Op>, PortError> {
        Ok(self.0.borrow().clone())
    }
}

pub struct SimConfig {
    pub replicas: usize,
    pub ops: usize,
    pub seed: u64,
    /// Lado de la región escrita: chico para forzar choques y ciclos por fusión.
    pub side: u16,
}

pub struct SimReport {
    pub ops: usize,
    pub delivered: u64,
    pub duplicated: u64,
    pub converged: bool,
    pub live_cells: usize,
    pub quarantined: usize,
    /// Veces que una réplica pasó de hoja acíclica a cíclica por una escritura propia.
    pub local_cycles: usize,
    /// Veces que pasó a cíclica al *recibir* operaciones: ciclos que nadie escribió entero.
    pub merge_cycles: usize,
    pub digest: u64,
}

fn random_src(rng: &mut Rng, side: u16) -> String {
    let cell = |rng: &mut Rng| {
        CellId::new(
            rng.below(side as u64) as u16,
            1 + rng.below(side as u64) as u16,
        )
        .expect("dentro del límite")
    };
    match rng.below(10) {
        0 => String::new(),
        1..=3 => format!("{}", rng.below(100)),
        4 => format!("=SUM({}:{})", cell(rng), cell(rng)),
        5 => "=1/0".to_string(),
        _ => {
            let k = 1 + rng.below(3);
            let mut s = format!("={}", cell(rng));
            for _ in 1..k {
                let op = ["+", "-", "*"][rng.below(3) as usize];
                s.push_str(&format!("{op}{}", cell(rng)));
            }
            s
        }
    }
}

/// FNV-1a de 64 bits sobre la representación de la hoja: huella estable entre plataformas.
pub fn digest(sheet: &Sheet) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in format!("{:?}", sheet).bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

pub fn run(cfg: &SimConfig) -> Result<SimReport, PortError> {
    let net = MemNet::new(cfg.replicas, cfg.seed, 15, 8);
    let mut reps: Vec<Replica<MemEndpoint, MemStore>> = (0..cfg.replicas)
        .map(|i| Replica::open(i as u32 + 1, net.endpoint(i), MemStore::default()))
        .collect::<Result<_, _>>()?;
    let mut rng = Rng::new(cfg.seed ^ 0xA5A5_A5A5);
    let (mut local_cycles, mut merge_cycles) = (0usize, 0usize);
    let mut cyclic: Vec<bool> = vec![false; cfg.replicas];
    for _ in 0..cfg.ops {
        let who = rng.below(cfg.replicas as u64) as usize;
        let cell = CellId::new(
            rng.below(cfg.side as u64) as u16,
            1 + rng.below(cfg.side as u64) as u16,
        )
        .expect("dentro del límite");
        let src = random_src(&mut rng, cfg.side);
        reps[who].write(cell, &src)?;
        let now = !reps[who].sheet().quarantine_log.is_empty();
        if now && !cyclic[who] {
            local_cycles += 1;
        }
        cyclic[who] = now;
        net.step();
        for (i, r) in reps.iter_mut().enumerate() {
            if r.sync()? > 0 {
                let now = !r.sheet().quarantine_log.is_empty();
                if now && !cyclic[i] {
                    merge_cycles += 1;
                }
                cyclic[i] = now;
            }
        }
    }
    net.flush();
    for r in reps.iter_mut() {
        r.sync()?;
    }
    let sheets: Vec<Sheet> = reps.iter().map(|r| r.sheet()).collect();
    let converged = reps
        .windows(2)
        .all(|w| w[0].state().same_content(w[1].state()))
        && sheets.windows(2).all(|w| w[0] == w[1])
        && net.pending() == 0;
    let (delivered, duplicated) = net.stats();
    Ok(SimReport {
        ops: cfg.ops,
        delivered,
        duplicated,
        converged,
        live_cells: sheets[0].cells.len(),
        quarantined: sheets[0].quarantine_log.len(),
        local_cycles,
        merge_cycles,
        digest: digest(&sheets[0]),
    })
}
