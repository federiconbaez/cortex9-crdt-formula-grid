//! Red simulada determinista: reordena, duplica y demora entregas según una semilla.
use crate::domain::crdt::Op;
use crate::ports::{PortError, Transport};
use std::cell::RefCell;
use std::rc::Rc;

/// SplitMix64: PRNG pequeño y reproducible.
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next_u64() % n
    }
}

struct Inflight {
    to: usize,
    due: u64,
    op: Op,
}

struct Net {
    tick: u64,
    rng: Rng,
    dup_pct: u64,
    max_delay: u64,
    inflight: Vec<Inflight>,
    peers: usize,
    delivered: u64,
    duplicated: u64,
}

#[derive(Clone)]
pub struct MemNet(Rc<RefCell<Net>>);

impl MemNet {
    pub fn new(peers: usize, seed: u64, dup_pct: u64, max_delay: u64) -> Self {
        Self(Rc::new(RefCell::new(Net {
            tick: 0,
            rng: Rng::new(seed),
            dup_pct,
            max_delay,
            inflight: Vec::new(),
            peers,
            delivered: 0,
            duplicated: 0,
        })))
    }

    pub fn endpoint(&self, id: usize) -> MemEndpoint {
        MemEndpoint {
            net: self.clone(),
            id,
        }
    }

    /// Avanza el reloj de la red una unidad.
    pub fn step(&self) {
        self.0.borrow_mut().tick += 1;
    }

    /// Libera todo lo pendiente (fin de partición/simulación).
    pub fn flush(&self) {
        let mut n = self.0.borrow_mut();
        n.tick += n.max_delay + 1;
    }

    pub fn pending(&self) -> usize {
        self.0.borrow().inflight.len()
    }

    pub fn stats(&self) -> (u64, u64) {
        let n = self.0.borrow();
        (n.delivered, n.duplicated)
    }
}

pub struct MemEndpoint {
    net: MemNet,
    id: usize,
}

impl Transport for MemEndpoint {
    fn send(&mut self, op: &Op) -> Result<(), PortError> {
        let mut guard = self.net.0.borrow_mut();
        let n = &mut *guard;
        for to in 0..n.peers {
            if to == self.id {
                continue;
            }
            let copies = if n.rng.below(100) < n.dup_pct { 2 } else { 1 };
            n.duplicated += copies - 1;
            for _ in 0..copies {
                let due = n.tick + n.rng.below(n.max_delay + 1);
                n.inflight.push(Inflight {
                    to,
                    due,
                    op: op.clone(),
                });
            }
        }
        Ok(())
    }

    fn poll(&mut self) -> Result<Vec<Op>, PortError> {
        let mut guard = self.net.0.borrow_mut();
        let n = &mut *guard;
        let tick = n.tick;
        let mut out = Vec::new();
        let mut keep = Vec::with_capacity(n.inflight.len());
        for m in n.inflight.drain(..) {
            if m.to == self.id && m.due <= tick {
                out.push(m.op);
            } else {
                keep.push(m);
            }
        }
        n.inflight = keep;
        // Orden de entrega aleatorio dentro del lote.
        for i in (1..out.len()).rev() {
            let j = n.rng.below(i as u64 + 1) as usize;
            out.swap(i, j);
        }
        n.delivered += out.len() as u64;
        Ok(out)
    }
}
