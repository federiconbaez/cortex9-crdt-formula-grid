use super::cell::CellId;
use super::crdt::{GridState, Stamp};
use super::formula::{self, expand, BinOp, Expr, Func};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrKind {
    Parse,
    Div0,
    Cycle,
    Ref,
    Type,
    Overflow,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Num(f64),
    Text(String),
    Err(ErrKind),
}

#[derive(Clone, Debug, PartialEq)]
pub struct CellView {
    pub src: String,
    pub value: Value,
    pub quarantined: bool,
}

/// Hoja materializada: función pura del `GridState`.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sheet {
    pub cells: BTreeMap<CellId, CellView>,
    /// Celdas puestas en cuarentena, en el orden en que se rompieron los ciclos.
    pub quarantine_log: Vec<CellId>,
}

impl Sheet {
    pub fn value(&self, c: CellId) -> Option<&Value> {
        self.cells.get(&c).map(|v| &v.value)
    }
}

enum Content {
    Num(f64),
    Text(String),
    Formula(Expr, BTreeSet<CellId>),
    Bad,
}

fn classify(src: &str) -> Content {
    if let Some(f) = src.strip_prefix('=') {
        return match formula::parse(f).and_then(|e| e.deps().map(|d| (e, d))) {
            Ok((e, d)) => Content::Formula(e, d),
            Err(_) => Content::Bad,
        };
    }
    match src.trim().parse::<f64>() {
        Ok(n) if n.is_finite() => Content::Num(n),
        _ => Content::Text(src.to_string()),
    }
}

pub fn materialize(state: &GridState) -> Sheet {
    let mut contents: BTreeMap<CellId, (Stamp, String, Content)> = BTreeMap::new();
    for (c, st, src) in state.live() {
        contents.insert(c, (st, src.to_string(), classify(src)));
    }

    // Aristas celda → dependencia, sólo entre fórmulas (un literal no tiene salidas, no forma ciclos).
    let mut edges: BTreeMap<CellId, Vec<CellId>> = BTreeMap::new();
    for (c, (_, _, k)) in &contents {
        if let Content::Formula(_, deps) = k {
            let out: Vec<CellId> = deps
                .iter()
                .copied()
                .filter(|d| matches!(contents.get(d), Some((_, _, Content::Formula(..)))))
                .collect();
            edges.insert(*c, out);
        }
    }

    let mut quarantined: BTreeSet<CellId> = BTreeSet::new();
    let mut log = Vec::new();
    loop {
        let comps = cyclic_sccs(&edges, &quarantined);
        if comps.is_empty() {
            break;
        }
        for comp in comps {
            let victim = comp
                .iter()
                .copied()
                .max_by_key(|c| (contents[c].0, *c))
                .expect("componente no vacía");
            quarantined.insert(victim);
            log.push(victim);
        }
    }

    let order = topo_order(&edges, &quarantined);
    let mut values: BTreeMap<CellId, Value> = BTreeMap::new();
    for (c, (_, _, k)) in &contents {
        let v = match k {
            Content::Num(n) => Some(Value::Num(*n)),
            Content::Text(t) => Some(Value::Text(t.clone())),
            Content::Bad => Some(Value::Err(ErrKind::Parse)),
            Content::Formula(..) if quarantined.contains(c) => Some(Value::Err(ErrKind::Cycle)),
            Content::Formula(..) => None,
        };
        if let Some(v) = v {
            values.insert(*c, v);
        }
    }
    for c in order {
        if let Content::Formula(e, _) = &contents[&c].2 {
            let v = eval(e, &values);
            values.insert(c, v);
        }
    }

    let cells = contents
        .into_iter()
        .map(|(c, (_, src, _))| {
            let value = values.remove(&c).expect("toda celda viva tiene valor");
            (
                c,
                CellView {
                    src,
                    value,
                    quarantined: quarantined.contains(&c),
                },
            )
        })
        .collect();
    Sheet {
        cells,
        quarantine_log: log,
    }
}

