use cozo::{DbInstance, NamedRows, ScriptMutability};
use serde_json::json;

use crate::ast::*;

/// Run a mutable CozoDB script (schema creation, puts).
fn run_mut(db: &DbInstance, script: &str) -> Result<NamedRows, String> {
    db.run_script(script, Default::default(), ScriptMutability::Mutable)
        .map_err(|e| e.to_string())
}

/// Run an immutable CozoDB query.
fn run_query(db: &DbInstance, script: &str) -> Result<NamedRows, String> {
    db.run_script(script, Default::default(), ScriptMutability::Immutable)
        .map_err(|e| e.to_string())
}

/// Initialize a CozoDB instance with the aski AST schema.
pub fn create_db() -> Result<DbInstance, String> {
    let db = DbInstance::new("mem", "", "").map_err(|e| e.to_string())?;
    init_schema(&db)?;
    Ok(db)
}

/// Create all relations in the database.
pub fn init_schema(db: &DbInstance) -> Result<(), String> {
    let schema_commands = vec![
        // Every node in the AST
        r#":create node {
            id: Int =>
            kind: String,
            name: String,
            parent: Int?,
            span_start: Int,
            span_end: Int
        }"#,
        // Domain variants
        r#":create variant {
            domain_id: Int, ordinal: Int =>
            name: String,
            wraps: String?
        }"#,
        // Struct fields (sub-types)
        r#":create field {
            struct_id: Int, ordinal: Int =>
            name: String,
            type_ref: String
        }"#,
        // Function/method signatures
        r#":create signature {
            node_id: Int =>
            inputs: [String],
            output: String?,
            is_method: Bool,
            receiver: String?
        }"#,
        // Generic parameters
        r#":create generic_param {
            node_id: Int, ordinal: Int =>
            name: String,
            bounds: [String],
            is_lifetime: Bool
        }"#,
        // Trait implementations
        r#":create trait_impl {
            trait_name: String, type_name: String =>
            impl_node_id: Int
        }"#,
        // Module exports
        r#":create export {
            module_id: Int, name: String =>
        }"#,
        // Composition matrices
        r#":create composition {
            domain_id: Int =>
            factors: [String],
            matrix: [[String]]
        }"#,
        // Type aliases
        r#":create alias {
            name: String =>
            target: String,
            node_id: Int
        }"#,
        // Constants
        r#":create constant {
            node_id: Int =>
            name: String,
            type_ref: String,
            has_value: Bool
        }"#,
        // Contracts (pre/post conditions)
        r#":create contract {
            node_id: Int, ordinal: Int =>
            kind: String
        }"#,
        // Supertraits
        r#":create supertrait {
            trait_id: Int, supertrait_name: String =>
        }"#,
        // Expression tree (simplified for MVP)
        r#":create expr {
            id: Int =>
            parent_id: Int?,
            kind: String,
            ordinal: Int,
            value: String?
        }"#,
        // Match expression arms (body_expr_id points to root of arm body)
        r#":create match_arm {
            match_id: Int, ordinal: Int =>
            patterns: [String],
            body_expr_id: Int?
        }"#,
    ];

    for cmd in schema_commands {
        run_mut(db, cmd).map_err(|e| format!("schema error: {e}"))?;
    }

    Ok(())
}

/// Counter for generating unique node IDs.
pub struct IdGen {
    next: i64,
}

impl IdGen {
    pub fn new() -> Self {
        Self { next: 1 }
    }

    pub fn next(&mut self) -> i64 {
        let id = self.next;
        self.next += 1;
        id
    }
}

impl Default for IdGen {
    fn default() -> Self {
        Self::new()
    }
}

/// Format a TypeRef as a string for storage.
pub fn type_ref_to_string(tr: &TypeRef) -> String {
    match tr {
        TypeRef::Named(n) => n.clone(),
        TypeRef::Parameterized(n, params) => {
            let ps: Vec<String> = params.iter().map(type_ref_to_string).collect();
            format!("{}({})", n, ps.join(" "))
        }
        TypeRef::Borrow(lt, inner) => {
            if let Some(l) = lt {
                format!("&'{} {}", l, type_ref_to_string(inner))
            } else {
                format!("&{}", type_ref_to_string(inner))
            }
        }
        TypeRef::MutBorrow(lt, inner) => {
            if let Some(l) = lt {
                format!("~'{} {}", l, type_ref_to_string(inner))
            } else {
                format!("~{}", type_ref_to_string(inner))
            }
        }
        TypeRef::SelfType => "Self".to_string(),
        TypeRef::Closure(inputs, output) => {
            let is: Vec<String> = inputs.iter().map(type_ref_to_string).collect();
            format!("[{} | {}]", is.join(" "), type_ref_to_string(output))
        }
    }
}

/// Insert a parsed AST into the database.
pub fn insert_ast(
    db: &DbInstance,
    items: &[Spanned<Item>],
) -> Result<(), String> {
    let mut ids = IdGen::new();
    for item in items {
        insert_item(db, &mut ids, &item.node, None)?;
    }
    Ok(())
}

fn insert_item(
    db: &DbInstance,
    ids: &mut IdGen,
    item: &Item,
    parent: Option<i64>,
) -> Result<i64, String> {
    match item {
        Item::Domain(d) => insert_domain(db, ids, d, parent),
        Item::Struct(s) => insert_struct(db, ids, s, parent),
        Item::Trait(t) => insert_trait(db, ids, t, parent),
        Item::TraitImpl(ti) => insert_trait_impl(db, ids, ti, parent),
        Item::InherentImpl(ii) => insert_inherent_impl(db, ids, ii, parent),
        Item::Function(f) => insert_function(db, ids, f, parent),
        Item::Const(c) => insert_const(db, ids, c, parent),
        Item::Alias(a) => insert_alias(db, ids, a, parent),
        Item::Refinement(r) => insert_refinement(db, ids, r, parent),
        Item::Module(m) => insert_module(db, ids, m, parent),
        Item::Composition(c) => insert_composition(db, ids, c, parent),
    }
}

