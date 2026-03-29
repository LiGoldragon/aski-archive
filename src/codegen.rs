//! Rust code generation from aski.
//!
//! Primary path: source -> parse -> AST -> insert into CozoDB -> query CozoDB -> generate Rust
//!   - `generate_rust_from_db(db)` — queries all relations, emits compilable Rust
//!
//! Legacy:
//!   - `generate_rust_from_ast(items)` — walks AST directly (bypasses DB, kept for comparison)
//!   - `gen_domains/gen_structs/gen_function_stubs` — partial DB generators (stubs only)

use std::collections::HashMap;

use cozo::DbInstance;

use crate::ast::*;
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

// ═══════════════════════════════════════════════════════════════════
// AST-based full code generation
// ═══════════════════════════════════════════════════════════════════

/// Generate complete, compilable Rust source from parsed aski items.
/// DEPRECATED: use generate_rust_from_db() instead — this bypasses CozoDB.
pub fn generate_rust_from_ast(items: &[Spanned<Item>]) -> String {
    generate_rust_from_ast_with_config(items, &CodegenConfig::default())
}

/// Like `generate_rust_from_ast` but with explicit codegen configuration.
pub fn generate_rust_from_ast_with_config(items: &[Spanned<Item>], config: &CodegenConfig) -> String {
    let mut ctx = GlobalCtx::new(items);
    let mut out = String::new();
    for item in items {
        gen_item(&mut out, &item.node, &mut ctx, config);
    }
    out.push_str("fn main() {}\n");
    out
}

/// Global context — tracks domain variant names for qualified references.
struct GlobalCtx {
    /// Maps variant name -> domain name: "Fire" -> "Element"
    variant_to_domain: HashMap<String, String>,
}

impl GlobalCtx {
    fn new(items: &[Spanned<Item>]) -> Self {
        let mut variant_to_domain = HashMap::new();
        for item in items {
            if let Item::Domain(d) = &item.node {
                for v in &d.variants {
                    variant_to_domain.insert(v.name.clone(), d.name.clone());
                }
            }
        }
        // Add built-in bool variants
        variant_to_domain.insert("True".to_string(), "bool".to_string());
        variant_to_domain.insert("False".to_string(), "bool".to_string());
        Self { variant_to_domain }
    }

