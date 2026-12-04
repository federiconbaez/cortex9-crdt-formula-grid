//! Transporte TCP: una operación JSON por línea. Conexión punto a punto con un par.
use crate::domain::crdt::Op;
use crate::ports::{PortError, Transport};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::TcpStream;

pub struct TcpTransport {
    writer: TcpStream,
    reader: BufReader<TcpStream>,
    partial: String,
}

fn io(e: std::io::Error) -> PortError {
    PortError(format!("tcp: {e}"))
}

impl TcpTransport {
    pub fn new(stream: TcpStream) -> Result<Self, PortError> {
        stream.set_nonblocking(true).map_err(io)?;
        let reader = BufReader::new(stream.try_clone().map_err(io)?);
        Ok(Self {
            writer: stream,
            reader,
            partial: String::new(),
        })
    }
}

impl Transport for TcpTransport {
    fn send(&mut self, op: &Op) -> Result<(), PortError> {
        let mut line = serde_json::to_string(op).map_err(|e| PortError(e.to_string()))?;
        line.push('\n');
        self.writer.set_nonblocking(false).map_err(io)?;
        let r = self.writer.write_all(line.as_bytes());
        self.writer.set_nonblocking(true).map_err(io)?;
        r.map_err(io)
    }

    fn poll(&mut self) -> Result<Vec<Op>, PortError> {
        let mut out = Vec::new();
        loop {
            match self.reader.read_line(&mut self.partial) {
                Ok(0) => break,
                Ok(_) if self.partial.ends_with('\n') => {
                    let op: Op = serde_json::from_str(self.partial.trim_end())
                        .map_err(|e| PortError(format!("línea inválida: {e}")))?;
                    out.push(op);
                    self.partial.clear();
                }
                Ok(_) => break,
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) => return Err(io(e)),
            }
        }
        Ok(out)
    }
}
