use arkanalyzer::{IntMap, LogLevel, Logger, PackedSparseMap, SparseBitVector};

#[test]
fn sparse_collections_round_trip() {
    let mut map = IntMap::new(64, 8);
    map.add(3, 7);
    assert!(map.contains(3, 7));
    assert_eq!(map.get_as_array(3), vec![7]);

    let mut sparse = PackedSparseMap::new(4, 8);
    let value = sparse.get_or_insert(1, 5, || 42);
    assert_eq!(value, 42);
    assert_eq!(sparse.get(1, 5), Some(42));

    let mut bits = SparseBitVector::new();
    bits.set(130);
    assert!(bits.test(130));
}

#[test]
fn logger_is_exported() {
    let logger = Logger::new("facade");
    assert_eq!(logger.module(), "facade");
    logger.info("hello");
    assert!(LogLevel::parse("TRACE").is_some());
}