/// Tarjan iterativo. Devuelve las SCC cíclicas (tamaño > 1 o autolazo), ignorando nodos en cuarentena.
fn cyclic_sccs(
    edges: &BTreeMap<CellId, Vec<CellId>>,
    removed: &BTreeSet<CellId>,
) -> Vec<Vec<CellId>> {
    let nodes: Vec<CellId> = edges
        .keys()
        .copied()
        .filter(|c| !removed.contains(c))
        .collect();
    let idx_of: BTreeMap<CellId, usize> = nodes.iter().enumerate().map(|(i, c)| (*c, i)).collect();
    let adj: Vec<Vec<usize>> = nodes
        .iter()
        .map(|c| {
            edges[c]
                .iter()
                .filter_map(|d| idx_of.get(d).copied())
                .collect()
        })
        .collect();
    let n = nodes.len();
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack = Vec::new();
    let mut next = 0usize;
    let mut out = Vec::new();
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        let mut call: Vec<(usize, usize)> = vec![(root, 0)];
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on_stack[root] = true;
        while let Some(&mut (v, ref mut ei)) = call.last_mut() {
            if *ei < adj[v].len() {
                let w = adj[v][*ei];
                *ei += 1;
                if index[w] == usize::MAX {
                    index[w] = next;
                    low[w] = next;
                    next += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    call.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                call.pop();
                if let Some(&(u, _)) = call.last() {
                    low[u] = low[u].min(low[v]);
                }
                if low[v] == index[v] {
                    let mut comp = Vec::new();
                    loop {
                        let w = stack.pop().expect("pila tarjan");
                        on_stack[w] = false;
                        comp.push(nodes[w]);
                        if w == v {
                            break;
                        }
                    }
                    if comp.len() > 1 || adj[v].contains(&v) {
                        comp.sort();
                        out.push(comp);
                    }
                }
            }
        }
    }
    out
}

/// Orden de Kahn (dependencias primero) de las fórmulas no puestas en cuarentena.
fn topo_order(edges: &BTreeMap<CellId, Vec<CellId>>, removed: &BTreeSet<CellId>) -> Vec<CellId> {
    let mut indeg: BTreeMap<CellId, usize> = BTreeMap::new();
    let mut users: BTreeMap<CellId, Vec<CellId>> = BTreeMap::new();
    for (c, deps) in edges {
        if removed.contains(c) {
            continue;
        }
        let live: Vec<CellId> = deps
            .iter()
            .copied()
            .filter(|d| !removed.contains(d))
            .collect();
        indeg.insert(*c, live.len());
        for d in live {
            users.entry(d).or_default().push(*c);
        }
    }
    let mut ready: Vec<CellId> = indeg
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(c, _)| *c)
        .collect();
    ready.reverse();
    let mut out = Vec::with_capacity(indeg.len());
    while let Some(c) = ready.pop() {
        out.push(c);
        if let Some(us) = users.get(&c) {
            for u in us {
                let d = indeg.get_mut(u).expect("usuario registrado");
                *d -= 1;
                if *d == 0 {
                    ready.push(*u);
                }
            }
        }
    }
    debug_assert_eq!(out.len(), indeg.len(), "el grafo efectivo debe ser un DAG");
    out
}

fn lookup(c: CellId, values: &BTreeMap<CellId, Value>) -> Result<Option<f64>, ErrKind> {
    match values.get(&c) {
        None => Ok(None),
        Some(Value::Num(n)) => Ok(Some(*n)),
        Some(Value::Text(_)) => Err(ErrKind::Type),
        Some(Value::Err(_)) => Err(ErrKind::Ref),
    }
}

fn num(e: &Expr, values: &BTreeMap<CellId, Value>) -> Result<f64, ErrKind> {
    let r = match e {
        Expr::Num(n) => *n,
        Expr::Ref(c) => lookup(*c, values)?.unwrap_or(0.0),
        Expr::Range(..) => return Err(ErrKind::Type),
        Expr::Neg(x) => -num(x, values)?,
        Expr::Bin(l, op, r) => {
            let (a, b) = (num(l, values)?, num(r, values)?);
            match op {
                BinOp::Add => a + b,
                BinOp::Sub => a - b,
                BinOp::Mul => a * b,
                BinOp::Div if b == 0.0 => return Err(ErrKind::Div0),
                BinOp::Div => a / b,
            }
        }
        Expr::Call(f, args) => {
            // Semántica de planilla: en rangos se ignoran vacíos y textos; los errores se propagan.
            let mut xs = Vec::new();
            for a in args {
                match a {
                    Expr::Range(p, q) => {
                        for c in expand(*p, *q).map_err(|_| ErrKind::Parse)? {
                            match values.get(&c) {
                                Some(Value::Num(n)) => xs.push(*n),
                                Some(Value::Err(_)) => return Err(ErrKind::Ref),
                                _ => {}
                            }
                        }
                    }
                    other => xs.push(num(other, values)?),
                }
            }
            match f {
                Func::Sum => xs.iter().sum(),
                Func::Min | Func::Max if xs.is_empty() => 0.0,
                Func::Min => xs.iter().copied().fold(f64::INFINITY, f64::min),
                Func::Max => xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                Func::Avg if xs.is_empty() => return Err(ErrKind::Div0),
                Func::Avg => xs.iter().sum::<f64>() / xs.len() as f64,
            }
        }
    };
    if r.is_finite() {
        Ok(r)
    } else {
        Err(ErrKind::Overflow)
    }
}