fn insert_node(
    db: &DbInstance,
    id: i64,
    kind: &str,
    name: &str,
    parent: Option<i64>,
    span: &Span,
) -> Result<(), String> {
    let parent_val = parent.map(|p| json!(p)).unwrap_or(json!(null));
    let script = format!(
        "?[id, kind, name, parent, span_start, span_end] <- [[{}, '{}', '{}', {}, {}, {}]]\n:put node {{id => kind, name, parent, span_start, span_end}}",
        id,
        kind.replace('\'', "\\'"),
        name.replace('\'', "\\'"),
        parent_val,
        span.start,
        span.end
    );
    run_mut(db, &script).map_err(|e| format!("insert node: {e}"))?;
    Ok(())
}

fn insert_domain(
    db: &DbInstance,
    ids: &mut IdGen,
    domain: &DomainDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "domain", &domain.name, parent, &domain.span)?;

    for (ordinal, variant) in domain.variants.iter().enumerate() {
        let wraps = variant.wraps.as_ref().map(type_ref_to_string);
        let wraps_val = wraps
            .as_ref()
            .map(|w| format!("'{}'", w.replace('\'', "\\'")))
            .unwrap_or_else(|| "null".to_string());
        let script = format!(
            "?[domain_id, ordinal, name, wraps] <- [[{}, {}, '{}', {}]]\n:put variant {{domain_id, ordinal => name, wraps}}",
            id, ordinal, variant.name.replace('\'', "\\'"), wraps_val
        );
        run_mut(db, &script).map_err(|e| format!("insert variant: {e}"))?;
    }

    Ok(id)
}

fn insert_struct(
    db: &DbInstance,
    ids: &mut IdGen,
    s: &StructDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "struct", &s.name, parent, &s.span)?;

    for (ordinal, field) in s.fields.iter().enumerate() {
        let tr = type_ref_to_string(&field.type_ref);
        let script = format!(
            "?[struct_id, ordinal, name, type_ref] <- [[{}, {}, '{}', '{}']]\n:put field {{struct_id, ordinal => name, type_ref}}",
            id, ordinal, field.name.replace('\'', "\\'"), tr.replace('\'', "\\'")
        );
        run_mut(db, &script)
            .map_err(|e| format!("insert field: {e}"))?;
    }

    for c in &s.consts {
        insert_const(db, ids, c, Some(id))?;
    }

    Ok(id)
}

fn insert_trait(
    db: &DbInstance,
    ids: &mut IdGen,
    t: &TraitDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "trait", &t.name, parent, &t.span)?;

    // Supertraits
    for st in &t.supertraits {
        let script = format!(
            "?[trait_id, supertrait_name] <- [[{}, '{}']]\n:put supertrait {{trait_id, supertrait_name}}",
            id, st.replace('\'', "\\'")
        );
        run_mut(db, &script)
            .map_err(|e| format!("insert supertrait: {e}"))?;
    }

    // Methods
    for method in &t.methods {
        insert_method_sig(db, ids, method, id)?;
    }

    // Generic params
    for (ordinal, gp) in t.generic_params.iter().enumerate() {
        insert_generic_param(db, id, ordinal, gp)?;
    }

    Ok(id)
}

fn insert_method_sig(
    db: &DbInstance,
    ids: &mut IdGen,
    method: &MethodSig,
    parent_id: i64,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "method", &method.name, Some(parent_id), &method.span)?;

    let inputs: Vec<String> = method.inputs.iter().map(type_ref_to_string).collect();
    let output = method.output.as_ref().map(type_ref_to_string);

    // Detect receiver
    let receiver = method.inputs.first().and_then(|i| match i {
        TypeRef::SelfType => Some("Self"),
        TypeRef::Borrow(_, inner) if matches!(inner.as_ref(), TypeRef::SelfType) => Some("&Self"),
        TypeRef::MutBorrow(_, inner) if matches!(inner.as_ref(), TypeRef::SelfType) => {
            Some("~Self")
        }
        _ => None,
    });

    let inputs_json = serde_json::to_string(&inputs).unwrap();
    let output_val = output
        .as_ref()
        .map(|o| format!("'{}'", o.replace('\'', "\\'")))
        .unwrap_or_else(|| "null".to_string());
    let receiver_val = receiver
        .map(|r| format!("'{r}'"))
        .unwrap_or_else(|| "null".to_string());

    let script = format!(
        "?[node_id, inputs, output, is_method, receiver] <- [[{}, {}, {}, true, {}]]\n:put signature {{node_id => inputs, output, is_method, receiver}}",
        id, inputs_json, output_val, receiver_val
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert signature: {e}"))?;

    Ok(id)
}

fn insert_trait_impl(
    db: &DbInstance,
    ids: &mut IdGen,
    ti: &TraitImplDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "impl", &ti.trait_name, parent, &ti.span)?;

    for type_impl in &ti.impls {
        let type_name = match &type_impl.target {
            ImplTarget::Concrete(n) => n.clone(),
            ImplTarget::Blanket { param, .. } => format!("{{{param}}}"),
        };

        let impl_id = ids.next();
        insert_node(db, impl_id, "impl_body", &type_name, Some(id), &type_impl.span)?;

        let script = format!(
            "?[trait_name, type_name, impl_node_id] <- [['{}', '{}', {}]]\n:put trait_impl {{trait_name, type_name => impl_node_id}}",
            ti.trait_name.replace('\'', "\\'"),
            type_name.replace('\'', "\\'"),
            impl_id
        );
        run_mut(db, &script)
            .map_err(|e| format!("insert trait_impl: {e}"))?;

        for method in &type_impl.methods {
            insert_method_def(db, ids, method, impl_id)?;
        }
    }

    Ok(id)
}

