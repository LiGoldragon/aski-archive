# Untyped Audit — Everything That Should Be an Enum

## ParseNode (AskiWorld) — the worst offender

```rust
pub struct ParseNode {
    pub id: i64,              // global counter — should be tree position
    pub constructor: String,  // "(" "[" "{" "Field" "BinOp" — should be NodeKind enum
    pub key: String,          // "Element" "describe" "+" — should be a name enum
    pub dialect: String,      // "aski" "domain" "struct" — should be DialectKind enum
    pub parent_id: i64,       // reference by counter — should be tree structure
    pub token_start: i64,     // byte offset — fine as u32
    pub token_end: i64,       // byte offset — fine as u32
}
```

Every field except the byte offsets is untyped.

### Fix: NodeKind enum (generated from synth)

```rust
enum NodeKind {
    // From aski.synth
    Module, Domain, TraitDecl, TraitImpl, Struct, Const, Ffi, Process,
    // From domain.synth
    Variant, DataVariant, StructVariant,
    // From struct.synth
    Field, SelfTypedField,
    // From method.synth
    Method, Signature,
    // From body.synth / statement.synth
    Block, MatchBody, TailBlock,
    Return, EarlyReturn, Allocation, MutAllocation, Mutation, Loop, Iteration,
    // From expr-*.synth
    BinAdd, BinSub, BinMul, BinMod, BinEq, BinLt, BinGt, BinAnd, BinOr,
    FieldAccess, MethodCall, Group, TryUnwrap,
    IntLit, FloatLit, StringLit, InstanceRef, QualifiedVariant, BareName,
    // From param.synth
    BorrowParam, MutBorrowParam, OwnedParam, NamedParam,
    // From match.synth / pattern.synth
    MatchArm, Pattern, PatternBind,
    // Meta
    ReturnType, TypeRef, Export, Import,
}
```

This replaces `constructor: String`. Pattern matching is exhaustive.
The enum IS generated from the synth dialect tree.

### Fix: DialectKind enum

```rust
enum DialectKind {
    Aski, Module, Domain, Struct, TraitDecl, TraitImpl, TypeImpl,
    Method, Signature, Param, Body, Statement, Loop,
    Allocation, Mutation, Match, Pattern, Ffi, Process,
    ExprOr, ExprAnd, ExprCompare, ExprAdd, ExprMul, ExprPostfix, ExprAtom,
}
```

Replaces `dialect: String` and `dialect_stack: Vec<String>`.
Also replaces `dialects: HashMap<String, Dialect>` → `dialects: [Dialect; N]`
indexed by DialectKind.

### Fix: Tree structure replaces id/parent_id

```rust
struct Node {
    kind: NodeKind,
    name: NameRef,        // which name enum variant this node declares/references
    children: Vec<Node>,  // owned children — tree, not flat vec + id refs
    span: (u32, u32),     // source position
}

enum NameRef {
    Type(TypeName),
    Variant(VariantName),
    Field(FieldName),
    Trait(TraitName),
    Method(MethodName),
    Module(ModuleName),
    Binding(BindingName),
    Literal(StringLiteral),
    Operator(Operator),
    None,
}
```

No `id: i64`, no `parent_id: i64`, no `next_id` counter, no
`ParseChild` join table, no `find_node()`, no `children_of()`.

## ParseChild — eliminated

```rust
pub struct ParseChild {
    pub parent_id: i64,   // eliminated — tree structure
    pub ordinal: i64,     // eliminated — Vec ordering
    pub child_id: i64,    // eliminated — direct ownership
}
```

Entire struct gone. Children are owned in `Vec<Node>`.

## Name registries — untyped string lists

```rust
pub known_types: Vec<TypeReg>,       // TypeReg { name: String, form: TypeForm }
pub known_variants: Vec<VariantReg>, // VariantReg { name: String, parent: String }
pub known_ffi: Vec<String>,
pub known_methods: Vec<String>,
pub known_traits: Vec<String>,
```

All strings. The registries should use the name enums:

