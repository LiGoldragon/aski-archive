use aski::db::{create_db, insert_ast};
use aski::codegen::{CodegenConfig, gen_domains_with_config, gen_structs_with_config, gen_function_stubs};
use aski::parser::parse_source;

/// Helper: parse aski, insert into DB, generate Rust, return both
fn aski_to_rust(aski_source: &str) -> (String, String, String) {
    let config = CodegenConfig { rkyv: false };
    let db = create_db().unwrap();
    let items = parse_source(aski_source).unwrap();
    insert_ast(&db, &items).unwrap();

    let domains = gen_domains_with_config(&db, &config).unwrap_or_default();
    let structs = gen_structs_with_config(&db, &config).unwrap_or_default();
    let functions = gen_function_stubs(&db).unwrap_or_default();
    (domains, structs, functions)
}

#[test]
fn generator_domain_to_rust() {
    // ASKI INPUT:
    //   Polarity (Solar Lunar)
    let (domains, _, _) = aski_to_rust("Polarity (Solar Lunar)");

    // RUST OUTPUT:
    assert_eq!(domains.trim(), "\
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Solar,
    Lunar,
}");
}

#[test]
fn composite_domain_to_rust() {
    // ASKI INPUT:
    //   Element (Fire Earth Air Water)
    let (domains, _, _) = aski_to_rust("Element (Fire Earth Air Water)");

    // RUST OUTPUT:
    assert_eq!(domains.trim(), "\
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    Fire,
    Earth,
    Air,
    Water,
}");
}

#[test]
fn domain_with_wrapping_variant_to_rust() {
    // ASKI INPUT:
    //   Option{T} (Some(T) None)
    // Note: codegen sees the parsed form with wraps
    let (domains, _, _) = aski_to_rust("Option (Some(T) None)");

    // RUST OUTPUT:
    assert!(domains.contains("pub enum Option"));
    assert!(domains.contains("Some(T)"));
    assert!(domains.contains("None,"));
}

#[test]
fn simple_struct_to_rust() {
    // ASKI INPUT:
    //   Point { X F64 Y F64 }
    let (_, structs, _) = aski_to_rust("Point { X F64 Y F64 }");

    // RUST OUTPUT:
    assert_eq!(structs.trim(), "\
#[derive(Debug, Clone)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}");
}

#[test]
fn struct_with_domain_type_to_rust() {
    // ASKI INPUT:
    //   NatalChart { SunSign Sign MoonSign Sign Rising Sign }
    let (_, structs, _) = aski_to_rust(
        "NatalChart { SunSign Sign MoonSign Sign Rising Sign }"
    );

    // RUST OUTPUT:
    assert_eq!(structs.trim(), "\
#[derive(Debug, Clone)]
pub struct NatalChart {
    pub sun_sign: Sign,
    pub moon_sign: Sign,
    pub rising: Sign,
}");
}

#[test]
fn function_no_args_to_rust() {
    // ASKI INPUT:
    //   now() Timestamp { ___ }
    let (_, _, functions) = aski_to_rust("now() Timestamp { ___ }");

    // RUST OUTPUT:
    assert_eq!(functions.trim(), "\
pub fn now() -> Timestamp {
    todo!()
}");
}

#[test]
fn function_with_args_to_rust() {
    // ASKI INPUT:
    //   add(U32 U32) U32 { ^(@U32_0 + @U32_1) }
    let (_, _, functions) = aski_to_rust("add(U32 U32) U32 { ^(@U32_0 + @U32_1) }");

    // RUST OUTPUT:
    assert_eq!(functions.trim(), "\
pub fn add(arg0: u32, arg1: u32) -> u32 {
    todo!()
}");
}

#[test]
fn function_with_borrow_to_rust() {
    // ASKI INPUT:
    //   describe(&NatalChart) String { ___ }
    let (_, _, functions) = aski_to_rust("describe(&NatalChart) String { ___ }");

    // RUST OUTPUT:
    assert!(functions.contains("pub fn describe(arg0: &NatalChart) -> String"));
}

#[test]
fn multiple_items_to_rust() {
    // ASKI INPUT:
    let aski = "\
Element (Fire Earth Air Water)
Modality (Cardinal Fixed Mutable)
Sign { Element Element Modality Modality }
classify(Sign) String { ___ }";

    let (domains, structs, functions) = aski_to_rust(aski);

    // RUST OUTPUT — domains:
    assert!(domains.contains("pub enum Element"));
    assert!(domains.contains("pub enum Modality"));

    // RUST OUTPUT — structs:
    assert!(structs.contains("pub struct Sign"));

    // RUST OUTPUT — functions:
    assert!(functions.contains("pub fn classify(arg0: Sign) -> String"));
}

#[test]
fn full_roundtrip_side_by_side() {
    // ══════════════════════════════════════════════
    // ASKI INPUT
    // ══════════════════════════════════════════════
    let aski = "\
Polarity (Solar Lunar)
Element (Fire Earth Air Water)
Point { X F64 Y F64 }
distance(Point Point) F64 { ___ }";

    let (domains, structs, functions) = aski_to_rust(aski);
    let rust = format!("{domains}{structs}{functions}");

    // ══════════════════════════════════════════════
    // RUST OUTPUT
    // ══════════════════════════════════════════════
    let expected = "\
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Solar,
    Lunar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Element {
    Fire,
    Earth,
    Air,
    Water,
}

#[derive(Debug, Clone)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

pub fn distance(arg0: Point, arg1: Point) -> f64 {
    todo!()
}
";

    assert_eq!(rust.trim_end(), expected.trim_end());
}