    /// Qualify a variant name with its domain: "Fire" -> "Element::Fire"
    fn qualify_variant(&self, name: &str) -> String {
        if let Some(domain) = self.variant_to_domain.get(name) {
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
}

fn gen_item(out: &mut String, item: &Item, gctx: &mut GlobalCtx, config: &CodegenConfig) {
    match item {
        Item::Domain(d) => gen_domain_item(out, d, config),
        Item::Struct(s) => gen_struct_item(out, s, config),
        Item::Const(c) => gen_const_item(out, c),
        Item::Function(f) => gen_function_item(out, f, gctx),
        Item::Trait(t) => gen_trait_item(out, t),
        Item::TraitImpl(ti) => gen_trait_impl_item(out, ti, gctx),
        Item::InherentImpl(ii) => gen_inherent_impl_item(out, ii, gctx),
        _ => {}
    }
}

fn gen_domain_item(out: &mut String, d: &DomainDecl, config: &CodegenConfig) {
    out.push_str(config.enum_derives());
    out.push_str(&format!("pub enum {} {{\n", d.name));
    for v in &d.variants {
        if let Some(w) = &v.wraps {
            out.push_str(&format!("    {}({}),\n", v.name, type_ref_to_rust(w)));
        } else {
            out.push_str(&format!("    {},\n", v.name));
        }
    }
    out.push_str("}\n\n");
}

fn gen_struct_item(out: &mut String, s: &StructDecl, config: &CodegenConfig) {
    out.push_str(config.struct_derives());
    out.push_str(&format!("pub struct {} {{\n", s.name));
    for f in &s.fields {
        let rust_type = type_ref_to_rust(&f.type_ref);
        let field_name = to_snake_case(&f.name);
        out.push_str(&format!("    pub {field_name}: {rust_type},\n"));
    }
    out.push_str("}\n\n");
}

fn gen_const_item(out: &mut String, c: &ConstDecl) {
    let rust_type = type_ref_to_rust(&c.type_ref);
    if let Some(Body::Block(exprs)) = &c.value {
        if let Some(expr) = exprs.first() {
            let ctx = ExprCtx::default();
            let val = emit_expr(&expr.node, &ctx);
            out.push_str(&format!(
                "pub const {}: {} = {};\n\n",
                to_screaming_snake(&c.name),
                rust_type,
                val
            ));
        }
    } else {
        out.push_str(&format!(
            "pub const {}: {} = todo!();\n\n",
            to_screaming_snake(&c.name),
            rust_type
        ));
    }
}

fn gen_function_item(out: &mut String, f: &FunctionDecl, gctx: &GlobalCtx) {
    let params = gen_param_list(&f.inputs);
    let ret = f
        .output
        .as_ref()
        .map(|r| format!(" -> {}", type_ref_to_rust(r)))
        .unwrap_or_default();
    let snake = to_snake_case(&f.name);

    out.push_str(&format!("pub fn {snake}({params}){ret} {{\n"));

    let ctx = ExprCtx::new(&f.inputs, None, 1, gctx);
    gen_body(out, &f.body, &ctx);
    out.push_str("}\n\n");
}

fn gen_trait_item(out: &mut String, t: &TraitDecl) {
    out.push_str(&format!("pub trait {} {{\n", t.name));
    for method in &t.methods {
        let params = gen_method_param_list(&method.inputs, false);
        let ret = method
            .output
            .as_ref()
            .map(|r| format!(" -> {}", type_ref_to_rust(r)))
            .unwrap_or_default();
        out.push_str(&format!(
            "    fn {}({params}){ret};\n",
            to_snake_case(&method.name)
        ));
    }
    out.push_str("}\n\n");
}

fn gen_trait_impl_item(out: &mut String, ti: &TraitImplDecl, gctx: &GlobalCtx) {
    for type_impl in &ti.impls {
        let type_name = match &type_impl.target {
            ImplTarget::Concrete(n) => n.clone(),
            ImplTarget::Blanket { param, .. } => param.clone(),
        };
        out.push_str(&format!("impl {} for {} {{\n", ti.trait_name, type_name));
        for method in &type_impl.methods {
            gen_method_in_impl(out, method, &type_name, 1, false, gctx);
        }
        out.push_str("}\n\n");
    }
}

fn gen_inherent_impl_item(out: &mut String, ii: &InherentImplDecl, gctx: &GlobalCtx) {
    out.push_str(&format!("impl {} {{\n", ii.type_name));
    for method in &ii.methods {
        gen_method_in_impl(out, method, &ii.type_name, 1, true, gctx);
    }
    out.push_str("}\n\n");
}

fn gen_method_in_impl(
    out: &mut String,
    method: &MethodDef,
    self_type: &str,
    base_indent: usize,
    is_inherent: bool,
    gctx: &GlobalCtx,
) {
    let indent = "    ".repeat(base_indent);
    let params = gen_method_param_list(&method.inputs, true);
    let ret = method
        .output
        .as_ref()
        .map(|r| format!(" -> {}", type_ref_to_rust(r)))
        .unwrap_or_default();
    let snake = to_snake_case(&method.name);

    let vis = if is_inherent { "pub " } else { "" };
    out.push_str(&format!("{indent}{vis}fn {snake}({params}){ret} {{\n"));

    let ctx = ExprCtx::new(&method.inputs, Some(self_type), base_indent + 1, gctx);
    gen_body(out, &method.body, &ctx);
    out.push_str(&format!("{indent}}}\n"));
}

/// Generate parameter list for a free function.
fn gen_param_list(inputs: &[TypeRef]) -> String {
    let params: Vec<String> = inputs
        .iter()
        .enumerate()
        .map(|(i, t)| format!("arg{i}: {}", type_ref_to_rust(t)))
        .collect();
    params.join(", ")
}

/// Generate parameter list for a method.
fn gen_method_param_list(inputs: &[TypeRef], with_other_names: bool) -> String {
    let mut parts = Vec::new();
    let mut other_idx = 0;
    for (i, t) in inputs.iter().enumerate() {
        match t {
            TypeRef::Borrow(_, inner)
                if matches!(inner.as_ref(), TypeRef::SelfType) && i == 0 =>
            {
                parts.push("&self".to_string());
            }
            TypeRef::MutBorrow(_, inner)
                if matches!(inner.as_ref(), TypeRef::SelfType) && i == 0 =>
            {
                parts.push("&mut self".to_string());
            }
            TypeRef::SelfType if i == 0 => {
                parts.push("self".to_string());
            }
            _ => {
                if with_other_names {
                    let name = if other_idx == 0 {
                        "other".to_string()
                    } else {
                        format!("other{other_idx}")
                    };
                    parts.push(format!("{}: &{}", name, type_ref_to_rust(t)));
                    other_idx += 1;
                } else {
                    parts.push(format!("arg{}: {}", i, type_ref_to_rust(t)));
                }
            }
        }
    }
    parts.join(", ")
}

/// Expression context — carries info needed during code generation.
struct ExprCtx<'a> {
    inputs: &'a [TypeRef],
    self_type: Option<&'a str>,
    indent: usize,
    gctx: &'a GlobalCtx,
    /// Tracks bindings created in this scope: (type_name, ordinal) -> var_name
    /// Also tracks which input parameter indices have been "claimed" by type+ordinal.
    bindings: Vec<(String, Option<u32>)>,
}

impl<'a> ExprCtx<'a> {
    fn new(
        inputs: &'a [TypeRef],
        self_type: Option<&'a str>,
        indent: usize,
        gctx: &'a GlobalCtx,
    ) -> Self {
        Self {
            inputs,
            self_type,
            indent,
            gctx,
            bindings: Vec::new(),
        }
    }

