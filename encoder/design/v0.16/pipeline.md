# Three-Stage Compiler Pipeline

## Architecture

```
.synth files + .aski headers
        |
    [Stage 1: Synth Compiler]
        |
        v
    SynthOutput { enums, node_kinds, dialect_kinds, scope_graph }
        +
    .aski source files
        |
    [Stage 2: Aski Compiler]
        |
        v
    DataTree { typed nodes, resolved names, enforced scope }
        |
    [Stage 3: Sema Compiler]
        |
        v
    .sema binary + .aski-table.sema
```

Each stage produces typed data that the next stage consumes. No strings
cross stage boundaries (except filesystem paths and string literals).
No integers masquerade as enums. Everything is typed enums and explicit
data-trees.

---

## Stage 1: Synth Compiler

### A. Input

**Files read:**
1. All `.synth` files from the dialect source directory (28 files)
2. All `.aski` file headers (module block only, NOT method bodies)

**What "headers" means:**
The synth compiler reads each .aski file just far enough to extract:
- The module block: `{module_name Export1 Export2 ...}`
- Import blocks: `[:Module Import1 Import2]`
- Declaration signatures at root level:
  - `(DomainName Variant1 Variant2 ...)` -- domain name + variant names
  - `{StructName Field1: Type1 ...}` -- struct name + field names + field types
  - `(traitName [(sig1 ...) (sig2 ...)])` -- trait name + method names
  - `[traitName TypeName [...]]` -- trait impl: which type implements which trait
  - `{|ConstName Type value|}` -- const name + type
  - `(|FfiLib (func1 ...) (func2 ...)|)` -- FFI library + function names
- It does NOT parse method bodies, expression trees, or match arms.
  Only the structural skeleton: what names exist, what types exist,
  what's exported, what's imported.

**Data received:** raw filesystem paths.

### B. Output: SynthOutput

```rust
/// The complete output of Stage 1.
pub struct SynthOutput {
    /// All name registries -- every name discovered across all modules.
    pub names: NameRegistry,

    /// All dialect definitions loaded from .synth files.
    pub dialects: DialectTable,

    /// The scope graph: which names are visible where.
    pub scope: ScopeGraph,
}
```

### C. Algorithm

```
1. LOAD DIALECTS
   For each .synth file in the source directory:
     a. Parse the synth grammar (hardcoded synth loader -- unchanged)
     b. Assign a DialectKind variant based on filename
     c. Store Dialect in DialectTable indexed by DialectKind
   Result: DialectTable with all 28 dialects

2. BUILD NODE KINDS
   Walk the dialect tree to enumerate every construct that creates a node.
   Each synth rule that produces a parse node = one NodeKind variant.
   This is a static enumeration derived from the dialect definitions:
     - aski.synth root alternatives -> Module, Domain, TraitDecl, TraitImpl,
       Struct, Const, Ffi, Process
     - domain.synth alternatives -> Variant, DataVariant, StructVariant
     - struct.synth alternatives -> TypedField, SelfTypedField
     - method.synth -> Method (with Block/MatchBody/TailBlock body forms)
     - signature.synth -> Signature
     - param.synth alternatives -> BorrowParam, MutBorrowParam, OwnedParam,
       NamedParam
     - statement.synth alternatives -> EarlyReturn, Loop, Iteration,
       Mutation, Allocation, ExprStatement
     - expr-*.synth -> BinOr, BinAnd, BinCompare, BinAdd, BinMul,
       FieldAccess, MethodCall, TryUnwrap
     - expr-atom.synth -> InstanceRef, QualifiedVariant, IntLit, FloatLit,
       StringLit, Group, InlineEval, MatchExpr, LoopExpr
     - match.synth -> MatchArm
     - pattern.synth -> VariantPattern, BindingPattern, LiteralPattern
     - Meta nodes: ReturnType, TypeRef, Export, Import, MatchTarget
   Result: NodeKind enum (compile-time constant)

3. SCAN MODULE HEADERS
   For each .aski file:
     a. Lex the file
     b. Parse ONLY the module block {name exports...}
     c. Parse import blocks [:Module imports...]
     d. Parse root-level declaration signatures:
        - Read delimiter + key name (enough to know "this is a domain
          called Element with variants Fire, Earth, Air, Water")
        - For methods: read name + param names + return type, SKIP body
        - For domains: read name + all variant names + wrapping types
        - For structs: read name + all field names + field types
        - For traits: read name + all method signature names
     e. Intern every discovered name into the NameRegistry
     f. Record the module's exports and imports in the ScopeGraph

4. BUILD SCOPE GRAPH
   For each module:
     a. Record its declared names (what it defines)
     b. Record its exports (subset of declared names, public)
     c. Record its imports (which names from which modules)
     d. Validate: every import references an export that exists
   Result: ScopeGraph with per-module visibility

5. VALIDATE
   - No duplicate type names across modules (or explicit disambiguation)
   - Every imported name resolves to an exported name
   - Every variant references a declared domain
   - Every field type references a declared type
```

### D. Rust Type Definitions

