//! Convergencia fuerte: cualquier orden y duplicación de entrega produce la misma hoja.
use crdt_formula_grid::domain::cell::CellId;
use crdt_formula_grid::domain::crdt::{GridState, Op, Stamp};
use crdt_formula_grid::domain::sheet::materialize;
use proptest::prelude::*;

fn cell() -> impl Strategy<Value = CellId> {
    (0u16..4, 1u16..5).prop_map(|(c, r)| CellId::new(c, r).unwrap())
}

fn src() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        (0u32..50).prop_map(|n| n.to_string()),
        (cell(), cell()).prop_map(|(a, b)| format!("={a}+{b}")),
        (cell(), cell()).prop_map(|(a, b)| format!("=SUM({a}:{b})")),
        cell().prop_map(|a| format!("={a}*2")),
    ]
}

/// Tres réplicas generan operaciones concurrentes con relojes de Lamport propios.
fn ops() -> impl Strategy<Value = Vec<Op>> {
    prop::collection::vec((0u32..3, cell(), src()), 1..60).prop_map(|v| {
        let mut clocks = [0u64; 3];
        v.into_iter()
            .map(|(r, cell, src)| {
                clocks[r as usize] += 1;
                Op::Set {
                    cell,
                    src,
                    stamp: Stamp {
                        lamport: clocks[r as usize],
                        replica: r,
                    },
                }
            })
            .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn any_delivery_order_converges(ops in ops(), seeds in prop::collection::vec(any::<u64>(), 3)) {
        let mut sheets = Vec::new();
        let mut states = Vec::new();
        for seed in seeds {
            let mut order: Vec<Op> = ops.clone();
            // duplicar algunas y permutar con la semilla
            let extra: Vec<Op> = ops.iter().enumerate().filter(|(i, _)| (seed >> (i % 64)) & 1 == 1).map(|(_, o)| o.clone()).collect();
            order.extend(extra);
            let mut x = seed | 1;
            for i in (1..order.len()).rev() {
                x ^= x << 13; x ^= x >> 7; x ^= x << 17;
                order.swap(i, (x % (i as u64 + 1)) as usize);
            }
            let mut st = GridState::default();
            for o in &order { st.apply(o); }
            sheets.push(materialize(&st));
            states.push(st);
        }
        prop_assert!(states.windows(2).all(|w| w[0].same_content(&w[1])));
        prop_assert!(sheets.windows(2).all(|w| w[0] == w[1]));
        // Toda celda en cuarentena vale Cycle; ninguna otra vale Cycle.
        for v in sheets[0].cells.values() {
            let is_cycle = matches!(v.value, crdt_formula_grid::domain::sheet::Value::Err(crdt_formula_grid::domain::sheet::ErrKind::Cycle));
            prop_assert_eq!(is_cycle, v.quarantined);
        }
    }
}
