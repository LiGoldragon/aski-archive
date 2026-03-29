//! Rust code generation from aski.
//!
//! Primary path: source -> parse -> AST -> insert into CozoDB -> query CozoDB -> generate Rust
//!   - `generate_rust_from_db(db)` — queries all relations, emits compilable Rust
//!   - `gen_domains/gen_structs/gen_function_stubs` — partial DB generators (stubs only)

use std::collections::HashMap;

use cozo::DbInstance;

use crate::db;

/// Controls what derives and features the generated Rust includes.
#[derive(Clone, Debug)]
pub struct CodegenConfig {
    /// Include rkyv derives (Archive, Serialize, Deserialize) on types.
    pub rkyv: bool,
}

impl Default for CodegenConfig {
    fn default() -> Self {
        Self { rkyv: true }
    }
}

impl CodegenConfig {
    pub fn enum_derives(&self) -> &str {
        if self.rkyv {
            "#[derive(Debug, Clone, Copy, PartialEq, Eq, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]\n"
        } else {
            "#[derive(Debug, Clone, Copy, PartialEq, Eq)]\n"
        }
    }

    pub fn struct_derives(&self) -> &str {
        if self.rkyv {
            "#[derive(Debug, Clone, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]\n"
        } else {
            "#[derive(Debug, Clone)]\n"
        }
    }
}




/// Generate a binding variable name from type name and optional ordinal.
fn binding_var_name(type_name: &str, ord: Option<u32>) -> String {
    let base = type_name_to_var(type_name);
    match ord {
        Some(n) => format!("{base}_{n}"),
        None => format!("{base}_0"),
    }
}

/// Convert a type name to a variable name.
fn type_name_to_var(name: &str) -> String {
    match name {
        "Bool" => "bool".to_string(),
        "String" => "string".to_string(),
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
        other => to_snake_case(other),
    }
}

fn is_known_method(name: &str) -> bool {
    matches!(
        name,
        "sqrt" | "abs" | "len" | "clone" | "to_string" | "is_empty" | "unwrap"
    )
}

// ═══════════════════════════════════════════════════════════════════
// DB-based full code generation — queries CozoDB, emits compilable Rust
// ═══════════════════════════════════════════════════════════════════

/// Generate complete, compilable Rust source by querying CozoDB.
/// This is the primary codegen path — AST is never walked directly.
pub fn generate_rust_from_db(db: &DbInstance) -> Result<String, String> {
    generate_rust_from_db_with_config(db, &CodegenConfig::default())
}

pub fn generate_rust_from_db_with_config(db: &DbInstance, config: &CodegenConfig) -> Result<String, String> {
    // Build variant-to-domain map from DB for qualified references
    let variant_map = build_variant_map_from_db(db)?;
    let mut out = String::new();

    // Query all top-level nodes in source order
    let nodes = db::query_all_top_level_nodes(db)?;

    for (node_id, kind, name) in &nodes {
        match kind.as_str() {
            "domain" => gen_domain_from_db(&mut out, db, &name, config)?,
            "struct" => gen_struct_from_db(&mut out, db, &name, config)?,
            "const" => gen_const_from_db(&mut out, db, *node_id)?,
            "function" => gen_function_from_db(&mut out, db, *node_id, &name, &variant_map)?,
            "trait" => gen_trait_from_db(&mut out, db, *node_id, &name)?,
            "impl" => gen_trait_impl_from_db(&mut out, db, *node_id, &name, &variant_map)?,
            "inherent_impl" => gen_inherent_impl_from_db(&mut out, db, *node_id, &name, &variant_map)?,
            _ => {} // skip aliases, modules, etc. for now
        }
    }

    out.push_str("fn main() {}\n");
    Ok(out)
}