```rust
// ── Name Registry ────────────────────────────────────────────────
// One global registry for ALL names across ALL modules.
// Each name domain is a Vec<String> indexed by the ordinal type.
// The ordinal IS the enum variant's identity.

pub struct NameRegistry {
    pub type_names: Vec<String>,
    pub variant_names: Vec<String>,
    pub field_names: Vec<String>,
    pub trait_names: Vec<String>,
    pub method_names: Vec<String>,
    pub module_names: Vec<String>,
    pub literal_strings: Vec<String>,
}

impl NameRegistry {
    pub fn intern_type(&mut self, name: &str) -> TypeName { /* dedup + append */ }
    pub fn intern_variant(&mut self, name: &str) -> VariantName { /* dedup + append */ }
    pub fn intern_field(&mut self, name: &str) -> FieldName { /* dedup + append */ }
    pub fn intern_trait(&mut self, name: &str) -> TraitName { /* dedup + append */ }
    pub fn intern_method(&mut self, name: &str) -> MethodName { /* dedup + append */ }
    pub fn intern_module(&mut self, name: &str) -> ModuleName { /* dedup + append */ }
    pub fn intern_string(&mut self, s: &str) -> StringLiteral { /* dedup + append */ }

    pub fn resolve_type(&self, id: TypeName) -> &str { &self.type_names[id.0 as usize] }
    pub fn resolve_variant(&self, id: VariantName) -> &str { &self.variant_names[id.0 as usize] }
    // ... etc for all domains
}

// ── Ordinal Types ────────────────────────────────────────────────
// Unchanged from current sema.rs. The u32 IS the enum discriminant.
// In the final generated Rust code, these become real enum variants.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeName(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VariantName(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FieldName(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TraitName(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MethodName(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModuleName(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StringLiteral(pub u32);

// ── Node Kind ────────────────────────────────────────────────────
// Generated from the synth dialect tree. Each synth rule that
// creates a parse node = one variant. This is the IDENTITY of every
// node in the data-tree.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeKind {
    // Root (aski.synth)
    Root,
    Module,
    Domain,
    TraitDecl,
    TraitImpl,
    Struct,
    Const,
    Ffi,
    Process,

    // Domain children (domain.synth)
    Variant,
    DataVariant,      // (Variant :Type) -- variant wrapping a type
    StructVariant,    // {Variant <struct>} -- variant wrapping a struct

    // Struct children (struct.synth)
    TypedField,       // Field: Type -- explicit type annotation
    SelfTypedField,   // Field -- field name IS the type name

    // Trait (trait-decl.synth, trait-impl.synth, type-impl.synth)
    SignatureBlock,   // [...] containing signatures inside trait decl
    Signature,        // (signature ...) inside trait decl
    TypeImpl,         // :Type [...] inside trait impl
    Method,           // (method ...) inside type impl

    // Params (param.synth)
    BorrowParam,      // :@Self or :@name
    MutBorrowParam,   // ~@Self or ~@name
    OwnedParam,       // @Self or @name (no type annotation)
    NamedParam,       // @name :Type (with explicit type)

    // Body (body.synth)
    Block,            // [...] body
    TailBlock,        // [|...|] body (early return context)
    MatchBody,        // (|...|) match expression/body

    // Statement (statement.synth)
    EarlyReturn,      // [|expr|] -- early return
    LoopBlock,        // {|expr body|} or {|body|} -- loop
    Iteration,        // #expr [body] -- iteration
    MutationStmt,     // ~@name... -- mutation statement
    AllocationStmt,   // @name... -- allocation statement
    ExprStatement,    // bare expression as statement

    // Allocation (allocation.synth)
    TypedAlloc,       // @name: Type
    InitAlloc,        // @name (expr)
    BareAlloc,        // @name

    // Mutation (mutation.synth)
    MethodMut,        // ~@name.method (expr)
    TypeMut,          // ~@name: Type
    InitMut,          // ~@name (expr)

    // Loop (loop.synth)
    ConditionalLoop,  // {|expr statements|}
    InfiniteLoop,     // {|statements|}

    // Match (match.synth)
    MatchArm,         // (pattern expr)

    // Pattern (pattern.synth)
    VariantBindPattern, // @Variant @binding
    VariantPattern,     // @Variant
    LiteralPattern,     // "literal"

    // Expression operators (expr-*.synth)
    BinOr,            // expr || expr
    BinAnd,           // expr && expr
    BinEq,            // expr == expr
    BinNotEq,         // expr != expr
    BinLt,            // expr < expr
    BinGt,            // expr > expr
    BinLtEq,          // expr <= expr
    BinGtEq,          // expr >= expr
    BinAdd,           // expr + expr
    BinSub,           // expr - expr
    BinMul,           // expr * expr
    BinMod,           // expr % expr

    // Expression postfix (expr-postfix.synth)
    FieldAccess,      // expr.field
    MethodCall,       // expr.method(args)
    TryUnwrap,        // expr?

    // Expression atoms (expr-atom.synth)
    InstanceRef,      // @name
    QualifiedVariant, // PascalCase (when it resolves to a variant)
    BareName,         // any identifier that isn't a variant
    IntLit,           // integer literal
    FloatLit,         // float literal
    StringLit,        // string literal
    Group,            // (expr)
    InlineEval,       // [body]
    MatchExpr,        // (|match|)
    LoopExpr,         // {|loop|}
    StructConstruct,  // {Type field1 expr1 field2 expr2}

    // Meta nodes
    ReturnType,       // :Type after params
    TypeRef,          // type reference in field/param
    Export,           // exported name in module header
    Import,           // imported name in import block
    MatchTarget,      // target expression in match
    PatternBind,      // @binding after variant in pattern
}

// ── Dialect Kind ─────────────────────────────────────────────────
// One variant per .synth file. The dialect stack uses this instead
// of strings. The dialect table is indexed by this.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DialectKind {
    Aski,
    Module,
    Domain,
    Struct,
    TraitDecl,
    TraitImpl,
    TypeImpl,
    Method,
    Signature,
    Param,
    Body,
    Statement,
    Loop,
    Allocation,
    Mutation,
    Match,
    Pattern,
    Ffi,
    Main,
    Process,
    Expr,
    ExprOr,
    ExprAnd,
    ExprCompare,
    ExprAdd,
    ExprMul,
    ExprPostfix,
    ExprAtom,
}

// ── Dialect Table ────────────────────────────────────────────────
// Fixed-size array indexed by DialectKind. No HashMap.

pub struct DialectTable {
    pub dialects: [Dialect; 28],
}

impl DialectTable {
    pub fn get(&self, kind: DialectKind) -> &Dialect {
        &self.dialects[kind as usize]
    }
}

// Dialect struct -- same as current but with DialectKind instead of String name.
pub struct Dialect {
    pub kind: DialectKind,
    pub rules: Vec<Rule>,
}

// ── Scope Graph ──────────────────────────────────────────────────
// One entry per module. Captures what each module defines, exports,
// and imports. Built during header scanning.

pub struct ScopeGraph {
    pub modules: Vec<ModuleScope>,
}

pub struct ModuleScope {
    pub name: ModuleName,
    pub path: String,              // filesystem path (the one allowed string)
    pub is_main: bool,

    /// Names declared in this module (types, variants, traits, etc.)
    pub declared: Vec<DeclaredName>,

    /// Names exported from this module (subset of declared).
    pub exports: Vec<NameRef>,

    /// Imports: (source_module, imported_names).
    pub imports: Vec<ModuleImport>,
}

pub struct ModuleImport {
    pub source: ModuleName,
    pub names: Vec<NameRef>,
}

/// A name declared by a module, with its kind and metadata.
pub enum DeclaredName {
    Type {
        name: TypeName,
        form: TypeForm,
    },
    Variant {
        name: VariantName,
        parent: TypeName,
        ordinal: u32,
        wraps: Option<TypeName>,  // data-carrying variant
    },
    Field {
        name: FieldName,
        owner: TypeName,          // which struct owns this field
        field_type: TypeName,
        ordinal: u32,
    },
    Trait {
        name: TraitName,
        methods: Vec<MethodName>, // signature names only
    },
    Method {
        name: MethodName,
    },
    Const {
        name: TypeName,           // const names are in the type namespace
        typ: TypeName,
    },
    Ffi {
        library: TypeName,
        functions: Vec<MethodName>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeForm {
    Domain,
    Struct,
    Alias,
}

/// A reference to any kind of name. Discriminated union over all
/// name domains. Used in export/import lists where the kind varies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRef {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BindingName(pub u32);
```

### E. How Scope Works in Stage 1

**Module-level scope:**

Each `.aski` file is one module. The module block `{name Export1 Export2}`
declares the module name and its public exports. Everything else in the
file is module-private.

```
Module "elements":
  declared: [Element, Fire, Earth, Air, Water, Quality, ...]
  exports:  [Type(Element), Type(Quality), Trait(describe)]
  imports:  []

Module "math":
  declared: [Addition, Left, Right, compute, add]
  exports:  [Type(Addition), Trait(compute)]
  imports:  [(elements, [Type(Element)])]
```

**Visibility rules:**
- All names declared in a module are visible within that module.
- Only exported names are visible to other modules.
- An import `[:Module Name1 Name2]` brings specific names into scope.
- Variant names inherit the visibility of their parent domain.
  If `Element` is exported, `Fire`, `Earth`, `Air`, `Water` are all
  accessible to importers.
- Field names are accessible when the owning struct is in scope.
- Method names are accessible when the implementing trait is in scope.

**Cross-module validation:**
- Every import `[:Module Name]` must resolve: Module must exist, Name
  must be in Module's exports.
- No name shadowing: if two imported modules export the same name,
  that's a compile error (no implicit disambiguation).

### F. What Current Code Gets Replaced

| Current file | Disposition |
|-------------|-------------|
| `synth/loader.rs` | **Kept** -- the hardcoded synth parser remains. |
| `synth/types.rs` | **Modified** -- `Dialect.name: String` -> `Dialect.kind: DialectKind`. Remove `name` field. |
| `engine/aski_world.rs` | **Eliminated** -- replaced by Stage 1 header scanning + Stage 2 parsing. |
| `engine/register.rs` | **Eliminated** -- name registration happens in Stage 1 via NameRegistry. |
| `engine/compiler.rs` | **Replaced** -- `AskiCompiler` becomes the three-stage pipeline orchestrator. |
| `engine/parse.rs` | **Split** -- header parsing goes to Stage 1, body parsing goes to Stage 2. |

**New files for Stage 1:**
- `synth_compiler/mod.rs` -- pipeline orchestration
- `synth_compiler/name_registry.rs` -- NameRegistry (replaces NameInterner + string registries in AskiWorld)
- `synth_compiler/scope_graph.rs` -- ScopeGraph construction
- `synth_compiler/header_scan.rs` -- .aski header scanning (module blocks, declaration signatures)
- `synth_compiler/node_kind.rs` -- NodeKind enum (could be generated; initially hand-written from dialect tree)
- `synth_compiler/dialect_kind.rs` -- DialectKind enum + DialectTable

### G. Self-Hosting (Stage 2 of the Language)

When aski compiles itself:

```aski
;; synth-compiler.aski -- Stage 1 as an aski module

{synth-compiler SynthOutput NameRegistry ScopeGraph}

(DialectKind
  Aski Module Domain Struct TraitDecl TraitImpl TypeImpl
  Method Signature Param Body Statement Loop
  Allocation Mutation Match Pattern Ffi Main Process
  Expr ExprOr ExprAnd ExprCompare ExprAdd ExprMul ExprPostfix ExprAtom)

{NameRegistry
  TypeNames: Vec<String>
  VariantNames: Vec<String>
  FieldNames: Vec<String>
  TraitNames: Vec<String>
  MethodNames: Vec<String>
  ModuleNames: Vec<String>
  LiteralStrings: Vec<String>}

{ModuleScope
  Name: ModuleName
  Declared: Vec<DeclaredName>
  Exports: Vec<NameRef>
  Imports: Vec<ModuleImport>}

{ScopeGraph Modules: Vec<ModuleScope>}

{SynthOutput
  Names: NameRegistry
  Dialects: DialectTable
  Scope: ScopeGraph}
```

