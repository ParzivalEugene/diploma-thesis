use proptest::prelude::*;
use road_graph::{EpochTable, NodeId, Timestamp};

#[derive(Debug, Clone)]
enum Op {
    Set(u32, u64),
    Reset,
}

fn check_state(table: &EpochTable<Timestamp>, expected: &[Option<Timestamp>]) {
    for (idx, &want) in expected.iter().enumerate() {
        let node = NodeId::new(u32::try_from(idx).expect("размер таблицы мал"));
        assert_eq!(table.get(node), want, "несовпадение для вершины {idx}");
    }
}

#[test]
fn fresh_epoch_table_returns_none_for_all_nodes() {
    let table: EpochTable<Timestamp> = EpochTable::new(5);
    check_state(&table, &[None; 5]);
}

#[test]
fn stored_value_is_readable_until_reset() {
    let mut table: EpochTable<Timestamp> = EpochTable::new(4);
    let t = Timestamp::from_int_ms(12_345);
    table.set(NodeId::new(2), t);
    check_state(&table, &[None, None, Some(t), None]);
    table.reset();
    check_state(&table, &[None; 4]);
}

#[test]
fn overwriting_node_replaces_previous_value() {
    let mut table: EpochTable<Timestamp> = EpochTable::new(3);
    let first = Timestamp::from_int_ms(100);
    let second = Timestamp::from_int_ms(50);
    table.set(NodeId::new(1), first);
    table.set(NodeId::new(1), second);
    check_state(&table, &[None, Some(second), None]);
}

#[test]
fn reusing_table_after_reset_does_not_leak_previous_query() {
    let mut table: EpochTable<Timestamp> = EpochTable::new(4);
    table.set(NodeId::new(0), Timestamp::from_int_ms(10));
    table.set(NodeId::new(3), Timestamp::from_int_ms(99));
    table.reset();
    let fresh = Timestamp::from_int_ms(42);
    table.set(NodeId::new(1), fresh);
    check_state(&table, &[None, Some(fresh), None, None]);
}

fn op_strategy(len: u32) -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (0..len, 0_u64..1_000_000).prop_map(|(n, v)| Op::Set(n, v)),
        1 => Just(Op::Reset),
    ]
}

proptest! {
    #[test]
    fn epoch_table_matches_plain_vector_reference(
        ops in prop::collection::vec(op_strategy(16), 0..100),
    ) {
        let mut table: EpochTable<Timestamp> = EpochTable::new(16);
        let mut reference = vec![None; 16];
        for op in ops {
            match op {
                Op::Set(n, v) => {
                    let ts = Timestamp::from_int_ms(v);
                    table.set(NodeId::new(n), ts);
                    reference[n as usize] = Some(ts);
                }
                Op::Reset => {
                    table.reset();
                    reference.fill(None);
                }
            }
            check_state(&table, &reference);
        }
    }
}