/// Build a variant_name -> domain_name map from the DB.
fn build_variant_map_from_db(db: &DbInstance) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    let domains = db::query_nodes_by_kind(db, "domain")?;
    for (_id, domain_name) in &domains {
        let variants = db::query_domain_variants(db, domain_name)?;
        for (_ord, vname, _wraps) in variants {
            map.insert(vname, domain_name.clone());
        }
    }
    // Built-in bool variants
    map.insert("True".to_string(), "bool".to_string());
    map.insert("False".to_string(), "bool".to_string());
    Ok(map)
}

fn gen_domain_from_db(out: &mut String, db: &DbInstance, name: &str, config: &CodegenConfig) -> Result<(), String> {
    let variants = db::query_domain_variants(db, name)?;
    out.push_str(config.enum_derives());
    out.push_str(&format!("pub enum {name} {{\n"));
    for (_ord, vname, wraps) in &variants {
        if let Some(w) = wraps {
            out.push_str(&format!("    {vname}({}),\n", aski_type_to_rust(w)));
        } else {
            out.push_str(&format!("    {vname},\n"));
        }
    }
    out.push_str("}\n\n");
    Ok(())
}

fn gen_struct_from_db(out: &mut String, db: &DbInstance, name: &str, config: &CodegenConfig) -> Result<(), String> {
    let fields = db::query_struct_fields(db, name)?;
    out.push_str(config.struct_derives());
    out.push_str(&format!("pub struct {name} {{\n"));
    for (_ord, fname, ftype) in &fields {
        let rust_type = aski_type_to_rust(ftype);
        let field_name = to_snake_case(fname);
        out.push_str(&format!("    pub {field_name}: {rust_type},\n"));
    }
    out.push_str("}\n\n");
    Ok(())
}

fn gen_const_from_db(out: &mut String, db: &DbInstance, node_id: i64) -> Result<(), String> {
    let (name, type_ref, has_value) = db::query_constant(db, node_id)?
        .ok_or_else(|| format!("constant node {} not found", node_id))?;
    let rust_type = aski_type_to_rust(&type_ref);
    let screaming = to_screaming_snake(&name);

    if has_value {
        // Query body expressions — constants have exprs as children of the node
        let children = db::query_child_exprs(db, node_id)?;
        if let Some((child_id, _kind, _ord, _val)) = children.first() {
            let val = emit_expr_from_db(db, *child_id, &DbExprCtx::default())?;
            out.push_str(&format!("pub const {screaming}: {rust_type} = {val};\n\n"));
        } else {
            out.push_str(&format!("pub const {screaming}: {rust_type} = todo!();\n\n"));
        }
    } else {
        out.push_str(&format!("pub const {screaming}: {rust_type} = todo!();\n\n"));
    }
    Ok(())
}

fn gen_function_from_db(
    out: &mut String,
    db: &DbInstance,
    node_id: i64,
    name: &str,
    variant_map: &HashMap<String, String>,
) -> Result<(), String> {
    let (inputs, output, _is_method, _receiver) = db::query_signature(db, node_id)?
        .ok_or_else(|| format!("signature for function {} not found", name))?;

    let params: Vec<String> = inputs.iter().enumerate()
        .map(|(i, t)| format!("arg{i}: {}", aski_type_to_rust(t)))
        .collect();
    let ret = output.as_ref()
        .map(|r| format!(" -> {}", aski_type_to_rust(r)))
        .unwrap_or_default();
    let snake = to_snake_case(name);

    out.push_str(&format!("pub fn {snake}({}){ret} {{\n", params.join(", ")));

    let ctx = DbExprCtx {
        inputs: inputs.clone(),
        self_type: None,
        indent: 1,
        variant_map,
        bindings: Vec::new(),
    };
    gen_body_from_db(out, db, node_id, &ctx)?;
    out.push_str("}\n\n");
    Ok(())
}