---

## Stage 2: Aski Compiler

### A. Input

**Data received from Stage 1:**
- `SynthOutput` containing:
  - `NameRegistry` -- all name enums (TypeName, VariantName, etc.)
  - `DialectTable` -- all 28 loaded dialects indexed by DialectKind
  - `ScopeGraph` -- per-module visibility

**Files read:**
- All `.aski` source files (full content this time, including bodies)
- The `.main` file if present

### B. Output: DataTree

```rust
/// The complete output of Stage 2. One per compilation unit.
pub struct DataTree {
    /// The root of the typed tree.
    pub root: Node,

    /// Binding names discovered during body parsing (method-scoped).
    /// These are NOT in NameRegistry because they're local.
    pub binding_names: Vec<String>,

    /// String literals discovered during body parsing.
    /// Appended to the NameRegistry's literal_strings.
    pub extra_literals: Vec<String>,

    /// Back-reference to the shared name registry (from Stage 1).
    /// Stage 2 may intern NEW binding names and string literals.
    pub names: NameRegistry,

    /// The scope graph (passed through from Stage 1, enriched with
    /// binding-level scope during body parsing).
    pub scope: ScopeGraph,
}
```

### C. Algorithm

```
1. PREPARE
   Receive SynthOutput from Stage 1.
   The NameRegistry already contains all type/variant/field/trait/method
   names. The ScopeGraph already knows all module-level visibility.
   Create a mutable NameRegistry that can intern additional binding
   names and string literals discovered during body parsing.

2. FOR EACH MODULE (in dependency order -- imports before importers):
   a. Lex the full .aski source
   b. Set up the active scope:
      - All names declared in this module (from ScopeGraph)
      - All names imported by this module (from ScopeGraph)
      - Variant/field/method names inherited from in-scope types/traits
   c. Parse the full file using the dialect-driven parser:
      - Push DialectKind::Aski onto the dialect stack
      - For each root-level construct, the parser:
        * Reads the delimiter + key (already known from Stage 1)
        * Matches against the ordered-choice rules in aski.synth
        * Recursively descends through dialect references
        * At each node, creates a typed Node with:
          - kind: NodeKind (from the synth rule that matched)
          - name: NameRef (looked up in NameRegistry, NOT a string)
          - children: Vec<Node> (owned, recursive)
          - span: Span { module, start, end }
        * For method bodies: parse expressions using Pratt parser
          (this part remains engine-level, not synth-driven)
        * For each @name in a body: intern as BindingName
        * For each string literal: intern as StringLiteral

3. SCOPE ENFORCEMENT DURING PARSING
   When the parser encounters a name reference:
   a. Look up the name in the active scope
   b. If not found: compile error "unknown name X in module Y"
   c. If found but not accessible (private to another module):
      compile error "X is private to module Z"
   d. If found: resolve to the appropriate NameRef variant

4. NAME RESOLUTION
   Every PascalCase identifier is resolved during parsing:
   - If it matches a known variant name -> QualifiedVariant node
   - If it matches a known type name -> TypeRef / BareName node
   - If it matches a known trait name -> relevant context node
   - If it matches nothing in scope -> compile error

   Every camelCase identifier in expression context:
   - If preceded by . -> FieldAccess or MethodCall
   - If after @ -> InstanceRef (binding)
   - Otherwise -> BareName (binding reference)

5. BUILD DATA-TREE
   The result is a single root Node whose children are the
   per-module subtrees. Each module subtree contains fully-typed,
   scope-resolved nodes with no strings (except in NameRegistry
   for deparse/codegen).
```

### D. Rust Type Definitions