fn insert_method_def(
    db: &DbInstance,
    ids: &mut IdGen,
    method: &MethodDef,
    parent_id: i64,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "method", &method.name, Some(parent_id), &method.span)?;

    let inputs: Vec<String> = method.inputs.iter().map(type_ref_to_string).collect();
    let output = method.output.as_ref().map(type_ref_to_string);

    let receiver = method.inputs.first().and_then(|i| match i {
        TypeRef::SelfType => Some("Self"),
        TypeRef::Borrow(_, inner) if matches!(inner.as_ref(), TypeRef::SelfType) => Some("&Self"),
        TypeRef::MutBorrow(_, inner) if matches!(inner.as_ref(), TypeRef::SelfType) => {
            Some("~Self")
        }
        _ => None,
    });

    let inputs_json = serde_json::to_string(&inputs).unwrap();
    let output_val = output
        .as_ref()
        .map(|o| format!("'{}'", o.replace('\'', "\\'")))
        .unwrap_or_else(|| "null".to_string());
    let receiver_val = receiver
        .map(|r| format!("'{r}'"))
        .unwrap_or_else(|| "null".to_string());

    let script = format!(
        "?[node_id, inputs, output, is_method, receiver] <- [[{}, {}, {}, true, {}]]\n:put signature {{node_id => inputs, output, is_method, receiver}}",
        id, inputs_json, output_val, receiver_val
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert method sig: {e}"))?;

    // Insert body expressions
    insert_body(db, ids, &method.body, id)?;

    Ok(id)
}

fn insert_inherent_impl(
    db: &DbInstance,
    ids: &mut IdGen,
    ii: &InherentImplDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "inherent_impl", &ii.type_name, parent, &ii.span)?;

    for method in &ii.methods {
        insert_method_def(db, ids, method, id)?;
    }

    Ok(id)
}

fn insert_function(
    db: &DbInstance,
    ids: &mut IdGen,
    f: &FunctionDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "function", &f.name, parent, &f.span)?;

    let inputs: Vec<String> = f.inputs.iter().map(type_ref_to_string).collect();
    let output = f.output.as_ref().map(type_ref_to_string);

    let inputs_json = serde_json::to_string(&inputs).unwrap();
    let output_val = output
        .as_ref()
        .map(|o| format!("'{}'", o.replace('\'', "\\'")))
        .unwrap_or_else(|| "null".to_string());

    let script = format!(
        "?[node_id, inputs, output, is_method, receiver] <- [[{}, {}, {}, false, null]]\n:put signature {{node_id => inputs, output, is_method, receiver}}",
        id, inputs_json, output_val
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert function sig: {e}"))?;

    for (ordinal, gp) in f.generic_params.iter().enumerate() {
        insert_generic_param(db, id, ordinal, gp)?;
    }

    // Insert body expressions
    insert_body(db, ids, &f.body, id)?;

    Ok(id)
}

fn insert_const(
    db: &DbInstance,
    ids: &mut IdGen,
    c: &ConstDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "const", &c.name, parent, &c.span)?;

    let tr = type_ref_to_string(&c.type_ref);
    let has_value = c.value.is_some();

    let script = format!(
        "?[node_id, name, type_ref, has_value] <- [[{}, '{}', '{}', {}]]\n:put constant {{node_id => name, type_ref, has_value}}",
        id,
        c.name.replace('\'', "\\'"),
        tr.replace('\'', "\\'"),
        has_value
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert constant: {e}"))?;

    // Insert value body if present
    if let Some(body) = &c.value {
        insert_body(db, ids, body, id)?;
    }

    Ok(id)
}

fn insert_alias(
    db: &DbInstance,
    ids: &mut IdGen,
    a: &AliasDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "alias", &a.name, parent, &a.span)?;

    let target = type_ref_to_string(&a.target);
    let script = format!(
        "?[name, target, node_id] <- [['{}', '{}', {}]]\n:put alias {{name => target, node_id}}",
        a.name.replace('\'', "\\'"),
        target.replace('\'', "\\'"),
        id
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert alias: {e}"))?;

    Ok(id)
}

fn insert_refinement(
    db: &DbInstance,
    ids: &mut IdGen,
    r: &RefinementDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "refinement", &r.name, parent, &r.span)?;

    // Store as alias + contracts
    let target = type_ref_to_string(&r.base_type);
    let script = format!(
        "?[name, target, node_id] <- [['{}', '{}', {}]]\n:put alias {{name => target, node_id}}",
        r.name.replace('\'', "\\'"),
        target.replace('\'', "\\'"),
        id
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert refinement alias: {e}"))?;

    for (ordinal, contract) in r.contracts.iter().enumerate() {
        let kind = match contract.kind {
            ContractKind::Requires => "requires",
            ContractKind::Ensures => "ensures",
        };
        let script = format!(
            "?[node_id, ordinal, kind] <- [[{}, {}, '{}']]\n:put contract {{node_id, ordinal => kind}}",
            id, ordinal, kind
        );
        run_mut(db, &script)
            .map_err(|e| format!("insert contract: {e}"))?;
    }

    Ok(id)
}

fn insert_module(
    db: &DbInstance,
    ids: &mut IdGen,
    m: &ModuleDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "module", &m.name, parent, &m.span)?;

    for export_name in &m.exports {
        let script = format!(
            "?[module_id, name] <- [[{}, '{}']]\n:put export {{module_id, name}}",
            id,
            export_name.replace('\'', "\\'")
        );
        run_mut(db, &script)
            .map_err(|e| format!("insert export: {e}"))?;
    }

    for item in &m.items {
        insert_item(db, ids, &item.node, Some(id))?;
    }

    Ok(id)
}