    /// Record a binding and return the variable name.
    fn add_binding(&mut self, type_name: &str, ord: Option<u32>) -> String {
        self.bindings.push((type_name.to_string(), ord));
        binding_var_name(type_name, ord)
    }

    /// Check if a (type_name, ordinal) has been bound as a local variable.
    fn has_binding(&self, type_name: &str, ord: Option<u32>) -> bool {
        self.bindings
            .iter()
            .any(|(n, o)| n == type_name && *o == ord)
    }

    /// Resolve an instance reference: check bindings first, then inputs.
    fn resolve_instance_ref(&self, name: &str, ord: Option<u32>) -> String {
        if name == "Self" {
            return "self".to_string();
        }

        // Check if this is a bound local variable
        if self.has_binding(name, ord) {
            return binding_var_name(name, ord);
        }

        // Check input parameters — match by type name with ordinal disambiguation
        let has_self = self.inputs.first().map_or(false, |t| {
            matches!(
                t,
                TypeRef::SelfType
                    | TypeRef::Borrow(_, _)
                    | TypeRef::MutBorrow(_, _)
            ) && is_self_type(t)
        });

        // Count how many inputs match this type name
        let effective_ord = ord.unwrap_or(0) as usize;
        let mut match_count = 0;
        for (i, input) in self.inputs.iter().enumerate() {
            if is_self_type(input) && i == 0 {
                continue;
            }
            let input_name = type_ref_base_name(input);
            if input_name == name {
                if match_count == effective_ord {
                    // For methods, non-self params become "other"
                    if self.self_type.is_some() && has_self {
                        let other_idx = count_non_self_before(self.inputs, i);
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

        // Not found as binding or input — might be a variant reference
        if self.gctx.variant_to_domain.contains_key(name) {
            return self.gctx.qualify_variant(name);
        }

        // Fallback: treat as a variable
        binding_var_name(name, ord)
    }
}

impl<'a> Default for ExprCtx<'a> {
    fn default() -> Self {
        static EMPTY_GCTX: std::sync::LazyLock<GlobalCtx> = std::sync::LazyLock::new(|| {
            GlobalCtx {
                variant_to_domain: HashMap::new(),
            }
        });
        Self {
            inputs: &[],
            self_type: None,
            indent: 1,
            gctx: &EMPTY_GCTX,
            bindings: Vec::new(),
        }
    }
}

fn is_self_type(t: &TypeRef) -> bool {
    match t {
        TypeRef::SelfType => true,
        TypeRef::Borrow(_, inner) => matches!(inner.as_ref(), TypeRef::SelfType),
        TypeRef::MutBorrow(_, inner) => matches!(inner.as_ref(), TypeRef::SelfType),
        _ => false,
    }
}

fn count_non_self_before(inputs: &[TypeRef], target_idx: usize) -> usize {
    let mut count = 0;
    for (i, t) in inputs.iter().enumerate() {
        if i >= target_idx {
            break;
        }
        if !(is_self_type(t) && i == 0) {
            count += 1;
        }
    }
    count
}

fn gen_body(out: &mut String, body: &Body, ctx: &ExprCtx) {
    match body {
        Body::Stub => {
            let indent = "    ".repeat(ctx.indent);
            out.push_str(&format!("{indent}todo!()\n"));
        }
        Body::Block(stmts) => {
            // We need a mutable context to track bindings
            let mut ctx = ExprCtx::new(ctx.inputs, ctx.self_type, ctx.indent, ctx.gctx);
            let indent = "    ".repeat(ctx.indent);
            for (i, stmt) in stmts.iter().enumerate() {
                let is_last = i == stmts.len() - 1;
                gen_statement(out, &stmt.node, &mut ctx, &indent, is_last);
            }
        }
    }
}

fn gen_statement(
    out: &mut String,
    expr: &Expr,
    ctx: &mut ExprCtx,
    indent: &str,
    is_last: bool,
) {
    match expr {
        Expr::Binding(type_name, ord, value) => {
            let val = emit_expr(&value.node, ctx);
            let var_name = ctx.add_binding(type_name, *ord);
            out.push_str(&format!("{indent}let {var_name} = {val};\n"));
        }
        Expr::Return(inner) => {
            // Strip unnecessary Group wrapper for cleaner output
            let actual = match &inner.node {
                Expr::Group(g) => &g.node,
                other => other,
            };
            let val = emit_expr(actual, ctx);
            if is_last {
                out.push_str(&format!("{indent}{val}\n"));
            } else {
                out.push_str(&format!("{indent}return {val};\n"));
            }
        }
        _ => {
            let val = emit_expr(expr, ctx);
            if is_last {
                out.push_str(&format!("{indent}{val}\n"));
            } else {
                out.push_str(&format!("{indent}{val};\n"));
            }
        }
    }
}

/// Emit a Rust expression string from an aski Expr.
fn emit_expr(expr: &Expr, ctx: &ExprCtx) -> String {
    match expr {
        Expr::IntLit(v) => v.to_string(),
        Expr::FloatLit(v) => format_float(*v),
        Expr::StringLit(s) => format!("\"{s}\".to_string()"),
        Expr::ConstRef(name) => const_name_to_rust(name),
        Expr::InstanceRef(name, ord) => ctx.resolve_instance_ref(name, *ord),
        Expr::PositionalRef(n) => format!("arg{n}"),
        Expr::Return(inner) => emit_expr(&inner.node, ctx),
        Expr::BinOp(left, op, right) => {
            let l = emit_expr(&left.node, ctx);
            let r = emit_expr(&right.node, ctx);
            let op_str = match op {
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Rem => "%",
                BinOp::Eq => "==",
                BinOp::Neq => "!=",
                BinOp::Lt => "<",
                BinOp::Gt => ">",
                BinOp::Lte => "<=",
                BinOp::Gte => ">=",
                BinOp::And => "&&",
                BinOp::Or => "||",
            };
            format!("{l} {op_str} {r}")
        }
        Expr::Group(inner) => {
            let e = emit_expr(&inner.node, ctx);
            format!("({e})")
        }
        Expr::InlineEval(exprs) => {
            if exprs.len() == 1 {
                emit_expr(&exprs[0].node, ctx)
            } else if let Some(last) = exprs.last() {
                emit_expr(&last.node, ctx)
            } else {
                "()".to_string()
            }
        }
        Expr::Access(base, field) => {
            let b = emit_expr(&base.node, ctx);
            let f = to_snake_case(field);
            if is_known_method(&f) {
                format!("{b}.{f}()")
            } else {
                format!("{b}.{f}")
            }
        }
        Expr::MatchExpr(data) => emit_match_expr(data, ctx),
        Expr::Stub => "todo!()".to_string(),
        Expr::Call(name, args) => {
            let snake = to_snake_case(name);
            let arg_strs: Vec<String> =
                args.iter().map(|a| emit_expr(&a.node, ctx)).collect();
            format!("{}({})", snake, arg_strs.join(", "))
        }
        Expr::Instantiation(name, args) => {
            let arg_strs: Vec<String> =
                args.iter().map(|a| emit_expr(&a.node, ctx)).collect();
            format!("{}({})", name, arg_strs.join(", "))
        }
        _ => "todo!()".to_string(),
    }
}

fn emit_match_expr(data: &MatchExprData, ctx: &ExprCtx) -> String {
    if data.targets.len() == 1 {
        let target = emit_expr(&data.targets[0].node, ctx);

        let mut result = format!("match {target} {{\n");
        for arm in &data.arms {
            if let Some(pat) = arm.patterns.first() {
                let pat_str = emit_pattern(pat, ctx);
                let body_str = if arm.body.len() == 1 {
                    emit_expr(&arm.body[0].node, ctx)
                } else {
                    "todo!()".to_string()
                };
                let indent = "    ".repeat(ctx.indent + 1);
                result.push_str(&format!("{indent}{pat_str} => {body_str},\n"));
            }
        }
        let indent = "    ".repeat(ctx.indent);
        result.push_str(&format!("{indent}}}"));
        result
    } else {
        "todo!()".to_string()
    }
}

fn emit_pattern(pat: &Pattern, ctx: &ExprCtx) -> String {
    match pat {
        Pattern::Variant(name, None) => ctx.gctx.qualify_variant(name),
        Pattern::Variant(name, Some(inner)) => {
            format!(
                "{}({})",
                ctx.gctx.qualify_variant(name),
                emit_pattern(inner, ctx)
            )
        }
        Pattern::Wildcard => "_".to_string(),
        Pattern::BoolLit(b) => b.to_string(),
        Pattern::IntLit(v) => v.to_string(),
        Pattern::Binding(name, ord) => binding_var_name(name, *ord),
        Pattern::Or(pats) => {
            let parts: Vec<String> = pats.iter().map(|p| emit_pattern(p, ctx)).collect();
            parts.join(" | ")
        }
        Pattern::Destructure(fields) => {
            let fs: Vec<String> = fields.iter().map(|f| to_snake_case(f)).collect();
            format!("{{ {} }}", fs.join(", "))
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

/// Get base name of a TypeRef.
fn type_ref_base_name(tr: &TypeRef) -> &str {
    match tr {
        TypeRef::Named(n) => n,
        TypeRef::Parameterized(n, _) => n,
        TypeRef::Borrow(_, inner) => type_ref_base_name(inner),
        TypeRef::MutBorrow(_, inner) => type_ref_base_name(inner),
        TypeRef::SelfType => "Self",
        TypeRef::Closure(_, _) => "<closure>",
    }
}

fn const_name_to_rust(name: &str) -> String {
    to_screaming_snake(name)
}

fn is_known_method(name: &str) -> bool {
    matches!(
        name,
        "sqrt" | "abs" | "len" | "clone" | "to_string" | "is_empty" | "unwrap"
    )
}

fn format_float(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('.') {
        s
    } else {
        format!("{s}.0")
    }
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

/// Convert a TypeRef AST node to a Rust type string.
pub fn type_ref_to_rust(tr: &TypeRef) -> String {
    match tr {
        TypeRef::Named(n) => aski_type_to_rust(n),
        TypeRef::Parameterized(n, params) => {
            let ps: Vec<String> = params.iter().map(type_ref_to_rust).collect();
            format!("{}<{}>", n, ps.join(", "))
        }
        TypeRef::Borrow(lt, inner) => {
            let lt_str = lt.as_ref().map(|l| format!("'{l} ")).unwrap_or_default();
            format!("&{}{}", lt_str, type_ref_to_rust(inner))
        }
        TypeRef::MutBorrow(lt, inner) => {
            let lt_str = lt.as_ref().map(|l| format!("'{l} ")).unwrap_or_default();
            format!("&mut {}{}", lt_str, type_ref_to_rust(inner))
        }
        TypeRef::SelfType => "Self".to_string(),
        TypeRef::Closure(inputs, output) => {
            let is: Vec<String> = inputs.iter().map(type_ref_to_rust).collect();
            format!("Fn({}) -> {}", is.join(", "), type_ref_to_rust(output))
        }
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