fn gen_trait_from_db(
    out: &mut String,
    db: &DbInstance,
    node_id: i64,
    name: &str,
) -> Result<(), String> {
    out.push_str(&format!("pub trait {name} {{\n"));

    // Query method signatures (child nodes of the trait)
    let methods = db::query_child_nodes(db, node_id)?;
    for (method_id, _kind, method_name) in &methods {
        if let Some((inputs, output, _is_method, _receiver)) = db::query_signature(db, *method_id)? {
            let params = gen_method_param_list_from_db(&inputs, false);
            let ret = output.as_ref()
                .map(|r| format!(" -> {}", aski_type_to_rust(r)))
                .unwrap_or_default();
            out.push_str(&format!("    fn {}({params}){ret};\n", to_snake_case(method_name)));
        }
    }

    out.push_str("}\n\n");
    Ok(())
}

fn gen_trait_impl_from_db(
    out: &mut String,
    db: &DbInstance,
    node_id: i64,
    trait_name: &str,
    variant_map: &HashMap<String, String>,
) -> Result<(), String> {
    // Get impl_body child nodes
    let impl_bodies = db::query_child_nodes(db, node_id)?;

    for (impl_body_id, _kind, type_name) in &impl_bodies {
        out.push_str(&format!("impl {trait_name} for {type_name} {{\n"));

        // Get methods under this impl_body
        let methods = db::query_child_nodes(db, *impl_body_id)?;
        for (method_id, _kind, method_name) in &methods {
            gen_method_impl_from_db(out, db, *method_id, method_name, type_name, 1, false, variant_map)?;
        }

        out.push_str("}\n\n");
    }
    Ok(())
}

fn gen_inherent_impl_from_db(
    out: &mut String,
    db: &DbInstance,
    node_id: i64,
    type_name: &str,
    variant_map: &HashMap<String, String>,
) -> Result<(), String> {
    out.push_str(&format!("impl {type_name} {{\n"));

    let methods = db::query_child_nodes(db, node_id)?;
    for (method_id, _kind, method_name) in &methods {
        gen_method_impl_from_db(out, db, *method_id, &method_name, type_name, 1, true, variant_map)?;
    }

    out.push_str("}\n\n");
    Ok(())
}

fn gen_method_impl_from_db(
    out: &mut String,
    db: &DbInstance,
    method_id: i64,
    method_name: &str,
    self_type: &str,
    base_indent: usize,
    is_inherent: bool,
    variant_map: &HashMap<String, String>,
) -> Result<(), String> {
    let indent = "    ".repeat(base_indent);
    let (inputs, output, _is_method, _receiver) = db::query_signature(db, method_id)?
        .ok_or_else(|| format!("signature for method {} not found", method_name))?;

    let params = gen_method_param_list_from_db(&inputs, true);
    let ret = output.as_ref()
        .map(|r| format!(" -> {}", aski_type_to_rust(r)))
        .unwrap_or_default();
    let snake = to_snake_case(method_name);
    let vis = if is_inherent { "pub " } else { "" };

    out.push_str(&format!("{indent}{vis}fn {snake}({params}){ret} {{\n"));

    let ctx = DbExprCtx {
        inputs: inputs.clone(),
        self_type: Some(self_type.to_string()),
        indent: base_indent + 1,
        variant_map,
        bindings: Vec::new(),
    };
    gen_body_from_db(out, db, method_id, &ctx)?;
    out.push_str(&format!("{indent}}}\n"));
    Ok(())
}

/// Generate function/method body from DB by querying child exprs.
fn gen_body_from_db(
    out: &mut String,
    db: &DbInstance,
    owner_id: i64,
    ctx: &DbExprCtx,
) -> Result<(), String> {
    let children = db::query_child_exprs(db, owner_id)?;

    if children.is_empty() {
        let indent = "    ".repeat(ctx.indent);
        out.push_str(&format!("{indent}todo!()\n"));
        return Ok(());
    }

    if children.len() == 1 && children[0].1 == "stub" {
        let indent = "    ".repeat(ctx.indent);
        out.push_str(&format!("{indent}todo!()\n"));
        return Ok(());
    }

    let indent = "    ".repeat(ctx.indent);
    let mut ctx = ctx.clone();

    for (i, (child_id, kind, _ordinal, value)) in children.iter().enumerate() {
        let is_last = i == children.len() - 1;
        gen_statement_from_db(out, db, *child_id, kind, value.as_deref(), &mut ctx, &indent, is_last)?;
    }
    Ok(())
}