fn insert_composition(
    db: &DbInstance,
    ids: &mut IdGen,
    c: &CompositionDecl,
    parent: Option<i64>,
) -> Result<i64, String> {
    let id = ids.next();
    insert_node(db, id, "composition", &c.name, parent, &c.span)?;

    let factors: Vec<String> = c.factors.iter().map(|f| f.domain.clone()).collect();
    let factors_json = serde_json::to_string(&factors).unwrap();
    let matrix_json = serde_json::to_string(&c.matrix).unwrap();

    let script = format!(
        "?[domain_id, factors, matrix] <- [[{}, {}, {}]]\n:put composition {{domain_id => factors, matrix}}",
        id, factors_json, matrix_json
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert composition: {e}"))?;

    Ok(id)
}

fn insert_generic_param(
    db: &DbInstance,
    node_id: i64,
    ordinal: usize,
    gp: &GenericParam,
) -> Result<(), String> {
    let bounds_json = serde_json::to_string(&gp.bounds).unwrap();
    let script = format!(
        "?[node_id, ordinal, name, bounds, is_lifetime] <- [[{}, {}, '{}', {}, {}]]\n:put generic_param {{node_id, ordinal => name, bounds, is_lifetime}}",
        node_id,
        ordinal,
        gp.name.replace('\'', "\\'"),
        bounds_json,
        gp.is_lifetime
    );
    run_mut(db, &script)
        .map_err(|e| format!("insert generic_param: {e}"))?;
    Ok(())
}

/// Insert a function/method body into the expr relation.
/// `owner_id` is the node_id of the function or method that owns this body.
fn insert_body(
    db: &DbInstance,
    ids: &mut IdGen,
    body: &Body,
    owner_id: i64,
) -> Result<(), String> {
    match body {
        Body::Stub => {
            let id = ids.next();
            let script = format!(
                "?[id, parent_id, kind, ordinal, value] <- [[{}, {}, 'stub', 0, null]]\n:put expr {{id => parent_id, kind, ordinal, value}}",
                id, owner_id
            );
            run_mut(db, &script).map_err(|e| format!("insert stub expr: {e}"))?;
        }
        Body::Block(stmts) => {
            for (ordinal, stmt) in stmts.iter().enumerate() {
                insert_expr(db, ids, &stmt.node, owner_id, ordinal as i64)?;
            }
        }
    }
    Ok(())
}

/// Insert an expression into the expr relation. Returns the assigned expr id.
fn insert_expr(
    db: &DbInstance,
    ids: &mut IdGen,
    expr: &Expr,
    parent_id: i64,
    ordinal: i64,
) -> Result<i64, String> {
    let id = ids.next();

    match expr {
        Expr::IntLit(v) => {
            put_expr(db, id, parent_id, "int_lit", ordinal, Some(&v.to_string()))?;
        }
        Expr::FloatLit(v) => {
            put_expr(db, id, parent_id, "float_lit", ordinal, Some(&format_float_for_db(*v)))?;
        }
        Expr::StringLit(s) => {
            put_expr(db, id, parent_id, "string_lit", ordinal, Some(s))?;
        }
        Expr::ConstRef(name) => {
            put_expr(db, id, parent_id, "const_ref", ordinal, Some(name))?;
        }
        Expr::InstanceRef(name, ord) => {
            let val = encode_name_ord(name, *ord);
            put_expr(db, id, parent_id, "instance_ref", ordinal, Some(&val))?;
        }
        Expr::PositionalRef(n) => {
            put_expr(db, id, parent_id, "positional_ref", ordinal, Some(&n.to_string()))?;
        }
        Expr::Return(inner) => {
            put_expr(db, id, parent_id, "return", ordinal, None)?;
            insert_expr(db, ids, &inner.node, id, 0)?;
        }
        Expr::YieldExpr(inner) => {
            put_expr(db, id, parent_id, "yield", ordinal, None)?;
            insert_expr(db, ids, &inner.node, id, 0)?;
        }
        Expr::BinOp(left, op, right) => {
            let op_str = binop_to_string(op);
            put_expr(db, id, parent_id, "binop", ordinal, Some(op_str))?;
            insert_expr(db, ids, &left.node, id, 0)?;
            insert_expr(db, ids, &right.node, id, 1)?;
        }
        Expr::Group(inner) => {
            put_expr(db, id, parent_id, "group", ordinal, None)?;
            insert_expr(db, ids, &inner.node, id, 0)?;
        }
        Expr::InlineEval(exprs) => {
            put_expr(db, id, parent_id, "inline_eval", ordinal, None)?;
            for (i, e) in exprs.iter().enumerate() {
                insert_expr(db, ids, &e.node, id, i as i64)?;
            }
        }
        Expr::Access(base, field) => {
            put_expr(db, id, parent_id, "access", ordinal, Some(field))?;
            insert_expr(db, ids, &base.node, id, 0)?;
        }
        Expr::Call(name, args) => {
            put_expr(db, id, parent_id, "call", ordinal, Some(name))?;
            for (i, a) in args.iter().enumerate() {
                insert_expr(db, ids, &a.node, id, i as i64)?;
            }
        }
        Expr::Instantiation(name, args) => {
            put_expr(db, id, parent_id, "instantiation", ordinal, Some(name))?;
            for (i, a) in args.iter().enumerate() {
                insert_expr(db, ids, &a.node, id, i as i64)?;
            }
        }
        Expr::Binding(type_name, ord, value) => {
            let val = encode_name_ord(type_name, *ord);
            put_expr(db, id, parent_id, "binding", ordinal, Some(&val))?;
            insert_expr(db, ids, &value.node, id, 0)?;
        }
        Expr::MutBind(type_name, ord, value) => {
            let val = encode_name_ord(type_name, *ord);
            put_expr(db, id, parent_id, "mut_bind", ordinal, Some(&val))?;
            insert_expr(db, ids, &value.node, id, 0)?;
        }
        Expr::MutCall(base, method, args) => {
            put_expr(db, id, parent_id, "mut_call", ordinal, Some(method))?;
            insert_expr(db, ids, &base.node, id, 0)?;
            for (i, a) in args.iter().enumerate() {
                insert_expr(db, ids, &a.node, id, (i + 1) as i64)?;
            }
        }
        Expr::MatchExpr(data) => {
            put_expr(db, id, parent_id, "match", ordinal, None)?;
            // Insert targets as children with negative ordinals to distinguish from arm references
            for (i, target) in data.targets.iter().enumerate() {
                insert_expr(db, ids, &target.node, id, i as i64)?;
            }
            // Insert arms into match_arm relation
            let target_count = data.targets.len() as i64;
            for (arm_ord, arm) in data.arms.iter().enumerate() {
                let patterns: Vec<String> = arm.patterns.iter().map(pattern_to_string).collect();
                let patterns_json = serde_json::to_string(&patterns).unwrap();

                // Insert body expression(s) — use a wrapper node for multi-expr bodies
                let body_expr_id = if arm.body.len() == 1 {
                    let bid = insert_expr(db, ids, &arm.body[0].node, id, target_count + arm_ord as i64)?;
                    Some(bid)
                } else if arm.body.is_empty() {
                    None
                } else {
                    // Multi-expression body: wrap in an inline_eval
                    let wrapper_id = ids.next();
                    put_expr(db, wrapper_id, id, "inline_eval", target_count + arm_ord as i64, None)?;
                    for (i, e) in arm.body.iter().enumerate() {
                        insert_expr(db, ids, &e.node, wrapper_id, i as i64)?;
                    }
                    Some(wrapper_id)
                };

                let body_val = body_expr_id.map(|b| b.to_string()).unwrap_or_else(|| "null".to_string());
                let script = format!(
                    "?[match_id, ordinal, patterns, body_expr_id] <- [[{}, {}, {}, {}]]\n:put match_arm {{match_id, ordinal => patterns, body_expr_id}}",
                    id, arm_ord, patterns_json, body_val
                );
                run_mut(db, &script).map_err(|e| format!("insert match_arm: {e}"))?;
            }
        }
        Expr::Closure(inputs, body) => {
            let inputs_strs: Vec<String> = inputs.iter().map(type_ref_to_string).collect();
            let inputs_json = serde_json::to_string(&inputs_strs).unwrap();
            put_expr(db, id, parent_id, "closure", ordinal, Some(&inputs_json))?;
            for (i, e) in body.iter().enumerate() {
                insert_expr(db, ids, &e.node, id, i as i64)?;
            }
        }
        Expr::Propagate(inner) => {
            put_expr(db, id, parent_id, "propagate", ordinal, None)?;
            insert_expr(db, ids, &inner.node, id, 0)?;
        }
        Expr::Break(label, value) => {
            let val = label.as_deref().unwrap_or("");
            put_expr(db, id, parent_id, "break", ordinal, Some(val))?;
            if let Some(v) = value {
                insert_expr(db, ids, &v.node, id, 0)?;
            }
        }
        Expr::Continue(label) => {
            let val = label.as_deref().unwrap_or("");
            put_expr(db, id, parent_id, "continue", ordinal, Some(val))?;
        }
        Expr::ForLoop(collection, bindings, body) => {
            let bind_strs: Vec<String> = bindings.iter().map(type_ref_to_string).collect();
            let bind_json = serde_json::to_string(&bind_strs).unwrap();
            put_expr(db, id, parent_id, "for_loop", ordinal, Some(&bind_json))?;
            insert_expr(db, ids, &collection.node, id, 0)?;
            for (i, e) in body.iter().enumerate() {
                insert_expr(db, ids, &e.node, id, (i + 1) as i64)?;
            }
        }
        Expr::Loop(label, body) => {
            let val = label.as_deref().unwrap_or("");
            put_expr(db, id, parent_id, "loop", ordinal, Some(val))?;
            for (i, e) in body.iter().enumerate() {
                insert_expr(db, ids, &e.node, id, i as i64)?;
            }
        }
        Expr::Range(start, end, inclusive) => {
            let kind = if *inclusive { "range_inclusive" } else { "range" };
            put_expr(db, id, parent_id, kind, ordinal, None)?;
            insert_expr(db, ids, &start.node, id, 0)?;
            insert_expr(db, ids, &end.node, id, 1)?;
        }
        Expr::Stub => {
            put_expr(db, id, parent_id, "stub", ordinal, None)?;
        }
    }

    Ok(id)
}

/// Helper to put a single expr row.
fn put_expr(
    db: &DbInstance,
    id: i64,
    parent_id: i64,
    kind: &str,
    ordinal: i64,
    value: Option<&str>,
) -> Result<(), String> {
    let value_str = value
        .map(|v| format!("'{}'", v.replace('\\', "\\\\").replace('\'', "\\'")))
        .unwrap_or_else(|| "null".to_string());
    let script = format!(
        "?[id, parent_id, kind, ordinal, value] <- [[{}, {}, '{}', {}, {}]]\n:put expr {{id => parent_id, kind, ordinal, value}}",
        id, parent_id, kind, ordinal, value_str
    );
    run_mut(db, &script).map_err(|e| format!("insert expr: {e}"))?;
    Ok(())
}

/// Encode a name + optional ordinal as "Name" or "Name:N".
fn encode_name_ord(name: &str, ord: Option<u32>) -> String {
    match ord {
        Some(n) => format!("{name}:{n}"),
        None => name.to_string(),
    }
}

/// Decode "Name:N" back to (name, Some(N)) or "Name" to (name, None).
pub fn decode_name_ord(s: &str) -> (&str, Option<u32>) {
    if let Some(idx) = s.rfind(':') {
        if let Ok(n) = s[idx + 1..].parse::<u32>() {
            return (&s[..idx], Some(n));
        }
    }
    (s, None)
}

fn binop_to_string(op: &crate::ast::BinOp) -> &'static str {
    match op {
        crate::ast::BinOp::Add => "+",
        crate::ast::BinOp::Sub => "-",
        crate::ast::BinOp::Mul => "*",
        crate::ast::BinOp::Div => "/",
        crate::ast::BinOp::Rem => "%",
        crate::ast::BinOp::Eq => "==",
        crate::ast::BinOp::Neq => "!=",
        crate::ast::BinOp::Lt => "<",
        crate::ast::BinOp::Gt => ">",
        crate::ast::BinOp::Lte => "<=",
        crate::ast::BinOp::Gte => ">=",
        crate::ast::BinOp::And => "&&",
        crate::ast::BinOp::Or => "||",
    }
}

