use super::cell::CellId;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Num(f64),
    Ref(CellId),
    Range(CellId, CellId),
    Neg(Box<Expr>),
    Bin(Box<Expr>, BinOp, Box<Expr>),
    Call(Func, Vec<Expr>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Func {
    Sum,
    Min,
    Max,
    Avg,
}

/// Rango máximo expandible: protege de `A1:ZZ9999` (6,7 M celdas).
pub const MAX_RANGE_CELLS: usize = 10_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError(pub String);

impl Expr {
    /// Referencias directas (rangos expandidos). Error si un rango excede `MAX_RANGE_CELLS`.
    pub fn deps(&self) -> Result<BTreeSet<CellId>, ParseError> {
        let mut out = BTreeSet::new();
        self.collect(&mut out)?;
        Ok(out)
    }

    fn collect(&self, out: &mut BTreeSet<CellId>) -> Result<(), ParseError> {
        match self {
            Expr::Num(_) => {}
            Expr::Ref(c) => {
                out.insert(*c);
            }
            Expr::Range(a, b) => {
                for c in expand(*a, *b)? {
                    out.insert(c);
                }
            }
            Expr::Neg(e) => e.collect(out)?,
            Expr::Bin(l, _, r) => {
                l.collect(out)?;
                r.collect(out)?;
            }
            Expr::Call(_, args) => {
                for a in args {
                    a.collect(out)?;
                }
            }
        }
        Ok(())
    }
}

pub fn expand(a: CellId, b: CellId) -> Result<Vec<CellId>, ParseError> {
    let (c0, c1) = (a.col.min(b.col), a.col.max(b.col));
    let (r0, r1) = (a.row.min(b.row), a.row.max(b.row));
    let n = (c1 - c0 + 1) as usize * (r1 - r0 + 1) as usize;
    if n > MAX_RANGE_CELLS {
        return Err(ParseError(format!(
            "rango de {n} celdas supera {MAX_RANGE_CELLS}"
        )));
    }
    let mut v = Vec::with_capacity(n);
    for col in c0..=c1 {
        for row in r0..=r1 {
            v.push(CellId { col, row });
        }
    }
    Ok(v)
}

/// Parser descendente recursivo con profundidad acotada.
pub fn parse(src: &str) -> Result<Expr, ParseError> {
    let toks = lex(src)?;
    let mut p = Parser {
        toks,
        pos: 0,
        depth: 0,
    };
    let e = p.expr()?;
    if p.pos != p.toks.len() {
        return Err(ParseError(format!("token sobrante en posición {}", p.pos)));
    }
    Ok(e)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(f64),
    Ident(String),
    Op(char),
}

fn lex(src: &str) -> Result<Vec<Tok>, ParseError> {
    let cs: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let st = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                i += 1;
            }
            let s: String = cs[st..i].iter().collect();
            let n: f64 = s
                .parse()
                .map_err(|_| ParseError(format!("número inválido '{s}'")))?;
            out.push(Tok::Num(n));
        } else if c.is_ascii_alphabetic() {
            let st = i;
            while i < cs.len() && cs[i].is_ascii_alphanumeric() {
                i += 1;
            }
            out.push(Tok::Ident(cs[st..i].iter().collect()));
        } else if "+-*/(),:".contains(c) {
            out.push(Tok::Op(c));
            i += 1;
        } else {
            return Err(ParseError(format!("carácter inesperado '{c}'")));
        }
    }
    Ok(out)
}

const MAX_DEPTH: usize = 64;

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    depth: usize,
}