```rust
// ── Source Span ──────────────────────────────────────────────────
// Every node knows which module it came from and where in the source.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub module: ModuleName,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub fn empty(module: ModuleName) -> Self {
        Span { module, start: 0, end: 0 }
    }
}

// ── Node ─────────────────────────────────────────────────────────
// The fundamental unit of the data-tree. Owned children, no IDs,
// no parent pointers, no flat arrays.

#[derive(Debug, Clone)]
pub struct Node {
    /// What kind of syntactic construct this is.
    pub kind: NodeKind,

    /// The name this node declares or references.
    /// For a Domain node: NameRef::Type(TypeName)
    /// For a Variant node: NameRef::Variant(VariantName)
    /// For a FieldAccess: NameRef::Field(FieldName)
    /// For an IntLit: NameRef::None (value is in IntValue)
    /// For a BinAdd: NameRef::Operator(Operator::Add)
    pub name: NameRef,

    /// Owned children. Order matches the synth rule's item order.
    pub children: Vec<Node>,

    /// Source position including module context.
    pub span: Span,

    /// Literal values that don't fit in NameRef.
    pub value: NodeValue,
}

/// Values that nodes can carry beyond their name reference.
#[derive(Debug, Clone)]
pub enum NodeValue {
    None,
    Int(i64),
    Float(f64),
}

impl Node {
    pub fn new(kind: NodeKind, name: NameRef, span: Span) -> Self {
        Node {
            kind,
            name,
            children: Vec::new(),
            span,
            value: NodeValue::None,
        }
    }

    pub fn with_value(kind: NodeKind, name: NameRef, span: Span, value: NodeValue) -> Self {
        Node {
            kind,
            name,
            children: Vec::new(),
            span,
            value,
        }
    }

    // ── Typed child access ──

    /// Get all children of a specific kind.
    pub fn children_of_kind(&self, kind: NodeKind) -> impl Iterator<Item = &Node> {
        self.children.iter().filter(move |c| c.kind == kind)
    }

    /// Get the first child of a specific kind.
    pub fn child_of_kind(&self, kind: NodeKind) -> Option<&Node> {
        self.children.iter().find(|c| c.kind == kind)
    }

    /// Get the name as a TypeName (panics if wrong variant).
    pub fn type_name(&self) -> TypeName {
        match self.name {
            NameRef::Type(t) => t,
            _ => panic!("expected TypeName, got {:?}", self.name),
        }
    }

    /// Get the name as a VariantName.
    pub fn variant_name(&self) -> VariantName {
        match self.name {
            NameRef::Variant(v) => v,
            _ => panic!("expected VariantName, got {:?}", self.name),
        }
    }

    /// Get the name as a FieldName.
    pub fn field_name(&self) -> FieldName {
        match self.name {
            NameRef::Field(f) => f,
            _ => panic!("expected FieldName, got {:?}", self.name),
        }
    }

    /// Get the name as a TraitName.
    pub fn trait_name(&self) -> TraitName {
        match self.name {
            NameRef::Trait(t) => t,
            _ => panic!("expected TraitName, got {:?}", self.name),
        }
    }

    /// Get the name as a MethodName.
    pub fn method_name(&self) -> MethodName {
        match self.name {
            NameRef::Method(m) => m,
            _ => panic!("expected MethodName, got {:?}", self.name),
        }
    }

    /// Get the name as a BindingName.
    pub fn binding_name(&self) -> BindingName {
        match self.name {
            NameRef::Binding(b) => b,
            _ => panic!("expected BindingName, got {:?}", self.name),
        }
    }
}

// ── Typed Accessor Wrappers ──────────────────────────────────────
// Zero-cost wrappers that provide field-name access to children.
// Each corresponds to a synth dialect's node structure.

/// Domain node: (DomainName Variant1 Variant2 ...)
pub struct DomainView<'a>(pub &'a Node);

impl<'a> DomainView<'a> {
    pub fn name(&self) -> TypeName { self.0.type_name() }

    pub fn variants(&self) -> impl Iterator<Item = VariantView<'a>> {
        self.0.children.iter()
            .filter(|c| matches!(c.kind,
                NodeKind::Variant | NodeKind::DataVariant | NodeKind::StructVariant))
            .map(VariantView)
    }
}

/// Variant node inside a domain.
pub struct VariantView<'a>(pub &'a Node);

impl<'a> VariantView<'a> {
    pub fn name(&self) -> VariantName { self.0.variant_name() }

    pub fn wraps(&self) -> Option<TypeName> {
        self.0.child_of_kind(NodeKind::TypeRef).map(|c| c.type_name())
    }

    pub fn struct_fields(&self) -> impl Iterator<Item = FieldView<'a>> {
        self.0.children.iter()
            .filter(|c| matches!(c.kind,
                NodeKind::TypedField | NodeKind::SelfTypedField))
            .map(FieldView)
    }
}

/// Struct node: {StructName Field1: Type1 ...}
pub struct StructView<'a>(pub &'a Node);

impl<'a> StructView<'a> {
    pub fn name(&self) -> TypeName { self.0.type_name() }

    pub fn fields(&self) -> impl Iterator<Item = FieldView<'a>> {
        self.0.children.iter()
            .filter(|c| matches!(c.kind,
                NodeKind::TypedField | NodeKind::SelfTypedField))
            .map(FieldView)
    }
}

/// Field inside a struct.
pub struct FieldView<'a>(pub &'a Node);

impl<'a> FieldView<'a> {
    pub fn name(&self) -> FieldName { self.0.field_name() }

    pub fn field_type(&self) -> Option<TypeName> {
        self.0.child_of_kind(NodeKind::TypeRef).map(|c| c.type_name())
    }
}

/// TraitDecl node: (traitName [(sig1) (sig2)])
pub struct TraitDeclView<'a>(pub &'a Node);

impl<'a> TraitDeclView<'a> {
    pub fn name(&self) -> TraitName { self.0.trait_name() }

    pub fn signatures(&self) -> impl Iterator<Item = SignatureView<'a>> {
        self.0.children_of_kind(NodeKind::SignatureBlock)
            .flat_map(|block| block.children.iter())
            .filter(|c| c.kind == NodeKind::Signature)
            .map(SignatureView)
    }
}

/// TraitImpl node: [traitName TypeName [(method1) (method2)]]
pub struct TraitImplView<'a>(pub &'a Node);

impl<'a> TraitImplView<'a> {
    pub fn trait_name(&self) -> TraitName { self.0.trait_name() }

    pub fn type_impls(&self) -> impl Iterator<Item = TypeImplView<'a>> {
        self.0.children_of_kind(NodeKind::TypeImpl).map(TypeImplView)
    }
}

/// TypeImpl: :Type [methods] inside a trait impl.
pub struct TypeImplView<'a>(pub &'a Node);

impl<'a> TypeImplView<'a> {
    pub fn type_name(&self) -> TypeName { self.0.type_name() }

    pub fn methods(&self) -> impl Iterator<Item = MethodView<'a>> {
        self.0.children_of_kind(NodeKind::Method).map(MethodView)
    }
}

/// Signature or Method node.
pub struct SignatureView<'a>(pub &'a Node);

impl<'a> SignatureView<'a> {
    pub fn name(&self) -> MethodName { self.0.method_name() }

    pub fn params(&self) -> impl Iterator<Item = ParamView<'a>> {
        self.0.children.iter()
            .filter(|c| matches!(c.kind,
                NodeKind::BorrowParam | NodeKind::MutBorrowParam |
                NodeKind::OwnedParam | NodeKind::NamedParam))
            .map(ParamView)
    }

    pub fn return_type(&self) -> Option<TypeName> {
        self.0.child_of_kind(NodeKind::ReturnType).map(|c| c.type_name())
    }
}

/// Method node (like Signature but with a body).
pub struct MethodView<'a>(pub &'a Node);

impl<'a> MethodView<'a> {
    pub fn name(&self) -> MethodName { self.0.method_name() }

    pub fn params(&self) -> impl Iterator<Item = ParamView<'a>> {
        self.0.children.iter()
            .filter(|c| matches!(c.kind,
                NodeKind::BorrowParam | NodeKind::MutBorrowParam |
                NodeKind::OwnedParam | NodeKind::NamedParam))
            .map(ParamView)
    }

    pub fn return_type(&self) -> Option<TypeName> {
        self.0.child_of_kind(NodeKind::ReturnType).map(|c| c.type_name())
    }

    pub fn body(&self) -> Option<&'a Node> {
        self.0.children.iter().find(|c| matches!(c.kind,
            NodeKind::Block | NodeKind::MatchBody | NodeKind::TailBlock))
    }
}

/// Param node (all four kinds).
pub struct ParamView<'a>(pub &'a Node);

impl<'a> ParamView<'a> {
    pub fn kind(&self) -> NodeKind { self.0.kind }

    pub fn name(&self) -> NameRef { self.0.name }

    pub fn explicit_type(&self) -> Option<TypeName> {
        self.0.child_of_kind(NodeKind::TypeRef).map(|c| c.type_name())
    }

    pub fn borrow(&self) -> ParamBorrow {
        match self.0.kind {
            NodeKind::BorrowParam => ParamBorrow::Immutable,
            NodeKind::MutBorrowParam => ParamBorrow::Mutable,
            NodeKind::OwnedParam | NodeKind::NamedParam => ParamBorrow::Owned,
            _ => ParamBorrow::Owned,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParamBorrow {
    Owned,
    Immutable,
    Mutable,
}

// ── Snapshot for Backtracking ────────────────────────────────────
// With tree-structured nodes, backtracking is simpler: we track
// the children count of the current parent, and truncate on failure.

pub struct ParseSnapshot {
    /// Number of children the parent node had before this attempt.
    pub parent_children: usize,

    /// Dialect stack depth.
    pub dialect_depth: usize,

    /// NameRegistry lengths for rollback (only binding_names and
    /// literal_strings can grow during Stage 2).
    pub binding_count: usize,
    pub literal_count: usize,
}
```

### E. How Scope Works in Stage 2

**During expression parsing:**

Stage 2 maintains a scope stack. Each method body opens a new scope.

```rust
pub struct ActiveScope {
    /// Module-level names (from ScopeGraph, inherited).
    pub module_names: ModuleScope,

    /// Method-local bindings (grow as @name allocations are parsed).
    pub local_bindings: Vec<BindingName>,

    /// Parameter names (from the method's params).
    pub param_bindings: Vec<BindingName>,
}
```

When the parser encounters `@name`:
1. Check `param_bindings` -- is it a parameter?
2. Check `local_bindings` -- is it a previously allocated local?
3. If neither, check module-level scope for instances.
4. If none match, it's a new allocation (if in allocation position)
   or a compile error (if in expression position).

When the parser encounters `PascalIdent`:
1. Check module scope for variant names -> QualifiedVariant
2. Check module scope for type names -> TypeRef
3. Check imports for externally-visible names
4. If none match, compile error.

When the parser encounters `.name`:
1. Check module scope for field names on the receiver type
2. Check module scope for method names on the receiver's traits
3. If none match, compile error.

### F. What Current Code Gets Replaced

| Current file | Disposition |
|-------------|-------------|
| `engine/aski_world.rs` | **Eliminated entirely.** ParseNode, ParseChild, string registries, id counters, snapshot/restore -- all gone. Replaced by Node + ParseSnapshot. |
| `engine/parse_item.rs` | **Rewritten.** Same logic but produces `Node` instead of `ParseNode`. `make_node(constructor, key)` -> `Node::new(NodeKind, NameRef)`. No strings. |
| `engine/parse_dialect.rs` | **Rewritten.** `dialect_stack: Vec<DialectKind>` instead of `Vec<String>`. `dialects.get(kind)` instead of `HashMap::get`. |
| `engine/parse_expr.rs` | **Rewritten.** Same Pratt parser logic but produces `Node` with typed names. `make_node("BinOp", "+")` -> `Node::new(NodeKind::BinAdd, NameRef::Operator(Operator::Add))`. |
| `engine/parse.rs` | **Rewritten.** Entry point now takes `SynthOutput` and produces `DataTree`. |
| `engine/register.rs` | **Eliminated.** Registration happened in Stage 1. |
| `engine/tokens.rs` | **Kept** (token reader is unchanged). |
| `engine/lower.rs` | **Eliminated.** Stage 2 produces what lower.rs used to produce (typed tree), and Stage 3 replaces the lowering to Sema. |

### G. Self-Hosting

