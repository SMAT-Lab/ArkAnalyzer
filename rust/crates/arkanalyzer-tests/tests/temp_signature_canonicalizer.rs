use arkanalyzer_core::common::temp_signature_canonicalizer::TempSignatureCanonicalizer;

fn make_sig(name: &str) -> String {
    name.to_string()
}

#[test]
fn register_assigns_a_new_id_per_call() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register(make_sig("foo"));
    let second = canonicalizer.register(make_sig("foo"));
    assert_ne!(first, second, "the temporary space indexes instances, not values");
    assert_eq!(canonicalizer.register(make_sig("bar")), 2);
}

#[test]
fn len_counts_live_slots() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    assert_eq!(canonicalizer.len(), 0);
    assert!(canonicalizer.is_empty());
    canonicalizer.register(make_sig("a"));
    canonicalizer.register(make_sig("b"));
    assert_eq!(canonicalizer.len(), 2);
    assert_eq!(canonicalizer.live_count(), 2);
    assert_eq!(canonicalizer.total_registered(), 2);
    assert_eq!(canonicalizer.retired_count(), 0);
}

#[test]
fn get_returns_the_registered_signature() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let id = canonicalizer.register(make_sig("foo"));
    assert_eq!(canonicalizer.get(id), Some("foo".to_string()));
    assert_eq!(canonicalizer.get_mut(id), Some(&mut "foo".to_string()));
    assert_eq!(canonicalizer.get(id + 100), None);
}

#[test]
fn retire_empties_the_slot_and_keeps_the_three_number_invariant() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register(make_sig("a"));
    let second = canonicalizer.register(make_sig("b"));
    canonicalizer.retire(first);
    assert_eq!(canonicalizer.get(first), None);
    assert_eq!(canonicalizer.get(second), Some("b".to_string()));
    assert_eq!(canonicalizer.live_count(), 1);
    assert_eq!(canonicalizer.total_registered(), 2);
    assert_eq!(canonicalizer.retired_count(), 1);
    assert_eq!(canonicalizer.total_registered(), canonicalizer.live_count() + canonicalizer.retired_count());
}

#[test]
fn retire_with_replacement_records_the_formal_id() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let id = canonicalizer.register(make_sig("a"));
    assert_eq!(canonicalizer.get_replacement(id), -1);
    canonicalizer.retire_with_replacement(id, 42);
    assert_eq!(canonicalizer.get(id), None);
    assert_eq!(canonicalizer.get_replacement(id), 42);
    assert_eq!(canonicalizer.get_replacement(id + 100), -1);
}

#[test]
fn pinning_protects_a_live_slot() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let pinned = canonicalizer.register(make_sig("pinned"));
    let free = canonicalizer.register(make_sig("free"));
    canonicalizer.pin(pinned);
    assert!(canonicalizer.is_pinned(pinned));
    assert!(!canonicalizer.is_pinned(free));
    canonicalizer.retire(pinned);
    assert!(!canonicalizer.is_pinned(pinned), "a retired slot is no longer pinned");
    assert_eq!(canonicalizer.get(pinned), None);
}

#[test]
fn clear_resets_every_slot_and_counter() {
    let mut canonicalizer: TempSignatureCanonicalizer<String> = TempSignatureCanonicalizer::new();
    let first = canonicalizer.register(make_sig("a"));
    let second = canonicalizer.register(make_sig("b"));
    canonicalizer.retire(second);
    canonicalizer.clear();
    assert_eq!(canonicalizer.len(), 0);
    assert_eq!(canonicalizer.live_count(), 0);
    assert_eq!(canonicalizer.total_registered(), 0);
    assert_eq!(canonicalizer.retired_count(), 0);
    assert_eq!(canonicalizer.get(first), None);
    assert_eq!(canonicalizer.get_replacement(second), -1);
}