impl Parser {
    fn peek_op(&self) -> Option<char> {
        match self.toks.get(self.pos) {
            Some(Tok::Op(c)) => Some(*c),
            _ => None,
        }
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek_op() == Some(c) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn enter(&mut self) -> Result<(), ParseError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(ParseError("anidamiento excesivo".into()));
        }
        Ok(())
    }

    fn expr(&mut self) -> Result<Expr, ParseError> {
        self.enter()?;
        let mut l = self.term()?;
        loop {
            let op = match self.peek_op() {
                Some('+') => BinOp::Add,
                Some('-') => BinOp::Sub,
                _ => break,
            };
            self.pos += 1;
            let r = self.term()?;
            l = Expr::Bin(Box::new(l), op, Box::new(r));
        }
        self.depth -= 1;
        Ok(l)
    }

    fn term(&mut self) -> Result<Expr, ParseError> {
        let mut l = self.unary()?;
        loop {
            let op = match self.peek_op() {
                Some('*') => BinOp::Mul,
                Some('/') => BinOp::Div,
                _ => break,
            };
            self.pos += 1;
            let r = self.unary()?;
            l = Expr::Bin(Box::new(l), op, Box::new(r));
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Expr, ParseError> {
        if self.eat('-') {
            self.enter()?;
            let e = self.unary()?;
            self.depth -= 1;
            return Ok(Expr::Neg(Box::new(e)));
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Expr, ParseError> {
        let tok = self
            .toks
            .get(self.pos)
            .cloned()
            .ok_or_else(|| ParseError("fin inesperado".into()))?;
        self.pos += 1;
        match tok {
            Tok::Num(n) => Ok(Expr::Num(n)),
            Tok::Op('(') => {
                let e = self.expr()?;
                if !self.eat(')') {
                    return Err(ParseError("falta ')'".into()));
                }
                Ok(e)
            }
            Tok::Ident(name) => {
                if self.eat('(') {
                    let f = match name.to_ascii_uppercase().as_str() {
                        "SUM" => Func::Sum,
                        "MIN" => Func::Min,
                        "MAX" => Func::Max,
                        "AVG" => Func::Avg,
                        _ => return Err(ParseError(format!("función desconocida '{name}'"))),
                    };
                    let mut args = Vec::new();
                    if !self.eat(')') {
                        loop {
                            args.push(self.arg()?);
                            if self.eat(')') {
                                break;
                            }
                            if !self.eat(',') {
                                return Err(ParseError("se esperaba ',' o ')'".into()));
                            }
                        }
                    }
                    return Ok(Expr::Call(f, args));
                }
                let a = CellId::parse(&name)
                    .ok_or_else(|| ParseError(format!("referencia inválida '{name}'")))?;
                if self.eat(':') {
                    return Err(ParseError("rango fuera de función".into()));
                }
                Ok(Expr::Ref(a))
            }
            Tok::Op(c) => Err(ParseError(format!("operador inesperado '{c}'"))),
        }
    }

    fn arg(&mut self) -> Result<Expr, ParseError> {
        if let (Some(Tok::Ident(a)), Some(Tok::Op(':')), Some(Tok::Ident(b))) = (
            self.toks.get(self.pos),
            self.toks.get(self.pos + 1),
            self.toks.get(self.pos + 2),
        ) {
            let (a, b) = (a.clone(), b.clone());
            let ca = CellId::parse(&a)
                .ok_or_else(|| ParseError(format!("referencia inválida '{a}'")))?;
            let cb = CellId::parse(&b)
                .ok_or_else(|| ParseError(format!("referencia inválida '{b}'")))?;
            self.pos += 3;
            expand(ca, cb)?;
            return Ok(Expr::Range(ca, cb));
        }
        self.expr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(s: &str) -> CellId {
        CellId::parse(s).unwrap()
    }

    #[test]
    fn precedence() {
        let e = parse("1+2*3").unwrap();
        assert_eq!(
            e,
            Expr::Bin(
                Box::new(Expr::Num(1.0)),
                BinOp::Add,
                Box::new(Expr::Bin(
                    Box::new(Expr::Num(2.0)),
                    BinOp::Mul,
                    Box::new(Expr::Num(3.0))
                ))
            )
        );
    }

    #[test]
    fn deps_with_range() {
        let e = parse("SUM(A1:B2, C3) - D4").unwrap();
        let d: Vec<String> = e.deps().unwrap().iter().map(|c| c.to_string()).collect();
        assert_eq!(d, ["A1", "A2", "B1", "B2", "C3", "D4"]);
    }

    #[test]
    fn huge_range_rejected() {
        assert!(parse("SUM(A1:ZZ9999)").is_err());
    }

    #[test]
    fn deep_nesting_rejected_not_overflow() {
        let s = format!("{}1{}", "(".repeat(500), ")".repeat(500));
        assert!(parse(&s).is_err());
        let s = format!("{}1", "-".repeat(500));
        assert!(parse(&s).is_err());
    }

    #[test]
    fn errors() {
        for s in ["", "1+", "FOO(1)", "A1:B2", "(1", "1 2", "#", "A0"] {
            assert!(parse(s).is_err(), "{s}");
        }
        assert_eq!(
            parse("-A1").unwrap(),
            Expr::Neg(Box::new(Expr::Ref(c("A1"))))
        );
    }
}