```aski
;; aski-compiler.aski -- Stage 2

{aski-compiler DataTree Node}

(NodeKind
  Root Module Domain TraitDecl TraitImpl Struct Const Ffi Process
  Variant DataVariant StructVariant
  TypedField SelfTypedField
  SignatureBlock Signature TypeImpl Method
  BorrowParam MutBorrowParam OwnedParam NamedParam
  Block TailBlock MatchBody
  EarlyReturn LoopBlock Iteration MutationStmt AllocationStmt ExprStatement
  TypedAlloc InitAlloc BareAlloc
  MethodMut TypeMut InitMut
  ConditionalLoop InfiniteLoop
  MatchArm
  VariantBindPattern VariantPattern LiteralPattern
  BinOr BinAnd BinEq BinNotEq BinLt BinGt BinLtEq BinGtEq
  BinAdd BinSub BinMul BinMod
  FieldAccess MethodCall TryUnwrap
  InstanceRef QualifiedVariant BareName IntLit FloatLit StringLit
  Group InlineEval MatchExpr LoopExpr StructConstruct
  ReturnType TypeRef Export Import MatchTarget PatternBind)

(NameRef
  (Type TypeName) (Variant VariantName) (Field FieldName)
  (Trait TraitName) (Method MethodName) (Module ModuleName)
  (Binding BindingName) (Literal StringLiteral) (Op Operator)
  None)

{Span Module: ModuleName Start: U32 End: U32}

{Node
  Kind: NodeKind
  Name: NameRef
  Children: Vec<Node>
  Span: Span
  Value: NodeValue}

{DataTree
  Root: Node
  Names: NameRegistry
  Scope: ScopeGraph}
```

---

## Stage 3: Sema Compiler

### A. Input

**Data received from Stage 2:**
- `DataTree` containing:
  - Fully-typed root `Node` with all modules' parse trees
  - `NameRegistry` with all interned names
  - `ScopeGraph` (for module metadata)

### B. Output

Two files:
1. **`.sema`** -- the pure binary artifact (rkyv-serialized `Sema` struct)
2. **`.aski-table.sema`** -- the name projection (rkyv-serialized `AskiNameTable`)

```rust
/// Stage 3 output.
pub struct SemaOutput {
    /// The pure binary world. No strings.
    pub sema: Sema,

    /// The aski name table. Strings are a projection, not the source of truth.
    pub name_table: AskiNameTable,
}
```

### C. Algorithm

```
1. INITIALIZE
   Create empty Sema with default ExprArena.
   The NameRegistry from Stage 2 is the source for the AskiNameTable.

2. WALK THE DATA-TREE
   Traverse root.children (module-level constructs) in order.
   For each node, match on node.kind:

   NodeKind::Module ->
     Record SemaModule { name: node.module_name(), is_main, declaration_order }
     (declaration_order is filled as we process children)

   NodeKind::Domain ->
     let type_name = node.type_name()
     Push SemaType { name: type_name, form: SemaTypeForm::Domain }
     For each variant child:
       let variant_name = child.variant_name()
       let ordinal = enumeration index
       let wraps = match child.kind:
         DataVariant -> Some(child.child_of_kind(TypeRef).type_name())
         StructVariant -> Some(synthesized struct TypeName)
         Variant -> None
       Push SemaVariant { type_id: type_name, name: variant_name, ordinal, wraps }

   NodeKind::Struct ->
     let type_name = node.type_name()
     Push SemaType { name: type_name, form: SemaTypeForm::Struct }
     For each field child:
       let field_name = child.field_name()
       let field_type = child.child_of_kind(TypeRef).type_name()
         OR (for SelfTypedField) intern the field name as a type name
       Push SemaField { type_id: type_name, name: field_name, field_type, ordinal }

   NodeKind::TraitDecl ->
     let trait_name = node.trait_name()
     Walk signatures: build Vec<SemaMethodSig>
     Push SemaTraitDecl { name: trait_name, method_sigs }

   NodeKind::TraitImpl ->
     let trait_name = node.trait_name()
     For each TypeImpl child:
       let type_name = child.type_name()
       For each Method grandchild:
         Walk params -> Vec<SemaParam>
         Walk return_type -> Option<TypeName>
         Walk body -> BodyRef (via expression lowering)
         Push SemaMethod
       Push SemaTraitImpl { trait_id: trait_name, type_id: type_name, methods }

   NodeKind::Const ->
     Walk the value node -> ExprRef
     Push SemaConst { name, typ, value }

   NodeKind::Ffi ->
     For each foreign function child:
       Walk params, return type
       Push SemaFfi

   NodeKind::Process ->
     Walk body statements -> BodyRef
     Set sema.process_body = Some(body_ref)

3. EXPRESSION LOWERING (data-tree Node -> ExprArena)
   Walk expression nodes, allocating into the flat ExprArena.
   This is now TRIVIAL because the tree is already typed:

   match node.kind {
     NodeKind::IntLit => arena.alloc_expr(SemaExpr::IntLit(node.value.as_int())),
     NodeKind::FloatLit => arena.alloc_expr(SemaExpr::FloatLit(node.value.as_float())),
     NodeKind::StringLit => arena.alloc_expr(SemaExpr::StringLit(node.literal())),
     NodeKind::InstanceRef =>
       if node.name == NameRef::Binding("Self") { arena.alloc_expr(SemaExpr::SelfRef) }
       else { arena.alloc_expr(SemaExpr::InstanceRef(node.binding_name())) },
     NodeKind::QualifiedVariant => {
       // Name already resolved in Stage 2
       let domain = /* looked up from scope graph */;
       arena.alloc_expr(SemaExpr::QualifiedVariant { domain, variant: node.variant_name() })
     },
     NodeKind::BinAdd => {
       let lhs = lower_expr(&node.children[0]);
       let rhs = lower_expr(&node.children[1]);
       arena.alloc_expr(SemaExpr::BinOp { op: Operator::Add, lhs, rhs })
     },
     NodeKind::FieldAccess => {
       let object = lower_expr(&node.children[0]);
       arena.alloc_expr(SemaExpr::FieldAccess { object, field: node.field_name() })
     },
     NodeKind::MethodCall => {
       let object = lower_expr(&node.children[0]);
       let args = node.children[1..].iter().map(|c| lower_expr(c)).collect();
       arena.alloc_expr(SemaExpr::MethodCall { object, method: node.method_name(), args })
     },
     NodeKind::Group => {
       let inner = lower_expr(&node.children[0]);
       arena.alloc_expr(SemaExpr::Group(inner))
     },
     NodeKind::TryUnwrap => {
       let inner = lower_expr(&node.children[0]);
       arena.alloc_expr(SemaExpr::TryUnwrap(inner))
     },
     NodeKind::MatchExpr | NodeKind::MatchBody => {
       let target = node.child_of_kind(NodeKind::MatchTarget)
         .map(|t| lower_expr(&t.children[0]));
       let arms = node.children_of_kind(NodeKind::MatchArm)
         .map(|arm| lower_match_arm(arm))
         .collect();
       arena.alloc_expr(SemaExpr::MatchExpr { target, arms })
     },
     // ...etc for all NodeKind variants that produce expressions
   }

   Note how NONE of these branches do string matching. Every dispatch
   is on a typed enum variant. Every name access is through a typed
   ordinal. The only difference from Stage 2's tree is the
   representation: recursive Node -> flat ExprArena with ExprRef indices.

4. STATEMENT LOWERING (data-tree Node -> StmtRef)
   match node.kind {
     NodeKind::ExprStatement => {
       let expr = lower_expr(&node.children[0]);
       arena.alloc_stmt(SemaStatement::Expr(expr))
     },
     NodeKind::AllocationStmt | NodeKind::TypedAlloc | NodeKind::InitAlloc | NodeKind::BareAlloc => {
       let binding = node.binding_name();
       let typ = node.child_of_kind(NodeKind::TypeRef).map(|c| c.type_name());
       let init = node.children.iter()
         .find(|c| !matches!(c.kind, NodeKind::TypeRef))
         .map(|c| lower_expr(c));
       arena.alloc_stmt(SemaStatement::Allocation { name: binding, typ, init })
     },
     NodeKind::MutationStmt | NodeKind::MethodMut => {
       // ...similar typed dispatch
     },
     NodeKind::Iteration => {
       let source = lower_expr(&node.children[0]);
       let body = node.children[1..].iter()
         .flat_map(|c| /* walk body */)
         .collect();
       arena.alloc_stmt(SemaStatement::Iteration { source, body })
     },
     // ...etc
   }

5. BUILD NAME TABLE
   Copy NameRegistry strings into AskiNameTable.
   Copy module exports from ScopeGraph.

6. SERIALIZE
   rkyv::to_bytes(&sema) -> .sema file
   rkyv::to_bytes(&name_table) -> .aski-table.sema file
```

