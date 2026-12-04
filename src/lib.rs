//! cortex9-crdt-formula-grid: planilla local-first con CRDT sobre el grafo de dependencias.
//!
//! Capas: `domain` (puro) ← `ports` (traits) ← `adapters` (I/O) ← `app` (composición).
pub mod adapters;
pub mod app;
pub mod domain;
pub mod ports;
