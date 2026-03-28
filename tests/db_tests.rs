use aski::db::*;
use aski::parser::parse_source;

#[test]
fn full_roundtrip_domains() {
    let db = create_db().unwrap();
    let src = r#"Polarity (Solar Lunar)
Modality (Cardinal Fixed Mutable)
Element (Fire Earth Air Water)"#;
    let items = parse_source(src).unwrap();
    insert_ast(&db, &items).unwrap();

    // Query all domains
    let domains = query_nodes_by_kind(&db, "domain").unwrap();
    assert_eq!(domains.len(), 3);

    // Query specific domain variants
    let polarity = query_domain_variants(&db, "Polarity").unwrap();
    assert_eq!(polarity.len(), 2);
    assert_eq!(polarity[0].1, "Solar");
    assert_eq!(polarity[1].1, "Lunar");

    let element = query_domain_variants(&db, "Element").unwrap();
    assert_eq!(element.len(), 4);
}

#[test]
fn full_roundtrip_struct() {
    let db = create_db().unwrap();
    let src = r#"NatalChart {
  SunSign Sign
  MoonSign Sign
  Rising Sign
  MoonPhase Phase
}"#;
    let items = parse_source(src).unwrap();
    insert_ast(&db, &items).unwrap();

    let fields = query_struct_fields(&db, "NatalChart").unwrap();
    assert_eq!(fields.len(), 4);
    assert_eq!(fields[0].1, "SunSign");
    assert_eq!(fields[0].2, "Sign");
    assert_eq!(fields[3].1, "MoonPhase");
    assert_eq!(fields[3].2, "Phase");
}

#[test]
fn full_roundtrip_trait_and_impl() {
    let db = create_db().unwrap();

    // Parse trait declaration
    let trait_src = "Sortable ([compare(Self Self) Ordering])";
    let items = parse_source(trait_src).unwrap();
    insert_ast(&db, &items).unwrap();

    // Verify trait exists
    let traits = query_nodes_by_kind(&db, "trait").unwrap();
    assert_eq!(traits.len(), 1);
    assert_eq!(traits[0].1, "Sortable");
}

#[test]
fn full_roundtrip_function() {
    let db = create_db().unwrap();
    let src = "add(U32 U32) U32 { ___ }";
    let items = parse_source(src).unwrap();
    insert_ast(&db, &items).unwrap();

    let sig = query_function_signature(&db, "add").unwrap();
    assert!(sig.is_some());
    let (inputs, output) = sig.unwrap();
    assert_eq!(inputs, vec!["U32", "U32"]);
    assert_eq!(output.as_deref(), Some("U32"));
}

#[test]
fn full_roundtrip_const() {
    let db = create_db().unwrap();
    let src = "!MaxSigns U32 {12}\n!Pi F64 {3.14}";
    let items = parse_source(src).unwrap();
    insert_ast(&db, &items).unwrap();

    let consts = query_nodes_by_kind(&db, "const").unwrap();
    assert_eq!(consts.len(), 2);
}

#[test]
fn query_nonexistent_domain() {
    let db = create_db().unwrap();
    let variants = query_domain_variants(&db, "Nonexistent").unwrap();
    assert!(variants.is_empty());
}

#[test]
fn query_nonexistent_function() {
    let db = create_db().unwrap();
    let sig = query_function_signature(&db, "nonexistent").unwrap();
    assert!(sig.is_none());
}

#[test]
fn mixed_items_roundtrip() {
    let db = create_db().unwrap();
    let src = r#"Element (Fire Earth Air Water)
Point { X F64 Y F64 }
!Pi F64 {3.14}
now() Timestamp { ___ }"#;
    let items = parse_source(src).unwrap();
    insert_ast(&db, &items).unwrap();

    assert_eq!(query_nodes_by_kind(&db, "domain").unwrap().len(), 1);
    assert_eq!(query_nodes_by_kind(&db, "struct").unwrap().len(), 1);
    assert_eq!(query_nodes_by_kind(&db, "const").unwrap().len(), 1);
    assert_eq!(query_nodes_by_kind(&db, "function").unwrap().len(), 1);
}

#[test]
fn roundtrip_function_with_new_binding() {
    let db = create_db().unwrap();
    let src = r#"test() Bool { ___ }"#;
    let items = parse_source(src).unwrap();
    insert_ast(&db, &items).unwrap();

    let sig = query_function_signature(&db, "test").unwrap();
    assert!(sig.is_some());
    let (inputs, output) = sig.unwrap();
    assert!(inputs.is_empty());
    assert_eq!(output.as_deref(), Some("Bool"));
}