fn format_float_for_db(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// Serialize a pattern to a string for storage in match_arm.patterns.
fn pattern_to_string(pat: &Pattern) -> String {
    match pat {
        Pattern::Variant(name, None) => name.clone(),
        Pattern::Variant(name, Some(inner)) => {
            format!("{}({})", name, pattern_to_string(inner))
        }
        Pattern::Wildcard => "_".to_string(),
        Pattern::BoolLit(b) => b.to_string(),
        Pattern::IntLit(v) => v.to_string(),
        Pattern::Binding(name, ord) => encode_name_ord(name, *ord),
        Pattern::Or(pats) => {
            let parts: Vec<String> = pats.iter().map(pattern_to_string).collect();
            parts.join("|")
        }
        Pattern::Destructure(fields) => {
            format!("{{{}}}", fields.join(","))
        }
    }
}

/// Parse a pattern string back into components for codegen.
pub fn parse_pattern_string(s: &str) -> ParsedPattern {
    if s == "_" {
        return ParsedPattern::Wildcard;
    }
    if s == "true" {
        return ParsedPattern::BoolLit(true);
    }
    if s == "false" {
        return ParsedPattern::BoolLit(false);
    }
    if let Ok(v) = s.parse::<i64>() {
        return ParsedPattern::IntLit(v);
    }
    if s.starts_with('{') && s.ends_with('}') {
        let inner = &s[1..s.len()-1];
        let fields: Vec<String> = inner.split(',').map(|f| f.to_string()).collect();
        return ParsedPattern::Destructure(fields);
    }
    if s.contains('|') {
        let parts: Vec<ParsedPattern> = s.split('|').map(parse_pattern_string).collect();
        return ParsedPattern::Or(parts);
    }
    if let Some(idx) = s.find('(') {
        let name = &s[..idx];
        let inner = &s[idx+1..s.len()-1];
        return ParsedPattern::Variant(name.to_string(), Some(Box::new(parse_pattern_string(inner))));
    }
    // Could be a variant name or a binding — we'll treat as variant
    // (bindings are encoded with @-prefix if needed, but for simple.aski they show up as variant names)
    ParsedPattern::Variant(s.to_string(), None)
}

#[derive(Debug, Clone)]
pub enum ParsedPattern {
    Variant(String, Option<Box<ParsedPattern>>),
    Binding(String, Option<u32>),
    Wildcard,
    BoolLit(bool),
    IntLit(i64),
    Or(Vec<ParsedPattern>),
    Destructure(Vec<String>),
}

// === Query functions for expressions ===

/// Query all child expressions of a parent, ordered by ordinal.
pub fn query_child_exprs(db: &DbInstance, parent_id: i64) -> Result<Vec<(i64, String, i64, Option<String>)>, String> {
    let script = format!(
        "?[id, kind, ordinal, value] := *expr{{id, parent_id: {}, kind, ordinal, value}} :order ordinal",
        parent_id
    );
    let result = run_query(db, &script).map_err(|e| format!("query child exprs: {e}"))?;

    let mut children = Vec::new();
    for row in result.rows {
        let id = row[0].get_int().unwrap_or(0);
        let kind = row[1].get_str().unwrap_or("").to_string();
        let ordinal = row[2].get_int().unwrap_or(0);
        let value = row[3].get_str().map(|s| s.to_string());
        children.push((id, kind, ordinal, value));
    }
    Ok(children)
}

/// Query match arms for a match expression, ordered by ordinal.
pub fn query_match_arms(db: &DbInstance, match_id: i64) -> Result<Vec<(i64, Vec<String>, Option<i64>)>, String> {
    let script = format!(
        "?[ordinal, patterns, body_expr_id] := *match_arm{{match_id: {}, ordinal, patterns, body_expr_id}} :order ordinal",
        match_id
    );
    let result = run_query(db, &script).map_err(|e| format!("query match_arms: {e}"))?;

    let mut arms = Vec::new();
    for row in result.rows {
        let ordinal = row[0].get_int().unwrap_or(0);
        let patterns: Vec<String> = row[1]
            .get_slice()
            .map(|arr| arr.iter().filter_map(|v| v.get_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let body_expr_id = row[2].get_int();
        arms.push((ordinal, patterns, body_expr_id));
    }
    Ok(arms)
}

/// Query a single expression by id.
pub fn query_expr_by_id(db: &DbInstance, expr_id: i64) -> Result<Option<(String, Option<String>)>, String> {
    let script = format!(
        "?[kind, value] := *expr{{id: {}, kind, value}}",
        expr_id
    );
    let result = run_query(db, &script).map_err(|e| format!("query expr: {e}"))?;
    if let Some(row) = result.rows.first() {
        let kind = row[0].get_str().unwrap_or("").to_string();
        let value = row[1].get_str().map(|s| s.to_string());
        Ok(Some((kind, value)))
    } else {
        Ok(None)
    }
}

/// Query all top-level nodes ordered by id (preserving source order).
pub fn query_all_top_level_nodes(db: &DbInstance) -> Result<Vec<(i64, String, String)>, String> {
    let script = "?[id, kind, name] := *node{id, kind, name, parent: null} :order id";
    let result = run_query(db, script).map_err(|e| format!("query top-level: {e}"))?;

    let mut nodes = Vec::new();
    for row in result.rows {
        let id = row[0].get_int().unwrap_or(0);
        let kind = row[1].get_str().unwrap_or("").to_string();
        let name = row[2].get_str().unwrap_or("").to_string();
        nodes.push((id, kind, name));
    }
    Ok(nodes)
}

/// Query child nodes of a parent, ordered by id.
pub fn query_child_nodes(db: &DbInstance, parent_id: i64) -> Result<Vec<(i64, String, String)>, String> {
    let script = format!(
        "?[id, kind, name] := *node{{id, kind, name, parent: {}}} :order id",
        parent_id
    );
    let result = run_query(db, &script).map_err(|e| format!("query child nodes: {e}"))?;

    let mut nodes = Vec::new();
    for row in result.rows {
        let id = row[0].get_int().unwrap_or(0);
        let kind = row[1].get_str().unwrap_or("").to_string();
        let name = row[2].get_str().unwrap_or("").to_string();
        nodes.push((id, kind, name));
    }
    Ok(nodes)
}

/// Query the signature for a node (function or method).
pub fn query_signature(db: &DbInstance, node_id: i64) -> Result<Option<(Vec<String>, Option<String>, bool, Option<String>)>, String> {
    let script = format!(
        "?[inputs, output, is_method, receiver] := *signature{{node_id: {}, inputs, output, is_method, receiver}}",
        node_id
    );
    let result = run_query(db, &script).map_err(|e| format!("query signature: {e}"))?;

    if let Some(row) = result.rows.first() {
        let inputs: Vec<String> = row[0]
            .get_slice()
            .map(|arr| arr.iter().filter_map(|v| v.get_str().map(|s| s.to_string())).collect())
            .unwrap_or_default();
        let output = row[1].get_str().map(|s| s.to_string());
        let is_method = row[2].get_bool().unwrap_or(false);
        let receiver = row[3].get_str().map(|s| s.to_string());
        Ok(Some((inputs, output, is_method, receiver)))
    } else {
        Ok(None)
    }
}

/// Query constant by node_id.
pub fn query_constant(db: &DbInstance, node_id: i64) -> Result<Option<(String, String, bool)>, String> {
    let script = format!(
        "?[name, type_ref, has_value] := *constant{{node_id: {}, name, type_ref, has_value}}",
        node_id
    );
    let result = run_query(db, &script).map_err(|e| format!("query constant: {e}"))?;

    if let Some(row) = result.rows.first() {
        let name = row[0].get_str().unwrap_or("").to_string();
        let type_ref = row[1].get_str().unwrap_or("").to_string();
        let has_value = row[2].get_bool().unwrap_or(false);
        Ok(Some((name, type_ref, has_value)))
    } else {
        Ok(None)
    }
}

/// Query trait_impl entries for a given trait.
pub fn query_trait_impls(db: &DbInstance, trait_name: &str) -> Result<Vec<(String, i64)>, String> {
    let script = format!(
        "?[type_name, impl_node_id] := *trait_impl{{trait_name: '{}', type_name, impl_node_id}}",
        trait_name.replace('\'', "\\'")
    );
    let result = run_query(db, &script).map_err(|e| format!("query trait_impls: {e}"))?;

    let mut impls = Vec::new();
    for row in result.rows {
        let type_name = row[0].get_str().unwrap_or("").to_string();
        let impl_node_id = row[1].get_int().unwrap_or(0);
        impls.push((type_name, impl_node_id));
    }
    Ok(impls)
}

/// Query supertraits for a trait node.
pub fn query_supertraits(db: &DbInstance, trait_id: i64) -> Result<Vec<String>, String> {
    let script = format!(
        "?[supertrait_name] := *supertrait{{trait_id: {}, supertrait_name}}",
        trait_id
    );
    let result = run_query(db, &script).map_err(|e| format!("query supertraits: {e}"))?;
    let mut names = Vec::new();
    for row in result.rows {
        if let Some(name) = row[0].get_str() {
            names.push(name.to_string());
        }
    }
    Ok(names)
}

// === Query functions ===

/// Query: what are the variants of domain Z?
pub fn query_domain_variants(db: &DbInstance, domain_name: &str) -> Result<Vec<(i32, String, Option<String>)>, String> {
    let script = format!(
        "?[ordinal, name, wraps] := *node{{id, kind: 'domain', name: '{}'}}, *variant{{domain_id: id, ordinal, name, wraps}}",
        domain_name.replace('\'', "\\'")
    );
    let result = run_query(db, &script).map_err(|e| format!("query error: {e}"))?;

    let mut variants = Vec::new();
    for row in result.rows {
        let ordinal = row[0].get_int().unwrap_or(0) as i32;
        let name = row[1].get_str().unwrap_or("").to_string();
        let wraps = row[2].get_str().map(|s| s.to_string());
        variants.push((ordinal, name, wraps));
    }
    Ok(variants)
}

/// Query: what fields does struct X have?
pub fn query_struct_fields(db: &DbInstance, struct_name: &str) -> Result<Vec<(i32, String, String)>, String> {
    let script = format!(
        "?[ordinal, name, type_ref] := *node{{id, kind: 'struct', name: '{}'}}, *field{{struct_id: id, ordinal, name, type_ref}}",
        struct_name.replace('\'', "\\'")
    );
    let result = run_query(db, &script).map_err(|e| format!("query error: {e}"))?;

    let mut fields = Vec::new();
    for row in result.rows {
        let ordinal = row[0].get_int().unwrap_or(0) as i32;
        let name = row[1].get_str().unwrap_or("").to_string();
        let type_ref = row[2].get_str().unwrap_or("").to_string();
        fields.push((ordinal, name, type_ref));
    }
    Ok(fields)
}

/// Query: what methods does type X have?
pub fn query_methods(db: &DbInstance, type_name: &str) -> Result<Vec<(String, Vec<String>, Option<String>)>, String> {
    // Look in both inherent impls and trait impls
    let script = format!(
        r#"
        inherent[method_name, inputs, output] :=
            *node{{id, kind: 'inherent_impl', name: '{name}'}},
            *node{{id: mid, kind: 'method', name: method_name, parent: id}},
            *signature{{node_id: mid, inputs, output}}

        trait_method[method_name, inputs, output] :=
            *trait_impl{{type_name: '{name}', impl_node_id: impl_id}},
            *node{{id: mid, kind: 'method', parent: impl_id, name: method_name}},
            *signature{{node_id: mid, inputs, output}}

        ?[method_name, inputs, output] := inherent[method_name, inputs, output]
        ?[method_name, inputs, output] := trait_method[method_name, inputs, output]
        "#,
        name = type_name.replace('\'', "\\'")
    );
    let result = run_query(db, &script).map_err(|e| format!("query error: {e}"))?;

    let mut methods = Vec::new();
    for row in result.rows {
        let name = row[0].get_str().unwrap_or("").to_string();
        let inputs: Vec<String> = row[1]
            .get_slice()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.get_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let output = row[2].get_str().map(|s| s.to_string());
        methods.push((name, inputs, output));
    }
    Ok(methods)
}

/// Query: what types implement trait Y?
pub fn query_trait_implementors(db: &DbInstance, trait_name: &str) -> Result<Vec<String>, String> {
    let script = format!(
        "?[type_name] := *trait_impl{{trait_name: '{}', type_name}}",
        trait_name.replace('\'', "\\'")
    );
    let result = run_query(db, &script).map_err(|e| format!("query error: {e}"))?;

    let mut types = Vec::new();
    for row in result.rows {
        if let Some(name) = row[0].get_str() {
            types.push(name.to_string());
        }
    }
    Ok(types)
}

/// Query: what does function F take as input and return?
pub fn query_function_signature(
    db: &DbInstance,
    fn_name: &str,
) -> Result<Option<(Vec<String>, Option<String>)>, String> {
    let script = format!(
        "?[inputs, output] := *node{{id, kind: 'function', name: '{}'}}, *signature{{node_id: id, inputs, output}}",
        fn_name.replace('\'', "\\'")
    );
    let result = run_query(db, &script).map_err(|e| format!("query error: {e}"))?;

    if let Some(row) = result.rows.first() {
        let inputs: Vec<String> = row[0]
            .get_slice()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.get_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let output = row[1].get_str().map(|s| s.to_string());
        Ok(Some((inputs, output)))
    } else {
        Ok(None)
    }
}

/// Query: all nodes of a given kind.
pub fn query_nodes_by_kind(db: &DbInstance, kind: &str) -> Result<Vec<(i64, String)>, String> {
    let script = format!(
        "?[id, name] := *node{{id, kind: '{}', name}}",
        kind.replace('\'', "\\'")
    );
    let result = run_query(db, &script).map_err(|e| format!("query error: {e}"))?;

    let mut nodes = Vec::new();
    for row in result.rows {
        let id = row[0].get_int().unwrap_or(0);
        let name = row[1].get_str().unwrap_or("").to_string();
        nodes.push((id, name));
    }
    Ok(nodes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_source;

    #[test]
    fn db_roundtrip_domain() {
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        let variants = query_domain_variants(&db, "Element").unwrap();
        assert_eq!(variants.len(), 4);
        assert_eq!(variants[0].1, "Fire");
        assert_eq!(variants[1].1, "Earth");
        assert_eq!(variants[2].1, "Air");
        assert_eq!(variants[3].1, "Water");
    }

    #[test]
    fn db_roundtrip_struct() {
        let db = create_db().unwrap();
        let items = parse_source("Point { X F64 Y F64 }").unwrap();
        insert_ast(&db, &items).unwrap();

        let fields = query_struct_fields(&db, "Point").unwrap();
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].1, "X");
        assert_eq!(fields[0].2, "F64");
        assert_eq!(fields[1].1, "Y");
        assert_eq!(fields[1].2, "F64");
    }

    #[test]
    fn db_roundtrip_function() {
        let db = create_db().unwrap();
        let items = parse_source("now() Timestamp { ___ }").unwrap();
        insert_ast(&db, &items).unwrap();

        let sig = query_function_signature(&db, "now").unwrap();
        assert!(sig.is_some());
        let (inputs, output) = sig.unwrap();
        assert!(inputs.is_empty());
        assert_eq!(output.as_deref(), Some("Timestamp"));
    }

    #[test]
    fn db_query_all_domains() {
        let db = create_db().unwrap();
        let src = "Polarity (Solar Lunar)\nModality (Cardinal Fixed Mutable)\nElement (Fire Earth Air Water)";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        let domains = query_nodes_by_kind(&db, "domain").unwrap();
        assert_eq!(domains.len(), 3);
    }

    #[test]
    fn db_schema_creates() {
        let db = create_db().unwrap();
        // Just verify schema creation doesn't error
        let result = run_query(&db, "?[id, name] := *node{id, name}")
            .unwrap();
        assert!(result.rows.is_empty());
    }
}