fn gen_statement_from_db(
    out: &mut String,
    db: &DbInstance,
    expr_id: i64,
    kind: &str,
    value: Option<&str>,
    ctx: &mut DbExprCtx,
    indent: &str,
    is_last: bool,
) -> Result<(), String> {
    match kind {
        "binding" => {
            let val_str = value.unwrap_or("");
            let (type_name, ord) = db::decode_name_ord(val_str);
            // Get the child expression (the value being bound)
            let children = db::query_child_exprs(db, expr_id)?;
            if let Some((child_id, _kind, _ord, _val)) = children.first() {
                let val = emit_expr_from_db(db, *child_id, ctx)?;
                let var_name = binding_var_name(type_name, ord);
                ctx.bindings.push((type_name.to_string(), ord));
                out.push_str(&format!("{indent}let {var_name} = {val};\n"));
            }
        }
        "return" => {
            let children = db::query_child_exprs(db, expr_id)?;
            if let Some((child_id, child_kind, _ord, _val)) = children.first() {
                // Strip unnecessary Group wrapper for cleaner output
                let actual_id = if child_kind == "group" {
                    let inner = db::query_child_exprs(db, *child_id)?;
                    inner.first().map(|(id, _, _, _)| *id).unwrap_or(*child_id)
                } else {
                    *child_id
                };
                let val = emit_expr_from_db(db, actual_id, ctx)?;
                if is_last {
                    out.push_str(&format!("{indent}{val}\n"));
                } else {
                    out.push_str(&format!("{indent}return {val};\n"));
                }
            }
        }
        _ => {
            let val = emit_expr_from_db(db, expr_id, ctx)?;
            if is_last {
                out.push_str(&format!("{indent}{val}\n"));
            } else {
                out.push_str(&format!("{indent}{val};\n"));
            }
        }
    }
    Ok(())
}

/// DB-based expression context — mirrors ExprCtx but works with DB string types.
#[derive(Clone)]
struct DbExprCtx<'a> {
    inputs: Vec<String>,
    self_type: Option<String>,
    indent: usize,
    variant_map: &'a HashMap<String, String>,
    bindings: Vec<(String, Option<u32>)>,
}

impl<'a> Default for DbExprCtx<'a> {
    fn default() -> Self {
        static EMPTY_MAP: std::sync::LazyLock<HashMap<String, String>> =
            std::sync::LazyLock::new(HashMap::new);
        Self {
            inputs: Vec::new(),
            self_type: None,
            indent: 1,
            variant_map: &EMPTY_MAP,
            bindings: Vec::new(),
        }
    }
}

impl<'a> DbExprCtx<'a> {
    fn has_binding(&self, type_name: &str, ord: Option<u32>) -> bool {
        self.bindings.iter().any(|(n, o)| n == type_name && *o == ord)
    }

    fn qualify_variant(&self, name: &str) -> String {
        if let Some(domain) = self.variant_map.get(name) {
            if domain == "bool" {
                match name {
                    "True" => "true".to_string(),
                    "False" => "false".to_string(),
                    _ => name.to_string(),
                }
            } else {
                format!("{domain}::{name}")
            }
        } else {
            name.to_string()
        }
    }

