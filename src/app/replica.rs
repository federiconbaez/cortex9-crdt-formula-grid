//! Caso de uso: una réplica compone el núcleo con un transporte y un almacén.
use crate::domain::cell::CellId;
use crate::domain::crdt::{GridState, Op};
use crate::domain::sheet::{materialize, Sheet};
use crate::ports::{OpStore, PortError, Transport};

pub struct Replica<T: Transport, S: OpStore> {
    pub id: u32,
    state: GridState,
    transport: T,
    store: S,
}

impl<T: Transport, S: OpStore> Replica<T, S> {
    /// Reconstruye la réplica desde su almacén.
    pub fn open(id: u32, transport: T, store: S) -> Result<Self, PortError> {
        let mut state = GridState::default();
        for op in store.load()? {
            state.apply(&op);
        }
        Ok(Self {
            id,
            state,
            transport,
            store,
        })
    }

    pub fn write(&mut self, cell: CellId, src: &str) -> Result<Op, PortError> {
        let op = self.state.local_set(self.id, cell, src);
        self.store.append(&op)?;
        self.transport.send(&op)?;
        Ok(op)
    }

    /// Recibe y aplica lo pendiente. Devuelve cuántas operaciones cambiaron el estado.
    pub fn sync(&mut self) -> Result<usize, PortError> {
        let mut changed = 0;
        for op in self.transport.poll()? {
            if self.state.apply(&op) {
                self.store.append(&op)?;
                changed += 1;
            }
        }
        Ok(changed)
    }

    pub fn state(&self) -> &GridState {
        &self.state
    }

    pub fn sheet(&self) -> Sheet {
        materialize(&self.state)
    }
}
