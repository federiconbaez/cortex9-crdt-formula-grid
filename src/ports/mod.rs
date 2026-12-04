//! Puertos: lo que el núcleo necesita del mundo exterior.
use crate::domain::crdt::Op;
use std::fmt;

#[derive(Debug)]
pub struct PortError(pub String);

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PortError {}

/// Difusión al-menos-una-vez y sin orden de operaciones entre réplicas.
pub trait Transport {
    fn send(&mut self, op: &Op) -> Result<(), PortError>;
    fn poll(&mut self) -> Result<Vec<Op>, PortError>;
}

/// Registro durable de operaciones de una réplica.
pub trait OpStore {
    fn append(&mut self, op: &Op) -> Result<(), PortError>;
    fn load(&self) -> Result<Vec<Op>, PortError>;
}