    fn resolve_instance_ref(&self, name: &str, ord: Option<u32>) -> String {
        if name == "Self" {
            return "self".to_string();
        }

        if self.has_binding(name, ord) {
            return binding_var_name(name, ord);
        }

        // Check input parameters
        let has_self = self.inputs.first().map_or(false, |t| is_self_type_str(t));
        let effective_ord = ord.unwrap_or(0) as usize;
        let mut match_count = 0;

        for (i, input) in self.inputs.iter().enumerate() {
            if is_self_type_str(input) && i == 0 {
                continue;
            }
            let input_name = type_str_base_name(input);
            if input_name == name {
                if match_count == effective_ord {
                    if self.self_type.is_some() && has_self {
                        let other_idx = count_non_self_before_str(&self.inputs, i);
                        return if other_idx == 0 {
                            "other".to_string()
                        } else {
                            format!("other{other_idx}")
                        };
                    }
                    return format!("arg{i}");
                }
                match_count += 1;
            }
        }

        // Check if it's a variant
        if self.variant_map.contains_key(name) {
            return self.qualify_variant(name);
        }

        binding_var_name(name, ord)
    }
}

fn is_self_type_str(s: &str) -> bool {
    s == "Self" || s == "&Self" || s == "~Self"
}

fn type_str_base_name(s: &str) -> &str {
    let s = s.strip_prefix('&').unwrap_or(s);
    let s = s.strip_prefix('~').unwrap_or(s);
    // Strip lifetime prefix like "'a "
    let s = if s.starts_with('\'') {
        s.find(' ').map(|i| &s[i+1..]).unwrap_or(s)
    } else {
        s
    };
    // Strip parameterized part
    if let Some(idx) = s.find('(') {
        &s[..idx]
    } else {
        s
    }
}

fn count_non_self_before_str(inputs: &[String], target_idx: usize) -> usize {
    let mut count = 0;
    for (i, t) in inputs.iter().enumerate() {
        if i >= target_idx { break; }
        if !(is_self_type_str(t) && i == 0) {
            count += 1;
        }
    }
    count
}

/// Generate parameter list for methods from DB-stored input type strings.
fn gen_method_param_list_from_db(inputs: &[String], with_other_names: bool) -> String {
    let mut parts = Vec::new();
    let mut other_idx = 0;
    for (i, t) in inputs.iter().enumerate() {
        if i == 0 && is_self_type_str(t) {
            match t.as_str() {
                "&Self" => parts.push("&self".to_string()),
                "~Self" => parts.push("&mut self".to_string()),
                "Self" => parts.push("self".to_string()),
                _ => parts.push(format!("arg{i}: {}", aski_type_to_rust(t))),
            }
        } else if with_other_names {
            let name = if other_idx == 0 {
                "other".to_string()
            } else {
                format!("other{other_idx}")
            };
            parts.push(format!("{}: &{}", name, aski_type_to_rust(t)));
            other_idx += 1;
        } else {
            parts.push(format!("arg{}: {}", i, aski_type_to_rust(t)));
        }
    }
    parts.join(", ")
}

