use std::io::Write;
use std::process::Command;

use aski::codegen::{CodegenConfig, generate_rust_from_db_with_config, generate_rust_from_ast_with_config};
use aski::db::{create_db, insert_ast};
use aski::parser::parse_source;

#[test]
fn simple_aski_parses_stores_generates_compiles() {
    // 1. Read simple.aski
    let source = std::fs::read_to_string(
        concat!(env!("CARGO_MANIFEST_DIR"), "/encoder/design/v0.6/examples/simple.aski")
    ).expect("failed to read simple.aski");

    // 2. Parse it
    let items = parse_source(&source).expect("failed to parse simple.aski");
    assert!(!items.is_empty(), "parsed zero items");

    // 3. Insert into CozoDB
    let db = create_db().expect("failed to create db");
    insert_ast(&db, &items).expect("failed to insert AST into db");

    // 4. Generate Rust code from DB (the correct path: source -> parse -> AST -> DB -> query -> codegen)
    let config = CodegenConfig { rkyv: false };
    let rust_code = generate_rust_from_db_with_config(&db, &config).expect("failed to generate Rust from DB");
    assert!(rust_code.contains("pub enum Element"));
    assert!(rust_code.contains("pub struct Point"));
    assert!(rust_code.contains("pub fn add"));
    assert!(rust_code.contains("fn main()"));

    // 5. Write the Rust to a temp file
    let dir = std::env::temp_dir();
    let rs_path = dir.join("aski_simple_test.rs");
    let bin_path = dir.join("aski_simple_test_bin");
    {
        let mut f = std::fs::File::create(&rs_path).expect("failed to create temp rs file");
        f.write_all(rust_code.as_bytes()).expect("failed to write rs");
    }

    // 6. Compile with rustc
    let output = Command::new("rustc")
        .arg(&rs_path)
        .arg("-o")
        .arg(&bin_path)
        .output()
        .expect("failed to run rustc");

    // 7. Assert compilation succeeds
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "rustc failed to compile generated Rust:\n{stderr}\n\nGenerated code:\n{rust_code}"
    );

    // Cleanup
    let _ = std::fs::remove_file(&rs_path);
    let _ = std::fs::remove_file(&bin_path);
}

#[test]
fn generated_code_matches_expected_output() {
    let source = std::fs::read_to_string(
        concat!(env!("CARGO_MANIFEST_DIR"), "/encoder/design/v0.6/examples/simple.aski")
    ).expect("failed to read simple.aski");

    let items = parse_source(&source).expect("failed to parse simple.aski");

    // Insert into CozoDB and generate from DB
    let config = CodegenConfig { rkyv: false };
    let db = create_db().expect("failed to create db");
    insert_ast(&db, &items).expect("failed to insert AST into db");
    let rust_code = generate_rust_from_db_with_config(&db, &config).expect("failed to generate Rust from DB");

    // Verify key structures
    assert!(rust_code.contains("#[derive(Debug, Clone, Copy, PartialEq, Eq)]"));
    assert!(rust_code.contains("pub enum Element {"));
    assert!(rust_code.contains("pub enum Modality {"));
    assert!(rust_code.contains("pub struct Point {"));
    assert!(rust_code.contains("pub const PI: f64 = 3.14159265358979;"));
    assert!(rust_code.contains("pub fn add(arg0: u32, arg1: u32) -> u32"));
    assert!(rust_code.contains("pub fn describe_element(arg0: Element) -> String"));
    assert!(rust_code.contains("pub fn circle_area(arg0: f64) -> f64"));
    assert!(rust_code.contains("pub trait Classifiable"));
    assert!(rust_code.contains("impl Classifiable for Point"));
    assert!(rust_code.contains("impl Point {"));

    // Verify match expressions use qualified variants
    assert!(rust_code.contains("Element::Fire"));
    assert!(rust_code.contains("Element::Water"));

    // Verify operator precedence in distance: multiplication before addition
    assert!(rust_code.contains("f64_0 * f64_0 + f64_1 * f64_1"));

    // Verify method call chain
    assert!(rust_code.contains(".sqrt()"));
}

/// Verify the AST-based codegen still works for comparison.
#[test]
fn ast_codegen_still_works() {
    let source = std::fs::read_to_string(
        concat!(env!("CARGO_MANIFEST_DIR"), "/encoder/design/v0.6/examples/simple.aski")
    ).expect("failed to read simple.aski");

    let items = parse_source(&source).expect("failed to parse simple.aski");
    let config = CodegenConfig { rkyv: false };
    let rust_code = generate_rust_from_ast_with_config(&items, &config);
    assert!(rust_code.contains("pub enum Element"));
    assert!(rust_code.contains("fn main()"));
}