### D. Rust Type Definitions

The Sema types are **unchanged** from current `sema.rs`. That's the whole point:
Stage 3 produces exactly the same binary format. The difference is HOW it
gets there (typed tree walk instead of string-matching tree walk).

```rust
// These are IDENTICAL to current sema.rs -- kept for reference.
// See sema.rs for the full definitions.

pub struct Sema {
    pub types: Vec<SemaType>,
    pub variants: Vec<SemaVariant>,
    pub fields: Vec<SemaField>,
    pub trait_decls: Vec<SemaTraitDecl>,
    pub trait_impls: Vec<SemaTraitImpl>,
    pub ffi_entries: Vec<SemaFfi>,
    pub constants: Vec<SemaConst>,
    pub process_body: Option<BodyRef>,
    pub modules: Vec<SemaModule>,
    pub arena: ExprArena,
}

pub struct AskiNameTable {
    pub type_names: Vec<String>,
    pub variant_names: Vec<String>,
    pub field_names: Vec<String>,
    pub trait_names: Vec<String>,
    pub method_names: Vec<String>,
    pub module_names: Vec<String>,
    pub literal_strings: Vec<String>,
    pub binding_names: Vec<String>,
    pub exports: Vec<String>,
}

// ExprArena, SemaExpr, SemaStatement, SemaBody, SemaMatchArm,
// SemaPattern -- all unchanged.
```

**New type for Stage 3: the tree walker.**