```rust
pub known_types: Vec<TypeName>,          // enum variants
pub known_variants: Vec<(VariantName, TypeName)>, // variant + parent domain
pub known_ffi: Vec<MethodName>,
pub known_methods: Vec<MethodName>,
pub known_traits: Vec<TraitName>,
```

But these are AskiWorld (red tree) — they exist during parsing for
lookahead decisions ("is this name a variant?"). After parsing,
they're discarded. The registries are transient.

For the registry to use name enums, the enums must be BUILT during
parsing (not pre-defined). The `intern_type("Element")` call creates
the next variant. So the enum grows during parsing. This is already
how NameInterner works — it's building the enum variant list.

The fix: AskiWorld's registries use the same NameInterner that
lower.rs uses. One source of truth for name → enum mapping.

## Dialect table — HashMap<String, Dialect>

```rust
pub dialects: HashMap<String, Dialect>,
pub dialect_stack: Vec<String>,
```

Should be:
```rust
pub dialects: Vec<Dialect>,             // indexed by DialectKind
pub dialect_stack: Vec<DialectKind>,    // enum, not string
```

The synth loader produces a `Vec<Dialect>` ordered by `DialectKind`.
The dialect stack pushes/pops enum variants. No string hashing.

## Lower.rs — string matching on 79 lines

```rust
match constructor.as_str() {
    "(" => self.lower_paren(...),
    "[" => self.lower_bracket(...),
    "{" => self.lower_brace(...),
    ...
}
```

Becomes:
```rust
match node.kind {
    NodeKind::Domain => self.lower_domain(node),
    NodeKind::Struct => self.lower_struct(node),
    NodeKind::TraitImpl => self.lower_trait_impl(node),
    ...
}
```

Or with typed accessors:
```rust
let domain = DomainNode(node);
for variant in domain.variants() { ... }
```

## Deparse.rs — string matching on 16 lines

Same pattern — `match constructor.as_str()` → `match node.kind`.

## Snapshot — stores lengths as usize

```rust
pub struct Snapshot {
    nodes: usize,      // Vec length
    children: usize,   // Vec length
    types: usize,      // registry length
    ...
}
```

With tree-structured nodes (not flat vecs), snapshot/restore changes.
The tree is built bottom-up — backtracking means dropping the last
subtree, not truncating a flat vec. Simpler.

## FileRecord — all strings

```rust
pub struct FileRecord {
    pub path: String,
    pub module_name: String,
    pub exports: Vec<String>,
    pub imports: Vec<(String, Vec<String>)>,
    pub root_node_id: i64,
}
```

- `path` — stays String (filesystem path, external data)
- `module_name` → ModuleName
- `exports` → Vec<NameRef> (mixed types/traits/methods)
- `imports` → Vec<(ModuleName, Vec<NameRef>)>
- `root_node_id` → direct reference to root Node

## Synth types — Dialect.name is String

```rust
pub struct Dialect {
    pub name: String,
    pub rules: Vec<Rule>,
}
```

`name` → DialectKind enum. Already proposed above.

## Summary — what's untyped and what replaces it

| Current | Type | Fix |
|---------|------|-----|
| ParseNode.constructor | String | NodeKind enum |
| ParseNode.key | String | NameRef enum |
| ParseNode.dialect | String | DialectKind enum |
| ParseNode.id | i64 counter | tree ownership |
| ParseNode.parent_id | i64 ref | tree structure |
| ParseChild | i64 join table | Vec<Node> children |
| known_types[].name | String | TypeName enum |
| known_variants[].name | String | VariantName enum |
| known_variants[].parent | String | TypeName enum |
| known_ffi/methods/traits | Vec<String> | Vec<MethodName/TraitName> |
| dialect_stack | Vec<String> | Vec<DialectKind> |
| dialects | HashMap<String,D> | Vec<Dialect> by DialectKind |
| FileRecord.module_name | String | ModuleName |
| FileRecord.exports | Vec<String> | Vec<NameRef> |
| Dialect.name | String | DialectKind |

Total string eliminations: ~20 fields across 6 structs.
Total i64 eliminations: 5 fields + ParseChild struct.
Result: pure enum-typed tree with no string matching anywhere.
