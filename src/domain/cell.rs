use serde::{Deserialize, Serialize};
use std::fmt;

/// Coordenada de celda: columna 0-based y fila 1-based.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CellId {
    pub col: u16,
    pub row: u16,
}

pub const MAX_COL: u16 = 26 * 27 - 1; // ZZ
pub const MAX_ROW: u16 = 9999;

impl CellId {
    pub fn new(col: u16, row: u16) -> Option<Self> {
        (col <= MAX_COL && (1..=MAX_ROW).contains(&row)).then_some(Self { col, row })
    }

    /// Parsea `A1`, `zz9999`. Devuelve `None` si no es una referencia válida.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        let split = s.find(|c: char| c.is_ascii_digit())?;
        let (letters, digits) = s.split_at(split);
        if letters.is_empty()
            || letters.len() > 2
            || !letters.chars().all(|c| c.is_ascii_alphabetic())
        {
            return None;
        }
        if digits.is_empty()
            || !digits.chars().all(|c| c.is_ascii_digit())
            || digits.starts_with('0')
        {
            return None;
        }
        let mut col: u32 = 0;
        for c in letters.chars() {
            col = col * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
        }
        let row: u32 = digits.parse().ok()?;
        if row > MAX_ROW as u32 {
            return None;
        }
        Self::new((col - 1) as u16, row as u16)
    }
}

impl fmt::Display for CellId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = self.col as u32;
        if c < 26 {
            write!(f, "{}", (b'A' + c as u8) as char)?;
        } else {
            let first = c / 26 - 1;
            let second = c % 26;
            write!(
                f,
                "{}{}",
                (b'A' + first as u8) as char,
                (b'A' + second as u8) as char
            )?;
        }
        write!(f, "{}", self.row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_simple_and_double_letters() {
        for s in ["A1", "Z9", "AA10", "AZ3", "ZZ9999", "B12"] {
            assert_eq!(CellId::parse(s).unwrap().to_string(), s);
        }
    }

    #[test]
    fn rejects_garbage() {
        for s in ["", "1A", "A0", "A01", "AAA1", "A10000", "A-1", "A1B"] {
            assert!(CellId::parse(s).is_none(), "{s}");
        }
    }

    #[test]
    fn lowercase_accepted() {
        assert_eq!(CellId::parse("c7"), CellId::new(2, 7));
    }
}