/// Emit a Rust expression string from a DB expr node.
fn emit_expr_from_db(
    db: &DbInstance,
    expr_id: i64,
    ctx: &DbExprCtx,
) -> Result<String, String> {
    let (kind, value) = db::query_expr_by_id(db, expr_id)?
        .ok_or_else(|| format!("expr {} not found", expr_id))?;

    match kind.as_str() {
        "int_lit" => Ok(value.unwrap_or_else(|| "0".to_string())),
        "float_lit" => Ok(value.unwrap_or_else(|| "0.0".to_string())),
        "string_lit" => {
            let s = value.unwrap_or_default();
            Ok(format!("\"{s}\".to_string()"))
        }
        "const_ref" => {
            let name = value.unwrap_or_default();
            Ok(to_screaming_snake(&name))
        }
        "instance_ref" => {
            let val = value.unwrap_or_default();
            let (name, ord) = db::decode_name_ord(&val);
            Ok(ctx.resolve_instance_ref(name, ord))
        }
        "positional_ref" => {
            let n = value.unwrap_or_else(|| "0".to_string());
            Ok(format!("arg{n}"))
        }
        "return" => {
            let children = db::query_child_exprs(db, expr_id)?;
            if let Some((child_id, _, _, _)) = children.first() {
                emit_expr_from_db(db, *child_id, ctx)
            } else {
                Ok("()".to_string())
            }
        }
        "binop" => {
            let op = value.unwrap_or_default();
            let children = db::query_child_exprs(db, expr_id)?;
            if children.len() >= 2 {
                let left = emit_expr_from_db(db, children[0].0, ctx)?;
                let right = emit_expr_from_db(db, children[1].0, ctx)?;
                Ok(format!("{left} {op} {right}"))
            } else {
                Ok("todo!()".to_string())
            }
        }
        "group" => {
            let children = db::query_child_exprs(db, expr_id)?;
            if let Some((child_id, _, _, _)) = children.first() {
                let inner = emit_expr_from_db(db, *child_id, ctx)?;
                Ok(format!("({inner})"))
            } else {
                Ok("()".to_string())
            }
        }
        "inline_eval" => {
            let children = db::query_child_exprs(db, expr_id)?;
            if children.len() == 1 {
                emit_expr_from_db(db, children[0].0, ctx)
            } else if let Some(last) = children.last() {
                emit_expr_from_db(db, last.0, ctx)
            } else {
                Ok("()".to_string())
            }
        }
        "access" => {
            let field = value.unwrap_or_default();
            let children = db::query_child_exprs(db, expr_id)?;
            if let Some((child_id, _, _, _)) = children.first() {
                let base = emit_expr_from_db(db, *child_id, ctx)?;
                let f = to_snake_case(&field);
                if is_known_method(&f) {
                    Ok(format!("{base}.{f}()"))
                } else {
                    Ok(format!("{base}.{f}"))
                }
            } else {
                Ok("todo!()".to_string())
            }
        }
        "call" => {
            let name = value.unwrap_or_default();
            let children = db::query_child_exprs(db, expr_id)?;
            let snake = to_snake_case(&name);
            let arg_strs: Vec<String> = children.iter()
                .map(|(id, _, _, _)| emit_expr_from_db(db, *id, ctx))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("{}({})", snake, arg_strs.join(", ")))
        }
        "instantiation" => {
            let name = value.unwrap_or_default();
            let children = db::query_child_exprs(db, expr_id)?;
            let arg_strs: Vec<String> = children.iter()
                .map(|(id, _, _, _)| emit_expr_from_db(db, *id, ctx))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(format!("{}({})", name, arg_strs.join(", ")))
        }
        "match" => {
            emit_match_from_db(db, expr_id, ctx)
        }
        "stub" => Ok("todo!()".to_string()),
        _ => Ok("todo!()".to_string()),
    }
}

fn emit_match_from_db(
    db: &DbInstance,
    match_id: i64,
    ctx: &DbExprCtx,
) -> Result<String, String> {
    // Get target expressions (direct children of the match node that aren't arm bodies)
    let children = db::query_child_exprs(db, match_id)?;
    let arms = db::query_match_arms(db, match_id)?;

    // The targets are the first N children (where N = number of actual targets, before arm body exprs)
    // For single-target match, first child is the target
    // We need to figure out which children are targets vs arm body exprs
    // Targets have ordinals 0..target_count, arm bodies have ordinals target_count..
    // For now, assume single-target match (most common)

    if children.is_empty() {
        return Ok("todo!()".to_string());
    }

    // The first child is the target expression
    let target = emit_expr_from_db(db, children[0].0, ctx)?;

    let mut result = format!("match {target} {{\n");
    let arm_indent = "    ".repeat(ctx.indent + 1);

    for (_ordinal, patterns, body_expr_id) in &arms {
        if let Some(pat_str) = patterns.first() {
            let pat = emit_pattern_from_db(pat_str, ctx);
            let body = if let Some(bid) = body_expr_id {
                emit_expr_from_db(db, *bid, ctx)?
            } else {
                "todo!()".to_string()
            };
            result.push_str(&format!("{arm_indent}{pat} => {body},\n"));
        }
    }

    let indent = "    ".repeat(ctx.indent);
    result.push_str(&format!("{indent}}}"));
    Ok(result)
}

