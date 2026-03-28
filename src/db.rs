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
        // Match expression arms
        r#":create match_arm {
            match_id: Int, ordinal: Int =>
            patterns: [String]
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
