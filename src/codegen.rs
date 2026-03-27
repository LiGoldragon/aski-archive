//! Stub: Rust code generation from CozoDB-stored AST.
//!
//! This module will query the CozoDB relations and emit valid Rust source.
//! For the MVP, only stubs are provided.

use cozo::DbInstance;

use crate::db;

/// Generate Rust code for all domains in the database.
pub fn gen_domains(database: &DbInstance) -> Result<String, String> {
    let domains = db::query_nodes_by_kind(database, "domain")?;
    let mut output = String::new();

    for (_id, name) in &domains {
        let variants = db::query_domain_variants(database, name)?;
        output.push_str(&format!("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\n"));
        output.push_str(&format!("pub enum {name} {{\n"));
        for (_ord, vname, wraps) in &variants {
            if let Some(w) = wraps {
                output.push_str(&format!("    {vname}({w}),\n"));
            } else {
                output.push_str(&format!("    {vname},\n"));
            }
        }
        output.push_str("}\n\n");
    }

    Ok(output)
}

/// Generate Rust code for all structs in the database.
pub fn gen_structs(database: &DbInstance) -> Result<String, String> {
    let structs = db::query_nodes_by_kind(database, "struct")?;
    let mut output = String::new();

    for (_id, name) in &structs {
        let fields = db::query_struct_fields(database, name)?;
        output.push_str(&format!("#[derive(Debug, Clone)]\n"));
        output.push_str(&format!("pub struct {name} {{\n"));
        for (_ord, fname, ftype) in &fields {
            // Convert aski type ref to Rust type (simplified)
            let rust_type = aski_type_to_rust(ftype);
            let field_name = to_snake_case(fname);
            output.push_str(&format!("    pub {field_name}: {rust_type},\n"));
        }
        output.push_str("}\n\n");
    }

    Ok(output)
}

/// Generate Rust code for all function signatures.
pub fn gen_function_stubs(database: &DbInstance) -> Result<String, String> {
    let functions = db::query_nodes_by_kind(database, "function")?;
    let mut output = String::new();

    for (_id, name) in &functions {
        if let Some((inputs, ret)) = db::query_function_signature(database, name)? {
            let params: Vec<String> = inputs
                .iter()
                .enumerate()
                .map(|(i, t)| format!("arg{i}: {}", aski_type_to_rust(t)))
                .collect();
            let ret_type = ret
                .as_ref()
                .map(|r| format!(" -> {}", aski_type_to_rust(r)))
                .unwrap_or_default();
            let snake = to_snake_case(name);
            output.push_str(&format!(
                "pub fn {snake}({}){ret_type} {{\n    todo!()\n}}\n\n",
                params.join(", ")
            ));
        }
    }

    Ok(output)
}

/// Convert an aski type reference string to a Rust type string (simplified).
fn aski_type_to_rust(aski: &str) -> String {
    // Handle parameterized types: Vec(T) -> Vec<T>
    if let Some(idx) = aski.find('(') {
        let name = &aski[..idx];
        let params = &aski[idx + 1..aski.len() - 1];
        let rust_params: Vec<String> = params
            .split_whitespace()
            .map(aski_type_to_rust)
            .collect();
        return format!("{name}<{}>", rust_params.join(", "));
    }

    // Handle borrows
    if let Some(rest) = aski.strip_prefix('&') {
        return format!("&{}", aski_type_to_rust(rest.trim()));
    }
    if let Some(rest) = aski.strip_prefix('~') {
        return format!("&mut {}", aski_type_to_rust(rest.trim()));
    }

    // Direct type name mappings
    match aski {
        "Bool" => "bool".to_string(),
        "String" => "String".to_string(),
        "U8" => "u8".to_string(),
        "U16" => "u16".to_string(),
        "U32" => "u32".to_string(),
        "U64" => "u64".to_string(),
        "I8" => "i8".to_string(),
        "I16" => "i16".to_string(),
        "I32" => "i32".to_string(),
        "I64" => "i64".to_string(),
        "F32" => "f32".to_string(),
        "F64" => "f64".to_string(),
        other => other.to_string(),
    }
}

/// Convert PascalCase or camelCase to snake_case.
fn to_snake_case(s: &str) -> String {
    let mut result = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_uppercase() {
            if i > 0 {
                result.push('_');
            }
            result.push(ch.to_lowercase().next().unwrap());
        } else {
            result.push(ch);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{create_db, insert_ast};
    use crate::parser::parse_source;

    #[test]
    fn codegen_domain() {
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        let code = gen_domains(&db).unwrap();
        assert!(code.contains("pub enum Element"));
        assert!(code.contains("Fire,"));
        assert!(code.contains("Water,"));
    }

    #[test]
    fn codegen_struct() {
        let db = create_db().unwrap();
        let items = parse_source("Point { X F64 Y F64 }").unwrap();
        insert_ast(&db, &items).unwrap();

        let code = gen_structs(&db).unwrap();
        assert!(code.contains("pub struct Point"));
        assert!(code.contains("x: f64"));
        assert!(code.contains("y: f64"));
    }

    #[test]
    fn codegen_function_stub() {
        let db = create_db().unwrap();
        let items = parse_source("now() Timestamp { ___ }").unwrap();
        insert_ast(&db, &items).unwrap();

        let code = gen_function_stubs(&db).unwrap();
        assert!(code.contains("pub fn now() -> Timestamp"));
        assert!(code.contains("todo!()"));
    }

    #[test]
    fn type_conversion() {
        assert_eq!(aski_type_to_rust("U32"), "u32");
        assert_eq!(aski_type_to_rust("F64"), "f64");
        assert_eq!(aski_type_to_rust("Bool"), "bool");
        assert_eq!(aski_type_to_rust("Vec(String)"), "Vec<String>");
        assert_eq!(aski_type_to_rust("Result(T E)"), "Result<T, E>");
        assert_eq!(aski_type_to_rust("&Self"), "&Self");
    }
}