fn emit_pattern_from_db(pat_str: &str, ctx: &DbExprCtx) -> String {
    let parsed = db::parse_pattern_string(pat_str);
    emit_parsed_pattern(&parsed, ctx)
}

fn emit_parsed_pattern(pat: &db::ParsedPattern, ctx: &DbExprCtx) -> String {
    match pat {
        db::ParsedPattern::Variant(name, None) => ctx.qualify_variant(name),
        db::ParsedPattern::Variant(name, Some(inner)) => {
            format!("{}({})", ctx.qualify_variant(name), emit_parsed_pattern(inner, ctx))
        }
        db::ParsedPattern::Wildcard => "_".to_string(),
        db::ParsedPattern::BoolLit(b) => b.to_string(),
        db::ParsedPattern::IntLit(v) => v.to_string(),
        db::ParsedPattern::Binding(name, ord) => binding_var_name(name, *ord),
        db::ParsedPattern::Or(pats) => {
            let parts: Vec<String> = pats.iter().map(|p| emit_parsed_pattern(p, ctx)).collect();
            parts.join(" | ")
        }
        db::ParsedPattern::Destructure(fields) => {
            let fs: Vec<String> = fields.iter().map(|f| to_snake_case(f)).collect();
            format!("{{ {} }}", fs.join(", "))
        }
    }
}

// ═══════════════════════════════════════════════════════════════════
// DB-based partial generators (preserved from original)
// ═══════════════════════════════════════════════════════════════════

/// Generate Rust code for all domains in the database.
pub fn gen_domains(database: &DbInstance) -> Result<String, String> {
    gen_domains_with_config(database, &CodegenConfig::default())
}

/// Like `gen_domains` but with explicit codegen configuration.
pub fn gen_domains_with_config(database: &DbInstance, config: &CodegenConfig) -> Result<String, String> {
    let domains = db::query_nodes_by_kind(database, "domain")?;
    let mut output = String::new();

    for (_id, name) in &domains {
        let variants = db::query_domain_variants(database, name)?;
        output.push_str(config.enum_derives());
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
    gen_structs_with_config(database, &CodegenConfig::default())
}

/// Like `gen_structs` but with explicit codegen configuration.
pub fn gen_structs_with_config(database: &DbInstance, config: &CodegenConfig) -> Result<String, String> {
    let structs = db::query_nodes_by_kind(database, "struct")?;
    let mut output = String::new();

    for (_id, name) in &structs {
        let fields = db::query_struct_fields(database, name)?;
        output.push_str(config.struct_derives());
        output.push_str(&format!("pub struct {name} {{\n"));
        for (_ord, fname, ftype) in &fields {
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

// ═══════════════════════════════════════════════════════════════════
// Shared utilities
// ═══════════════════════════════════════════════════════════════════

/// Convert an aski type reference string to a Rust type string.
fn aski_type_to_rust(aski: &str) -> String {
    if let Some(idx) = aski.find('(') {
        let name = &aski[..idx];
        let params = &aski[idx + 1..aski.len() - 1];
        let rust_params: Vec<String> = params.split_whitespace().map(aski_type_to_rust).collect();
        return format!("{name}<{}>", rust_params.join(", "));
    }

    if let Some(rest) = aski.strip_prefix('&') {
        return format!("&{}", aski_type_to_rust(rest.trim()));
    }
    if let Some(rest) = aski.strip_prefix('~') {
        return format!("&mut {}", aski_type_to_rust(rest.trim()));
    }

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

/// Convert PascalCase to SCREAMING_SNAKE_CASE.
fn to_screaming_snake(s: &str) -> String {
    let mut result = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_uppercase() && i > 0 {
            result.push('_');
        }
        result.push(ch.to_uppercase().next().unwrap());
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