fn eval(e: &Expr, values: &BTreeMap<CellId, Value>) -> Value {
    match num(e, values) {
        Ok(n) => Value::Num(n),
        Err(k) => Value::Err(k),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::crdt::Op;

    fn c(s: &str) -> CellId {
        CellId::parse(s).unwrap()
    }

    fn set(st: &mut GridState, r: u32, cell: &str, src: &str) -> Op {
        st.local_set(r, c(cell), src)
    }

    #[test]
    fn evaluates_chain_and_functions() {
        let mut s = GridState::default();
        set(&mut s, 1, "A1", "2");
        set(&mut s, 1, "A2", "3");
        set(&mut s, 1, "A3", "=SUM(A1:A2)*2");
        set(&mut s, 1, "B1", "=AVG(A1:A3, 10)");
        set(&mut s, 1, "B2", "=MAX(A1:A3)-MIN(A1,A2)");
        let sh = materialize(&s);
        assert_eq!(sh.value(c("A3")), Some(&Value::Num(10.0)));
        assert_eq!(sh.value(c("B1")), Some(&Value::Num(6.25)));
        assert_eq!(sh.value(c("B2")), Some(&Value::Num(8.0)));
    }

    #[test]
    fn errors_propagate() {
        let mut s = GridState::default();
        set(&mut s, 1, "A1", "=1/0");
        set(&mut s, 1, "A2", "=A1+1");
        set(&mut s, 1, "A3", "hola");
        set(&mut s, 1, "A4", "=A3*2");
        set(&mut s, 1, "A5", "=SUM(A3, 1)");
        set(&mut s, 1, "A6", "=(");
        let sh = materialize(&s);
        assert_eq!(sh.value(c("A1")), Some(&Value::Err(ErrKind::Div0)));
        assert_eq!(sh.value(c("A2")), Some(&Value::Err(ErrKind::Ref)));
        assert_eq!(sh.value(c("A4")), Some(&Value::Err(ErrKind::Type)));
        assert_eq!(sh.value(c("A5")), Some(&Value::Err(ErrKind::Type)));
        assert_eq!(sh.value(c("A6")), Some(&Value::Err(ErrKind::Parse)));
    }

    #[test]
    fn merge_created_cycle_quarantines_newest_write() {
        // Réplica 1 escribe A1=B1+1; réplica 2, sin verla, escribe B1=A1+1. Ninguna creó un ciclo sola.
        let mut r1 = GridState::default();
        let mut r2 = GridState::default();
        let o1 = set(&mut r1, 1, "A1", "=B1+1");
        let o2 = set(&mut r2, 2, "B1", "=A1+1");
        assert!(materialize(&r1).quarantine_log.is_empty());
        r1.apply(&o2);
        r2.apply(&o1);
        let (s1, s2) = (materialize(&r1), materialize(&r2));
        assert_eq!(s1, s2);
        // Mismo lamport (1); desempata la réplica: gana la cuarentena B1 (réplica 2, marca mayor).
        assert_eq!(s1.quarantine_log, vec![c("B1")]);
        assert_eq!(s1.value(c("B1")), Some(&Value::Err(ErrKind::Cycle)));
        assert_eq!(s1.value(c("A1")), Some(&Value::Err(ErrKind::Ref)));
    }

    #[test]
    fn self_loop_and_nested_cycles() {
        let mut s = GridState::default();
        set(&mut s, 1, "A1", "=A1");
        set(&mut s, 1, "B1", "=C1");
        set(&mut s, 1, "C1", "=D1");
        set(&mut s, 1, "D1", "=B1+C1");
        let sh = materialize(&s);
        assert!(sh.cells[&c("A1")].quarantined);
        // D1 es la escritura más nueva del ciclo {B1,C1,D1}; tras quitarla no queda ciclo.
        assert_eq!(sh.quarantine_log, vec![c("A1"), c("D1")]);
        assert_eq!(sh.value(c("B1")), Some(&Value::Err(ErrKind::Ref)));
    }

    #[test]
    fn breaking_cycle_restores_values() {
        let mut s = GridState::default();
        set(&mut s, 1, "A1", "=B1");
        set(&mut s, 1, "B1", "=A1");
        set(&mut s, 1, "B1", "7");
        let sh = materialize(&s);
        assert!(sh.quarantine_log.is_empty());
        assert_eq!(sh.value(c("A1")), Some(&Value::Num(7.0)));
    }

    #[test]
    fn long_chain_no_stack_overflow() {
        let mut s = GridState::default();
        set(&mut s, 1, "A1", "1");
        for r in 2..=9999u16 {
            let cell = CellId::new(0, r).unwrap();
            let prev = CellId::new(0, r - 1).unwrap();
            s.local_set(1, cell, format!("={prev}+1"));
        }
        // Cerrar el ciclo largo: A1 = A9999.
        set(&mut s, 1, "A1", "=A9999");
        let sh = materialize(&s);
        assert_eq!(sh.quarantine_log, vec![c("A1")]);
        assert_eq!(sh.value(c("A9999")), Some(&Value::Err(ErrKind::Ref)));
    }
}