```rust
/// Stage 3 context: walks DataTree, produces Sema.
pub struct SemaCompiler<'a> {
    /// The data-tree from Stage 2.
    tree: &'a DataTree,

    /// The Sema being built.
    sema: Sema,

    /// Declaration order tracking (per module).
    decl_order: Vec<SemaDeclarationRef>,
}

impl<'a> SemaCompiler<'a> {
    pub fn compile(tree: &'a DataTree) -> SemaOutput {
        let mut compiler = SemaCompiler {
            tree,
            sema: Sema::default(),
            decl_order: Vec::new(),
        };

        // Walk root children
        for child in &tree.root.children {
            compiler.lower_node(child);
        }

        // Build name table from registry
        let name_table = AskiNameTable {
            type_names: tree.names.type_names.clone(),
            variant_names: tree.names.variant_names.clone(),
            field_names: tree.names.field_names.clone(),
            trait_names: tree.names.trait_names.clone(),
            method_names: tree.names.method_names.clone(),
            module_names: tree.names.module_names.clone(),
            literal_strings: tree.names.literal_strings.clone(),
            binding_names: tree.names.binding_names.clone(),
            exports: tree.scope.modules.iter()
                .flat_map(|m| m.exports.iter())
                .filter_map(|nr| match nr {
                    NameRef::Type(t) => Some(tree.names.resolve_type(*t).to_string()),
                    NameRef::Trait(t) => Some(tree.names.resolve_trait(*t).to_string()),
                    _ => None,
                })
                .collect(),
        };

        SemaOutput {
            sema: compiler.sema,
            name_table,
        }
    }

    fn lower_node(&mut self, node: &Node) {
        match node.kind {
            NodeKind::Domain => self.lower_domain(node),
            NodeKind::Struct => self.lower_struct(node),
            NodeKind::TraitDecl => self.lower_trait_decl(node),
            NodeKind::TraitImpl => self.lower_trait_impl(node),
            NodeKind::Const => self.lower_const(node),
            NodeKind::Ffi => self.lower_ffi(node),
            NodeKind::Process => self.lower_process(node),
            NodeKind::Module => self.lower_module(node),
            _ => {} // non-root nodes handled by their parent's lowering
        }
    }

    fn lower_domain(&mut self, node: &Node) {
        let type_name = node.type_name();
        let idx = self.sema.types.len();
        self.sema.types.push(SemaType {
            name: type_name,
            form: SemaTypeForm::Domain,
        });
        self.decl_order.push(SemaDeclarationRef::Type(idx as u32));

        let view = DomainView(node);
        for (i, variant) in view.variants().enumerate() {
            let wraps = match variant.0.kind {
                NodeKind::DataVariant => variant.wraps(),
                NodeKind::StructVariant => {
                    // Synthesize struct type for struct-variant
                    let struct_name = /* compose from domain + variant name */;
                    // ... lower the struct fields ...
                    Some(struct_name)
                }
                _ => None,
            };
            self.sema.variants.push(SemaVariant {
                type_id: type_name,
                name: variant.name(),
                ordinal: i as u32,
                wraps,
            });
        }
    }

    fn lower_struct(&mut self, node: &Node) {
        let type_name = node.type_name();
        let idx = self.sema.types.len();
        self.sema.types.push(SemaType {
            name: type_name,
            form: SemaTypeForm::Struct,
        });
        self.decl_order.push(SemaDeclarationRef::Type(idx as u32));

        let view = StructView(node);
        for (i, field) in view.fields().enumerate() {
            let field_type = field.field_type()
                .unwrap_or_else(|| {
                    // Self-typed field: field name IS the type name.
                    // Look up in NameRegistry.
                    self.tree.names.intern_type(
                        self.tree.names.resolve_field(field.name())
                    )
                });
            self.sema.fields.push(SemaField {
                type_id: type_name,
                name: field.name(),
                field_type,
                ordinal: i as u32,
            });
        }
    }

    fn lower_expr(&mut self, node: &Node) -> ExprRef {
        match node.kind {
            NodeKind::IntLit => {
                let v = match node.value {
                    NodeValue::Int(n) => n,
                    _ => 0,
                };
                self.sema.arena.alloc_expr(SemaExpr::IntLit(v))
            }
            NodeKind::FloatLit => {
                let v = match node.value {
                    NodeValue::Float(f) => f,
                    _ => 0.0,
                };
                self.sema.arena.alloc_expr(SemaExpr::FloatLit(v))
            }
            NodeKind::StringLit => {
                match node.name {
                    NameRef::Literal(s) => self.sema.arena.alloc_expr(SemaExpr::StringLit(s)),
                    _ => self.sema.arena.alloc_expr(SemaExpr::StringLit(StringLiteral(0))),
                }
            }
            NodeKind::InstanceRef => {
                match node.name {
                    NameRef::Binding(b) => {
                        // Check for Self
                        if self.tree.names.resolve_binding(b) == "Self" {
                            self.sema.arena.alloc_expr(SemaExpr::SelfRef)
                        } else {
                            self.sema.arena.alloc_expr(SemaExpr::InstanceRef(b))
                        }
                    }
                    _ => self.sema.arena.alloc_expr(SemaExpr::SelfRef),
                }
            }
            NodeKind::QualifiedVariant => {
                // Domain already resolved during Stage 2 scope enforcement
                let variant = node.variant_name();
                let domain = self.resolve_variant_domain(variant);
                self.sema.arena.alloc_expr(SemaExpr::QualifiedVariant { domain, variant })
            }
            NodeKind::BareName => {
                let binding = node.binding_name();
                self.sema.arena.alloc_expr(SemaExpr::BareName(binding))
            }
            NodeKind::BinAdd | NodeKind::BinSub | NodeKind::BinMul |
            NodeKind::BinMod | NodeKind::BinEq | NodeKind::BinNotEq |
            NodeKind::BinLt | NodeKind::BinGt | NodeKind::BinLtEq |
            NodeKind::BinGtEq | NodeKind::BinAnd | NodeKind::BinOr => {
                let op = match node.kind {
                    NodeKind::BinAdd => Operator::Add,
                    NodeKind::BinSub => Operator::Sub,
                    NodeKind::BinMul => Operator::Mul,
                    NodeKind::BinMod => Operator::Mod,
                    NodeKind::BinEq => Operator::Eq,
                    NodeKind::BinNotEq => Operator::NotEq,
                    NodeKind::BinLt => Operator::Lt,
                    NodeKind::BinGt => Operator::Gt,
                    NodeKind::BinLtEq => Operator::LtEq,
                    NodeKind::BinGtEq => Operator::GtEq,
                    NodeKind::BinAnd => Operator::And,
                    NodeKind::BinOr => Operator::Or,
                    _ => unreachable!(),
                };
                let lhs = self.lower_expr(&node.children[0]);
                let rhs = self.lower_expr(&node.children[1]);
                self.sema.arena.alloc_expr(SemaExpr::BinOp { op, lhs, rhs })
            }
            NodeKind::FieldAccess => {
                let object = self.lower_expr(&node.children[0]);
                let field = node.field_name();
                self.sema.arena.alloc_expr(SemaExpr::FieldAccess { object, field })
            }
            NodeKind::MethodCall => {
                let object = self.lower_expr(&node.children[0]);
                let method = node.method_name();
                let args: Vec<ExprRef> = node.children[1..].iter()
                    .map(|c| self.lower_expr(c))
                    .collect();
                self.sema.arena.alloc_expr(SemaExpr::MethodCall { object, method, args })
            }
            NodeKind::Group => {
                let inner = self.lower_expr(&node.children[0]);
                self.sema.arena.alloc_expr(SemaExpr::Group(inner))
            }
            NodeKind::TryUnwrap => {
                let inner = self.lower_expr(&node.children[0]);
                self.sema.arena.alloc_expr(SemaExpr::TryUnwrap(inner))
            }
            NodeKind::InlineEval => {
                let stmts: Vec<StmtRef> = node.children.iter()
                    .map(|c| self.lower_stmt(c))
                    .collect();
                self.sema.arena.alloc_expr(SemaExpr::InlineEval(stmts))
            }
            NodeKind::StructConstruct => {
                let type_name = node.type_name();
                let fields: Vec<(FieldName, ExprRef)> = node.children.iter()
                    .map(|field_node| {
                        let name = field_node.field_name();
                        let value = self.lower_expr(&field_node.children[0]);
                        (name, value)
                    })
                    .collect();
                self.sema.arena.alloc_expr(SemaExpr::StructConstruct { type_name, fields })
            }
            NodeKind::MatchExpr | NodeKind::MatchBody => {
                let target = node.child_of_kind(NodeKind::MatchTarget)
                    .map(|t| self.lower_expr(&t.children[0]));
                let arms: Vec<u32> = node.children_of_kind(NodeKind::MatchArm)
                    .map(|arm| self.lower_match_arm(arm))
                    .collect();
                self.sema.arena.alloc_expr(SemaExpr::MatchExpr { target, arms })
            }
            _ => {
                // Fallback for unexpected kinds
                self.sema.arena.alloc_expr(SemaExpr::IntLit(0))
            }
        }
    }

    fn lower_stmt(&mut self, node: &Node) -> StmtRef {
        match node.kind {
            NodeKind::ExprStatement => {
                let expr = self.lower_expr(&node.children[0]);
                self.sema.arena.alloc_stmt(SemaStatement::Expr(expr))
            }
            NodeKind::EarlyReturn => {
                let inner = self.lower_expr(&node.children[0]);
                let ret = self.sema.arena.alloc_expr(SemaExpr::Return(inner));
                self.sema.arena.alloc_stmt(SemaStatement::Expr(ret))
            }
            NodeKind::AllocationStmt | NodeKind::TypedAlloc |
            NodeKind::InitAlloc | NodeKind::BareAlloc => {
                let binding = node.binding_name();
                let typ = node.child_of_kind(NodeKind::TypeRef).map(|c| c.type_name());
                let init = node.children.iter()
                    .find(|c| c.kind != NodeKind::TypeRef)
                    .map(|c| self.lower_expr(c));
                self.sema.arena.alloc_stmt(SemaStatement::Allocation {
                    name: binding, typ, init,
                })
            }
            NodeKind::MutationStmt | NodeKind::TypeMut | NodeKind::InitMut => {
                let binding = node.binding_name();
                let typ = node.child_of_kind(NodeKind::TypeRef).map(|c| c.type_name());
                let init = node.children.iter()
                    .find(|c| c.kind != NodeKind::TypeRef)
                    .map(|c| self.lower_expr(c));
                self.sema.arena.alloc_stmt(SemaStatement::MutAllocation {
                    name: binding, typ, init,
                })
            }
            NodeKind::MethodMut => {
                let binding = node.binding_name();
                let method_node = &node.children[0];
                let method = method_node.method_name();
                let args: Vec<ExprRef> = node.children[1..].iter()
                    .map(|c| self.lower_expr(c))
                    .collect();
                self.sema.arena.alloc_stmt(SemaStatement::Mutation {
                    target: binding, method, args,
                })
            }
            NodeKind::Iteration => {
                let source = self.lower_expr(&node.children[0]);
                let body_stmts: Vec<StmtRef> = node.children[1..].iter()
                    .flat_map(|c| match c.kind {
                        NodeKind::Block => c.children.iter().map(|s| self.lower_stmt(s)).collect::<Vec<_>>(),
                        _ => vec![self.lower_stmt(c)],
                    })
                    .collect();
                self.sema.arena.alloc_stmt(SemaStatement::Iteration {
                    source, body: body_stmts,
                })
            }
            NodeKind::LoopBlock | NodeKind::ConditionalLoop | NodeKind::InfiniteLoop => {
                let body_stmts: Vec<StmtRef> = node.children.iter()
                    .filter(|c| matches!(c.kind, NodeKind::Block))
                    .flat_map(|c| c.children.iter())
                    .map(|c| self.lower_stmt(c))
                    .collect();
                self.sema.arena.alloc_stmt(SemaStatement::Loop(body_stmts))
            }
            _ => {
                let expr = self.lower_expr(node);
                self.sema.arena.alloc_stmt(SemaStatement::Expr(expr))
            }
        }
    }

    fn lower_match_arm(&mut self, arm: &Node) -> u32 {
        let mut patterns = Vec::new();
        let pattern_node = arm.child_of_kind(NodeKind::VariantPattern)
            .or_else(|| arm.child_of_kind(NodeKind::VariantBindPattern))
            .or_else(|| arm.child_of_kind(NodeKind::LiteralPattern));

        // Walk pattern children
        for child in &arm.children {
            match child.kind {
                NodeKind::VariantPattern => {
                    patterns.push(SemaPattern::Variant(child.variant_name()));
                }
                NodeKind::VariantBindPattern => {
                    let variant = child.variant_name();
                    let binding = child.children.iter()
                        .find(|c| c.kind == NodeKind::PatternBind)
                        .map(|c| c.binding_name())
                        .unwrap_or(BindingName(0));
                    patterns.push(SemaPattern::VariantBind(variant, binding));
                }
                NodeKind::LiteralPattern => {
                    match child.name {
                        NameRef::Literal(s) => patterns.push(SemaPattern::StringLit(s)),
                        _ => patterns.push(SemaPattern::Wildcard),
                    }
                }
                _ => {} // skip non-pattern children (the result expr)
            }
        }

        // Last non-pattern child is the result expression
        let result = arm.children.last()
            .filter(|c| !matches!(c.kind,
                NodeKind::VariantPattern | NodeKind::VariantBindPattern | NodeKind::LiteralPattern))
            .map(|c| self.lower_expr(c))
            .unwrap_or_else(|| self.sema.arena.alloc_expr(SemaExpr::IntLit(0)));

        self.sema.arena.alloc_match_arm(SemaMatchArm { patterns, result })
    }

    fn lower_body(&mut self, node: &Node) -> BodyRef {
        match node.kind {
            NodeKind::Block | NodeKind::TailBlock => {
                let stmts: Vec<StmtRef> = node.children.iter()
                    .map(|c| self.lower_stmt(c))
                    .collect();
                self.sema.arena.alloc_body(SemaBody::Block(stmts))
            }
            NodeKind::MatchBody => {
                let target = node.child_of_kind(NodeKind::MatchTarget)
                    .map(|t| self.lower_expr(&t.children[0]));
                let arms: Vec<u32> = node.children_of_kind(NodeKind::MatchArm)
                    .map(|arm| self.lower_match_arm(arm))
                    .collect();
                self.sema.arena.alloc_body(SemaBody::MatchBody { target, arms })
            }
            _ => self.sema.arena.alloc_body(SemaBody::Empty),
        }
    }

    // ...lower_trait_decl, lower_trait_impl, lower_const, lower_ffi,
    // lower_process, lower_module follow the same pattern:
    // match on NodeKind, access typed children, build Sema structs.
}
```

### E. How Scope Works in Stage 3

