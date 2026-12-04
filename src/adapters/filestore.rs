//! Registro JSONL append-only. Una línea truncada al final (corte de energía) se descarta.
use crate::domain::crdt::Op;
use crate::ports::{OpStore, PortError};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

pub struct FileStore {
    path: PathBuf,
    file: File,
}

impl FileStore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, PortError> {
        let path = path.into();
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| PortError(format!("{}: {e}", path.display())))?;
        Ok(Self { path, file })
    }
}

impl OpStore for FileStore {
    fn append(&mut self, op: &Op) -> Result<(), PortError> {
        let mut line = serde_json::to_string(op).map_err(|e| PortError(e.to_string()))?;
        line.push('\n');
        self.file
            .write_all(line.as_bytes())
            .map_err(|e| PortError(e.to_string()))?;
        self.file.sync_data().map_err(|e| PortError(e.to_string()))
    }

    fn load(&self) -> Result<Vec<Op>, PortError> {
        let f = File::open(&self.path).map_err(|e| PortError(e.to_string()))?;
        let lines: Vec<String> = BufReader::new(f)
            .lines()
            .collect::<Result<_, _>>()
            .map_err(|e| PortError(e.to_string()))?;
        let mut out = Vec::with_capacity(lines.len());
        let last = lines.len().saturating_sub(1);
        for (i, l) in lines.iter().enumerate() {
            match serde_json::from_str(l) {
                Ok(op) => out.push(op),
                Err(_) if i == last => break,
                Err(e) => return Err(PortError(format!("línea {} corrupta: {e}", i + 1))),
            }
        }
        Ok(out)
    }
}
