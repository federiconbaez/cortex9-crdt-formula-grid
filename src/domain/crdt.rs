use super::cell::CellId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Marca de Lamport con desempate por réplica: orden total.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Stamp {
    pub lamport: u64,
    pub replica: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Op {
    Set {
        cell: CellId,
        src: String,
        stamp: Stamp,
    },
}

impl Op {
    pub fn stamp(&self) -> Stamp {
        match self {
            Op::Set { stamp, .. } => *stamp,
        }
    }
}

/// Registro LWW por celda. El borrado es una escritura de `""` (lápida), así que
/// `apply` es conmutativo, asociativo e idempotente.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GridState {
    cells: BTreeMap<CellId, (Stamp, String)>,
    clock: u64,
}

impl GridState {
    /// Aplica una operación. Devuelve `true` si cambió el contenido vigente.
    pub fn apply(&mut self, op: &Op) -> bool {
        let Op::Set { cell, src, stamp } = op;
        self.clock = self.clock.max(stamp.lamport);
        match self.cells.get(cell) {
            Some((cur, _)) if cur >= stamp => false,
            _ => {
                self.cells.insert(*cell, (*stamp, src.clone()));
                true
            }
        }
    }

    /// Crea una operación local con marca mayor a todo lo observado.
    pub fn local_set(&mut self, replica: u32, cell: CellId, src: impl Into<String>) -> Op {
        self.clock += 1;
        let op = Op::Set {
            cell,
            src: src.into(),
            stamp: Stamp {
                lamport: self.clock,
                replica,
            },
        };
        self.apply(&op);
        op
    }

    /// Celdas con contenido no vacío, en orden.
    pub fn live(&self) -> impl Iterator<Item = (CellId, Stamp, &str)> {
        self.cells
            .iter()
            .filter(|(_, (_, s))| !s.is_empty())
            .map(|(c, (st, s))| (*c, *st, s.as_str()))
    }

    pub fn get(&self, cell: CellId) -> Option<&str> {
        self.cells
            .get(&cell)
            .map(|(_, s)| s.as_str())
            .filter(|s| !s.is_empty())
    }

    pub fn clock(&self) -> u64 {
        self.clock
    }

    /// Igualdad de contenido ignorando el reloj local (que depende del historial de escrituras locales).
    pub fn same_content(&self, other: &Self) -> bool {
        self.cells == other.cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> CellId {
        CellId::parse(s).unwrap()
    }

    #[test]
    fn lww_and_idempotence() {
        let mut a = GridState::default();
        let o1 = Op::Set {
            cell: c("A1"),
            src: "1".into(),
            stamp: Stamp {
                lamport: 1,
                replica: 1,
            },
        };
        let o2 = Op::Set {
            cell: c("A1"),
            src: "2".into(),
            stamp: Stamp {
                lamport: 1,
                replica: 2,
            },
        };
        assert!(a.apply(&o2));
        assert!(!a.apply(&o1));
        assert!(!a.apply(&o2));
        assert_eq!(a.get(c("A1")), Some("2"));
    }

    #[test]
    fn local_set_dominates_observed() {
        let mut a = GridState::default();
        a.apply(&Op::Set {
            cell: c("B2"),
            src: "x".into(),
            stamp: Stamp {
                lamport: 40,
                replica: 9,
            },
        });
        let op = a.local_set(1, c("B2"), "y");
        assert_eq!(op.stamp().lamport, 41);
        assert_eq!(a.get(c("B2")), Some("y"));
    }

    #[test]
    fn tombstone_hides_cell() {
        let mut a = GridState::default();
        a.local_set(1, c("A1"), "5");
        a.local_set(1, c("A1"), "");
        assert_eq!(a.get(c("A1")), None);
        assert_eq!(a.live().count(), 0);
    }
}