Stage 3 does NOT do scope checking. Scope was fully enforced in Stage 2.
Every name reference in the DataTree is already resolved to a valid
ordinal. Stage 3 trusts the tree.

The only scope-related work in Stage 3 is copying module export lists
from the ScopeGraph into the AskiNameTable's `exports` field.

### F. What Current Code Gets Replaced

| Current file | Disposition |
|-------------|-------------|
| `engine/lower.rs` | **Replaced entirely** by `sema_compiler/mod.rs`. Same output (Sema struct), completely different implementation. 648 lines of string-matching tree walk -> ~400 lines of typed enum dispatch. |
| `engine/sema.rs` | **Kept.** The Sema struct and all its types are unchanged. The ordinal types, ExprArena, SemaExpr, etc. are the canonical output format. |
| `engine/codegen.rs` | **Kept** (reads Sema + ResolveName, unchanged). |
| `engine/deparse.rs` | **Rewritten.** Currently matches on `constructor.as_str()`. With Stage 2's DataTree available, deparse walks Node with `match node.kind`. |
| `engine/sema_tests.rs` | **Updated.** Tests now construct DataTree nodes instead of AskiWorld parse nodes. |

### G. Self-Hosting

```aski
;; sema-compiler.aski -- Stage 3

{sema-compiler SemaOutput SemaCompiler}

;; SemaCompiler takes a DataTree, produces Sema + AskiNameTable.
;; This is mechanical: tree walk -> flat arena.
;; Every method is a match on NodeKind.

(compile [(compile @tree DataTree SemaOutput [
  ;; walk tree.root.children, dispatch on kind
  ;; allocate into arena
  ;; build name table from registry
])])
```

---

## Pipeline Orchestration

```rust
/// The three-stage pipeline. Replaces AskiCompiler.
pub struct Pipeline {
    pub synth_dir: String,
}

impl Pipeline {
    /// Run the full pipeline: .synth + .aski -> .sema + .aski-table.sema
    pub fn compile(&self, aski_files: &[String]) -> Result<SemaOutput, PipelineError> {
        // Stage 1: Synth compiler
        let synth_output = self.stage1_synth(aski_files)?;

        // Stage 2: Aski compiler
        let data_tree = self.stage2_aski(&synth_output, aski_files)?;

        // Stage 3: Sema compiler
        let sema_output = self.stage3_sema(&data_tree);

        Ok(sema_output)
    }

    fn stage1_synth(&self, aski_files: &[String]) -> Result<SynthOutput, PipelineError> {
        // 1. Load all .synth files from synth_dir
        let dialect_table = load_dialect_table(&self.synth_dir)?;

        // 2. Scan .aski headers: module blocks, declaration signatures
        let mut names = NameRegistry::default();
        let mut scope = ScopeGraph::default();

        for file in aski_files {
            let source = std::fs::read_to_string(file)?;
            scan_header(&source, file, &dialect_table, &mut names, &mut scope)?;
        }

        // 3. Validate cross-module imports
        scope.validate(&names)?;

        Ok(SynthOutput { names, dialects: dialect_table, scope })
    }

    fn stage2_aski(
        &self,
        synth: &SynthOutput,
        aski_files: &[String],
    ) -> Result<DataTree, PipelineError> {
        let mut names = synth.names.clone(); // Stage 2 may add bindings + literals
        let mut root = Node::new(NodeKind::Root, NameRef::None, Span::empty(ModuleName(0)));

        for file in aski_files {
            let source = std::fs::read_to_string(file)?;
            let module_scope = synth.scope.module_for_file(file);
            let module_tree = parse_module(
                &source,
                file,
                &synth.dialects,
                &mut names,
                module_scope,
            )?;
            root.children.push(module_tree);
        }

        Ok(DataTree {
            root,
            binding_names: Vec::new(), // populated during parsing
            extra_literals: Vec::new(),
            names,
            scope: synth.scope.clone(),
        })
    }

    fn stage3_sema(&self, tree: &DataTree) -> SemaOutput {
        SemaCompiler::compile(tree)
    }
}

#[derive(Debug)]
pub enum PipelineError {
    Io(std::io::Error),
    SynthLoad(String),
    HeaderScan(String),
    ScopeValidation(String),
    Parse(String),
}
```

---

## Data Flow Summary

```
                    Stage 1                    Stage 2                    Stage 3
                 (Synth Compiler)           (Aski Compiler)           (Sema Compiler)

Input:          .synth files              SynthOutput                DataTree
                .aski headers             .aski full source          (typed tree)

Reads:          Dialect definitions       Method bodies              Nothing new
                Module blocks             Expression trees
                Declaration sigs          Match arms

Produces:       NameRegistry              Node tree                  Sema (rkyv)
                (TypeName x N)            (NodeKind + NameRef)       AskiNameTable (rkyv)
                (VariantName x N)         (owned children)
                (FieldName x N)           (Span per node)
                DialectTable              BindingName additions
                ScopeGraph                StringLiteral additions

Validates:      Import/export             Name resolution            (trusts Stage 2)
                consistency               Scope enforcement

Touches:        synth/loader.rs           parse_item.rs (rewrite)    lower.rs (replace)
                NEW header_scan.rs        parse_dialect.rs (rewrite) sema.rs (keep)
                NEW scope_graph.rs        parse_expr.rs (rewrite)
                NEW name_registry.rs      parse.rs (rewrite)

Eliminates:     register.rs              aski_world.rs
                                         ParseNode
                                         ParseChild
                                         i64 id counters
                                         String constructors
                                         String keys
                                         HashMap<String, Dialect>
                                         Vec<String> registries

String count:    NameRegistry only         BindingName strings        AskiNameTable only
                 (interning layer)         StringLiteral strings      (output projection)
                                           (interned during parse)

Integer abuse:   Zero                      Zero                       Zero
                 (all typed ordinals)      (all typed ordinals)       (all enum discriminants)
```

---

## What Changes For Each Current File

| File | Lines | Stage | Action |
|------|-------|-------|--------|
| `synth/loader.rs` | 468 | 1 | Keep (hardcoded synth parser stays) |
| `synth/types.rs` | 134 | 1 | Modify: Dialect.name -> Dialect.kind: DialectKind |
| `engine/sema.rs` | 469 | 3 | Keep (canonical binary format, unchanged) |
| `engine/aski_world.rs` | 286 | - | Delete entirely |
| `engine/register.rs` | 38 | - | Delete entirely |
| `engine/lower.rs` | 648 | 3 | Replace with SemaCompiler |
| `engine/parse.rs` | 170 | 1+2 | Split: headers -> Stage 1, bodies -> Stage 2 |
| `engine/parse_item.rs` | 295 | 2 | Rewrite: String nodes -> typed Nodes |
| `engine/parse_dialect.rs` | 203 | 2 | Rewrite: String dialect stack -> DialectKind stack |
| `engine/parse_expr.rs` | 510 | 2 | Rewrite: String nodes -> typed Nodes |
| `engine/compiler.rs` | 102 | - | Replace with Pipeline |
| `engine/codegen.rs` | ? | - | Keep (reads Sema, unchanged) |
| `engine/deparse.rs` | ? | - | Rewrite: constructor strings -> NodeKind match |
| `engine/tokens.rs` | ? | - | Keep (token reader unchanged) |

**New files:**
| File | Stage | Purpose |
|------|-------|---------|
| `synth_compiler/mod.rs` | 1 | SynthOutput + orchestration |
| `synth_compiler/name_registry.rs` | 1 | NameRegistry (replaces NameInterner) |
| `synth_compiler/scope_graph.rs` | 1 | ScopeGraph + ModuleScope + validation |
| `synth_compiler/header_scan.rs` | 1 | .aski header-only parsing |
| `synth_compiler/dialect_kind.rs` | 1 | DialectKind enum + DialectTable |
| `synth_compiler/node_kind.rs` | 1 | NodeKind enum (all variants) |
| `aski_compiler/mod.rs` | 2 | DataTree + full parsing orchestration |
| `aski_compiler/node.rs` | 2 | Node, NodeValue, Span, NameRef |
| `aski_compiler/views.rs` | 2 | Typed accessor wrappers |
| `aski_compiler/scope.rs` | 2 | ActiveScope for body parsing |
| `sema_compiler/mod.rs` | 3 | SemaCompiler: DataTree -> Sema |
| `pipeline.rs` | - | Pipeline: all three stages |

**Total: 6 files deleted/replaced, 6 files modified, 12 new files.**
