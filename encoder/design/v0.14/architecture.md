# Bootstrap Architecture: AskiWorld / SemaWorld

## The Three Representations

```
aski text          AskiWorld              SemaWorld             Sema
(human)            (parsing state)        (typed relations)     (rkyv binary)

"Element           ParseNode{             SemaType{             [0x00 0x01
 (Fire             ctor: Domain           Name: TypeName(0)      0x00 0x00
  Earth)"          text: Element          Form: Domain}          ...]
                   children: [...]}
                                          SemaVariant{
                   ParseNode{             TypeId: TypeName(0)
                   ctor: UnitVariant      Name: VariantName(0)
                   text: Fire}            Ordinal: 0}
```

| Layer | Contains | Strings? | Sized? | Purpose |
|-------|----------|----------|--------|---------|
| aski text | source code | yes | N/A | human I/O |
| AskiWorld | parse state + name registries | yes | no | parsing state machine |
| SemaWorld | typed relations + name domains | generated code only | yes | canonical form |
| Sema | rkyv bytes | none | yes | artifact |


## The Pipeline

```
         parse              lower              rkyv
text ────────--> AskiWorld ────────--> SemaWorld ────--> Sema
text <-────────             <-────────
       deparse               raise
                                     ────────--> Rust source
                                       codegen
```

### Parse: text --> AskiWorld

AskiWorld IS the parser. It reads tokens directly and resolves what each
token means from its context stack + name registries. No PEG, no ordered
choice, no backtracking for structural parsing. When AskiWorld sees `(`
it checks its context and knows immediately whether it's a domain variant
list, match arm pattern, call args, or grouped expression.

Grammar rules registered in AskiWorld provide the extension mechanism —
user-defined syntax grows the parser at parse time. Expression parsing
uses a Pratt parser with operator precedence from config.

### Lower: AskiWorld --> SemaWorld

Walk AskiWorld.ParseNodes, build SemaWorld relations.
Each ParseNode.Constructor maps to a SemaWorld relation insert.
This is a clean tree walk — one match arm per constructor, ~300 lines.
Name domains (TypeName, VariantName, etc.) are generated during lowering.

### Codegen: SemaWorld --> Rust source

Read SemaWorld relations, emit Rust text.
Two backends: `emit/rust.rs` and `emit/aski.rs` (deparse).
Both read the same SemaWorld — neither is special.

### Raise: SemaWorld --> AskiWorld

Reverse of lowering — walk SemaWorld relations, build ParseNodes.
Uses `.toStr()` on name domain variants to recover text.

### Deparse: AskiWorld --> text

Walk ParseNodes, emit canonical aski text.
Uses module data to recreate file structure.
This is the grammar rules read backwards — each constructor has a text template.

### Round-Trip Verification

```
text1 --> parse --> lower --> raise --> deparse --> text2
assert: parse(text1).sema_world == parse(text2).sema_world
```

If round-trip succeeds, both directions are correct.
The bootstrap `askic` binary supports `--verify` for this.


## AskiWorld

```rust
pub struct AskiWorld {
    // -- Parsing state (transient, snapshot-safe) --
    pub parse_nodes: Vec<ParseNode>,
    pub parse_children: Vec<ParseChild>,
    pub ctx_stack: Vec<CtxKind>,    // 37-variant context — every delimiter is distinct
    pub next_id: i64,

    // -- Grammar rules (grow as self-extending rules are parsed) --
    pub rules: HashMap<String, ParseRule>,

    // -- Name registries (queryable by @Variable guards) --
    pub known_types: Vec<TypeReg>,       // name, form (Domain/Struct/Alias)
    pub known_variants: Vec<VariantReg>, // name, parent_type
    pub known_structs: Vec<String>,      // struct names (subset of types)
    pub known_ffi: Vec<String>,          // FFI function names
    pub known_methods: Vec<String>,      // trait method names
    pub known_bindings: Vec<BindingReg>, // name, type, mutability, scope_depth

    // -- Module tracking --
    pub current_file: String,
    pub current_module: Option<AskiModuleState>,  // file being parsed now
    pub completed_modules: Vec<AskiModule>,       // files already parsed
}
```

### CtxKind — 37 Variants

Every structural position in aski source. Every delimiter opening AND
closing is a context transition — opening pushes, closing pops.

```rust
pub enum CtxKind {
    // Module level
    ModuleRoot, ModuleExports, ModuleImports, ModuleConstraints,
    // Item declarations
    DomainVariants, StructFields, TraitDeclBody, SignatureList,
    TraitImplBody, TypeImplBody, FfiBlock, ConstValue, GrammarRuleBody,
    // Method level
    MethodSig, MethodDef, Params,
    // Body forms
    Block, TailBlock, MatchBody,
    // Match
    MatchExpr, MatchArm, MatchArmPattern, BacktrackPattern, DestructurePattern,
    // Expression contexts
    Expr, CallArgs, StructConstruction, FieldValue, InlineEval, Group,
    // Type contexts
    TypeRef, TypeParams, TraitBound,
    // Pattern contexts
    Pattern, OrPattern,
    // Grammar (self-extending)
    GrammarArm, GrammarPattern, GrammarResult, GrammarGuard,
}
```

Each CtxKind maps to a delimiter pair and formatting rule (see Deparse section).

### Module Tracking

```rust
pub struct AskiModuleState {
    pub name: String,
    pub file_path: String,
    pub exports: Vec<String>,
    pub imports: Vec<AskiImport>,
    pub constraints: Vec<String>,
    pub item_ids: Vec<i64>,          // ParseNode IDs of items parsed so far
    pub item_order: Vec<ItemKind>,   // for canonical deparse ordering
}

pub struct AskiImport {
    pub module_name: String,
    pub items: Vec<String>,
    pub wildcard: bool,
}

pub struct AskiModule {
    // Frozen after file is fully parsed
    pub name: String,
    pub file_path: String,
    pub exports: Vec<String>,
    pub imports: Vec<AskiImport>,
    pub constraints: Vec<String>,
    pub item_ids: Vec<i64>,
    pub item_order: Vec<ItemKind>,
}
```

Module header is parsed first. Imports are resolved against completed_modules.
Name registries include imported names so guards like `@Name.isType` work
across module boundaries.

### Snapshot/Restore

```rust
pub struct AskiWorldSnapshot {
    nodes: usize, children: usize, ctx: usize,
    types: usize, variants: usize, structs: usize,
    ffi: usize, methods: usize, bindings: usize,
    next_id: i64,
}
```

### Snapshot/Restore

```rust
impl AskiWorld {
    fn snapshot(&self) -> AskiWorldSnapshot { /* save all lengths */ }
    fn restore(&mut self, snap: &AskiWorldSnapshot) { /* truncate all */ }
}
```

Snapshot/restore is only needed for expression parsing (Pratt parser
may try an operator and backtrack) and grammar extensions. Structural
parsing (items, delimiters, bodies) needs no backtracking — AskiWorld
always knows what to expect from its context stack.

### @Variable Query Methods

```rust
impl AskiWorld {
    // Pattern-bound name queries
    fn is_ffi(&self, name: &str) -> bool;
    fn is_lower_first(&self, name: &str) -> bool;
    fn is_variant(&self, name: &str) -> bool;
    fn is_type(&self, name: &str) -> bool;
    fn is_struct(&self, name: &str) -> bool;
    fn is_domain(&self, name: &str) -> bool;
    fn is_method(&self, name: &str) -> bool;
    fn is_bound(&self, name: &str) -> bool;
    fn variant_of(&self, name: &str) -> Option<&str>;

    // Implicit world variables
    fn context(&self) -> CtxKind;
    fn parent_ctx(&self) -> CtxKind;
    fn type_scope(&self) -> &str;
    fn trait_scope(&self) -> &str;
    fn depth(&self) -> i64;
}
```

These are what `@Name.isFfi`, `@Name.isVariant`, `@Context`, etc.
resolve to. For the base language, these are called directly by the
engine (not through guards). For grammar extensions, guards use them.


## SemaWorld

```rust
pub struct SemaWorld {
    // -- Typed relations (all sized, all Copy where possible) --
    pub types: Vec<SemaType>,
    pub variants: Vec<SemaVariant>,
    pub fields: Vec<SemaField>,
    pub trait_decls: Vec<SemaTraitDecl>,
    pub trait_impls: Vec<SemaTraitImpl>,
    pub methods: Vec<SemaMethod>,
    pub ffi_entries: Vec<SemaFfi>,
    pub constants: Vec<SemaConst>,
    pub modules: Vec<SemaModule>,

    // -- Name domain ordinal tables --
    // These map ordinals to/from the name domains.
    // In the generated Rust code, each domain is an enum.
    // In SemaWorld itself, names are ordinals (i64).
    pub type_names: Vec<String>,     // ordinal -> name (for raise/deparse)
    pub variant_names: Vec<String>,
    pub field_names: Vec<String>,
    pub trait_names: Vec<String>,
    pub method_names: Vec<String>,
}
```

### Name Domains (Generated)

The compiler generates Rust enums for all symbol names:

```rust
// Generated from: Element (Fire Earth) Quality (High Low) Point { X F64 Y F64 }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeName { Element, Quality, Point }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariantName { Fire, Earth, High, Low }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldName { X, Y }

impl TypeName {
    pub fn to_str(&self) -> &'static str {
        match self {
            Self::Element => "Element",
            Self::Quality => "Quality",
            Self::Point => "Point",
        }
    }
}
// ... same for VariantName, FieldName, etc.
```

### Relations (Sized)

```rust
pub struct SemaType {
    pub name: i64,      // index into type_names
    pub form: TypeForm, // Domain | Struct | Alias
}

pub struct SemaVariant {
    pub type_id: i64,   // which type
    pub name: i64,      // index into variant_names
    pub ordinal: i64,   // position within type
    pub wraps: i64,     // -1 = unit, else index into type_names
}

pub struct SemaField {
    pub type_id: i64,
    pub name: i64,      // index into field_names
    pub field_type: i64, // index into type_names
    pub ordinal: i64,
    pub borrowed: bool,
}
```

All `i64` indices. No `String`, no `Box`, no `Vec` inside relations.
Everything is fixed-size. rkyv trivial.

### String Lookup: Sema --> Aski

When transcoding from Sema (binary) back to aski text:

1. Deserialize rkyv --> SemaWorld (ordinal indices, no strings)
2. SemaWorld carries name tables: `type_names[0]` = "Element"
3. Raise: walk SemaWorld, build AskiWorld.ParseNodes using name tables
4. Deparse: walk ParseNodes, emit aski text

The name tables are populated during lowering (AskiWorld --> SemaWorld)
and serialized as part of SemaWorld. They're the only strings in Sema.

In the generated Rust code, the name tables become `to_str()` match arms.
In the Sema binary, they're stored as a string table for round-trip.

Future: version header in Sema binary for schema evolution.


## Module Data

### In AskiWorld (tracks file structure)

```rust
pub struct AskiModule {
    pub name: String,               // module name (from filename)
    pub file_path: String,          // original source path
    pub exports: Vec<String>,       // exported names
    pub imports: Vec<AskiImport>,   // imported modules
    pub constraints: Vec<String>,   // compilation constraints
    pub item_ids: Vec<i64>,         // ParseNode IDs of top-level items
}

pub struct AskiImport {
    pub module_name: String,
    pub items: Vec<String>,         // specific imported names
    pub wildcard: bool,             // import everything?
}
```

### In SemaWorld (no files, just data categorized by kind)

```rust
pub struct SemaModule {
    pub name: i64,                  // index into module_names
    pub exports: Vec<i64>,          // indices into all name tables
    pub imports: Vec<SemaImport>,
}
```

SemaWorld doesn't know about files. It knows about modules.
Each module is a logical grouping of types, traits, and methods.

When deparsing (SemaWorld --> files):
1. Raise: build AskiWorld with module data from SemaModule
2. Deparse: for each AskiModule, emit one .aski file:
   - Header: `(exports) [imports] {constraints}`
   - Body: items in definition order

This gives us:
- **Filesystem regeneration** from SemaWorld
- **Auto-formatting** (parse --> lower --> raise --> deparse = canonical format)
- **Module refactoring** (change SemaModule groupings --> new file structure)

### SemaWorld Name Categories (examples)

Given this source across two files:

```aski
;; geometry.aski
(Point Shape area)
Point { X F64 Y F64 }
Shape (Circle(F64) Rectangle { Width F64 Height F64 })
area ([area(:@Self) F64])
area [Shape [
  area(:@Self) F64 (|
    (Circle) 3.14159 * @Self * @Self
    (Rectangle) @Self.Width * @Self.Height
  |)
]]

;; elements.aski
(Element describe)
Element (Fire Earth Air Water)
describe ([describe(:@Self) String])
describe [Element [
  describe(:@Self) String (|
    (Fire) "passionate"
    (Earth) "grounded"
  |)
]]
```

SemaWorld organizes by kind, not by file:

```
type_names:    [Point, Shape, Element]
variant_names: [Circle, Rectangle, Fire, Earth, Air, Water]
field_names:   [X, Y, Width, Height]
trait_names:   [area, describe]
method_names:  [area, describe]
module_names:  [geometry, elements]

types:
  { name: 0 (Point),   form: Struct }
  { name: 1 (Shape),   form: Domain }
  { name: 2 (Element), form: Domain }

variants:
  { type_id: 1 (Shape),   name: 0 (Circle),    ordinal: 0, wraps: -1 }
  { type_id: 1 (Shape),   name: 1 (Rectangle), ordinal: 1, wraps: -1 }
  { type_id: 2 (Element), name: 2 (Fire),      ordinal: 0, wraps: -1 }
  { type_id: 2 (Element), name: 3 (Earth),     ordinal: 1, wraps: -1 }
  { type_id: 2 (Element), name: 4 (Air),       ordinal: 2, wraps: -1 }
  { type_id: 2 (Element), name: 5 (Water),     ordinal: 3, wraps: -1 }

fields:
  { type_id: 0 (Point),     name: 0 (X),      field_type: F64, ordinal: 0 }
  { type_id: 0 (Point),     name: 1 (Y),      field_type: F64, ordinal: 1 }
  { type_id: 1 (Rectangle), name: 2 (Width),   field_type: F64, ordinal: 0 }
  { type_id: 1 (Rectangle), name: 3 (Height),  field_type: F64, ordinal: 1 }

modules:
  { name: 0 (geometry), exports: [0(Point), 1(Shape), 0(area)] }
  { name: 1 (elements), exports: [2(Element), 1(describe)] }
```

No files. Just relations. Categorized by kind.
The module relations carry enough info to regenerate the files.


## Grammar Extension Guards

Guards are only needed for user-defined grammar rules (extensions).
The base language is parsed by AskiWorld directly — no guards needed.

### Guard Syntax (in extensions only)

```
[pattern / @Rest] (guard_expression) Constructor @Rest
```

The guard is a Sol-delimited aski expression evaluating to Bool.

### Guard AST (parsed by bootstrap.rs)

```rust
pub enum Guard {
    // @Name.method — bound variable query
    NameQuery { var: String, method: String },
    // @Context == Kind — implicit variable comparison
    Comparison { left: GuardValue, op: CmpOp, right: GuardValue },
    // !guard — negation
    Not(Box<Guard>),
}

pub enum GuardValue {
    Variable(String),      // @Context, @ParentCtx
    NameMethod(String, String), // @Name.isFfi
    Literal(String),       // MatchExpr, Body, etc.
}
```

### Evaluation

```rust
fn evaluate_guard(world: &AskiWorld, guard: &Guard, bindings: &Bindings) -> bool {
    match guard {
        Guard::NameQuery { var, method } => {
            let name = bindings.get(var).as_text();
            match method.as_str() {
                "isFfi"        => world.is_ffi(&name),
                "isLowerFirst" => world.is_lower_first(&name),
                "isVariant"    => world.is_variant(&name),
                "isType"       => world.is_type(&name),
                "isStruct"     => world.is_struct(&name),
                "isDomain"     => world.is_domain(&name),
                "isMethod"     => world.is_method(&name),
                "isBound"      => world.is_bound(&name),
                _ => false,
            }
        }
        Guard::Comparison { left, op, right } => {
            let l = resolve_guard_value(world, left, bindings);
            let r = resolve_guard_value(world, right, bindings);
            match op {
                CmpOp::Eq  => l == r,
                CmpOp::Neq => l != r,
            }
        }
        Guard::Not(inner) => !evaluate_guard(world, inner, bindings),
    }
}
```

This is ~50 lines. The 1087-line `dispatch_constructor` is gone.

### Guard Disambiguation: `(guard)` vs `Constructor(args)`

The grammar loader (bootstrap.rs) must distinguish between a guard `(expr)`
and a result spec `Constructor(args)`. Current `{...}` guards avoid this
because braces are unambiguous. Moving to `(...)` requires a rule:

**Guards always start with `@` (a variable reference).**
Result constructors always start with PascalCase or camelCase.

```
]  (@Name.isFfi)        Constructor @Rest   — guard: starts with @
]  Constructor(@Name)   @Rest               — result: starts with Name
]  (@Context != Match)  Constructor @Rest   — guard: starts with @
```

The bootstrap parser checks: after `]`, if next is `(` and the token
after `(` is `@`, it's a guard. Otherwise it's a result constructor.
This is unambiguous because guards always reference `@Variable` and
constructors always start with a name.


## Table-Driven Deparse

Each CtxKind maps to a delimiter pair and formatting rule.
The deparser is a ~100-line table lookup + recursive walker.

```
CtxKind              Open   Close  Separator  Indent
─────────────────────────────────────────────────────
ModuleExports        (      )      space      no
ModuleImports        [      ]      newline    yes
ModuleConstraints    {      }      space      no
DomainVariants       (      )      space      no
StructFields         {      }      space      no
TraitDeclBody        (      )      none       no
SignatureList        [      ]      space      no
TraitImplBody        [      ]      none       no
TypeImplBody         [      ]      newline    yes
FfiBlock             {|     |}     newline    yes
ConstValue           {      }      none       no
GrammarRuleBody      {      }      newline    yes
Params               (      )      space      no
Block                [      ]      newline    yes
TailBlock            [|     |]     newline    yes
MatchBody            (|     |)     newline    yes
MatchExpr            (|     |)     space      no
MatchArmPattern      (      )      space      no
BacktrackPattern     [      ]      space      no
CallArgs             (none) (none) space      no
StructConstruction   (      )      space      no
FieldValue           (      )      none       no
InlineEval           [      ]      space      no
Group                (      )      none       no
TypeParams           {      }      space      no
TraitBound           {|     |}     none       no
OrPattern            (      )      pipe       no
```

The deparser walks ParseNodes recursively. At each node:
1. Emit the node's prefix text (name, sigil, etc.)
2. Look up CtxKind → delimiter/separator/indent
3. Emit open delimiter
4. Emit children with separator
5. Emit close delimiter

This produces canonical aski formatting. No special cases.


## Core Principle: AskiWorld IS The Parser

Grammar files define PATTERNS — what tokens to match. Nothing more.
They should be dead simple.

AskiWorld is a state machine that tracks context (37 CtxKinds), knows
every type, variant, field, method, FFI function, and binding. When the
engine matches `(`, it does NOT need the grammar to decide whether it's
a Group, match arm pattern, struct construction, call args, or domain
variants. The AskiWorld already knows. The engine ASKS the AskiWorld
"what does `(` mean right now?" and the AskiWorld answers from its
context stack.

```
Engine matches tokens (grammar patterns)
     ↓
Engine asks AskiWorld what context it's in
     ↓
AskiWorld responds based on its state (ctx_stack, name registries)
     ↓
Engine creates the right node based on AskiWorld's answer
```

AskiWorld provides delimiter resolution methods:

```rust
// What does ( mean right now?
world.resolve_lparen(preceding_name) -> CtxKind

// What does [ mean right now?
world.resolve_lbracket(preceding_name) -> CtxKind

// What does { mean right now?
world.resolve_lbrace(preceding_name) -> CtxKind

// What does (| mean right now?
world.resolve_composition_open() -> CtxKind

// What does a PascalCase name mean right now?
world.resolve_pascal_name(name) -> &str  // "UnitVariant", "BareName", etc.

// Should we stop iterating?
world.is_block_closer(token_name) -> bool
```

**If you find yourself editing a .aski grammar file to fix a parsing bug,
you are doing it wrong.** Edit engine.rs or world/aski.rs instead.
The grammar should NEVER get more complex — only simpler.


## File Structure (Fresh Rewrite)

```
src/
  lib.rs                    ~5    module declarations
  lexer.rs                  ~420  Logos tokenizer (keep)
  compiler.rs               ~200  multi-file orchestration

  world/
    mod.rs                  ~10   re-exports
    aski.rs                 ~200  AskiWorld struct, snapshot/restore, queries
    sema.rs                 ~200  SemaWorld struct, name tables, rkyv
    lower.rs                ~300  AskiWorld.ParseNodes --> SemaWorld relations
    raise.rs                ~250  SemaWorld relations --> AskiWorld.ParseNodes

  grammar/
    mod.rs                  ~120  PegValue, ParseRule, ParseArm, Guard types
    bootstrap.rs            ~460  grammar file loader (update for new guard syntax)
    config.rs               ~580  operators, token classes (keep)
    engine.rs               ~400  AskiWorld-driven token walker + Pratt expression parser
    guard.rs                ~80   guard evaluation for grammar extensions only
    commit.rs               ~120  generic commit_node, make_node, add_child

  emit/
    mod.rs                  ~80   entry point, backend dispatch
    rust.rs                 ~500  SemaWorld --> Rust source
    aski.rs                 ~300  SemaWorld --> aski source (deparse)
    naming.rs               ~120  snake, rust_type, qualify (shared utils)

  bin/askic.rs              ~100  CLI: --rust, --aski, --verify modes
```

**Total: ~3695 lines across 17 files.**
**Largest logic file: ~500 lines (emit/rust.rs).**
**No file exceeds 600 lines.**

Compared to current: 5665 lines across 8 files, largest 2325 lines.


## Bootstrap Strategy

### Phase 1: Parse + Lower + Codegen
- Rewrite PEG engine with AskiWorld state machine
- Implement guards with new `(@Variable.method)` syntax
- Lower AskiWorld --> SemaWorld
- Codegen SemaWorld --> Rust (replaces current emit.rs)
- Test: compile existing .aski files, compare Rust output

### Phase 2: Raise + Deparse
- Implement raise (SemaWorld --> AskiWorld)
- Implement deparse (AskiWorld --> canonical aski text)
- Test: round-trip verification on all test files

### Phase 3: Round-Trip Verification
- `askic input.aski --verify` parses, lowers, raises, deparses, re-parses
- Assert SemaWorld equivalence
- This catches any information loss in the pipeline

### Phase 4: Self-Hosting
- Stage2 (interpreter.aski + codegen.aski) compiles through bootstrap
- Stage2 output replaces bootstrap
- Stage2 compiles itself


## Key Design Invariants

1. **AskiWorld IS the parser.** It reads tokens, resolves meaning from
   its context stack + name registries, creates ParseNodes. No PEG for
   structural parsing. Grammar rules are the extension mechanism only.

2. **AskiWorld is transient.** It exists during parsing and deparsing.
   It is never serialized. It is not the output.

3. **SemaWorld is canonical.** It is the truth. Codegen and deparse
   both read SemaWorld. Neither has privileged access.

4. **No backtracking for structure.** AskiWorld always knows what a
   delimiter means from context. Backtracking is only for expression
   parsing (Pratt) and grammar extensions.

5. **commit_node is generic.** One function creates all ParseNodes.
   No constructor dispatch. No special cases.

6. **Strings are projections.** SemaWorld stores ordinals.
   Generated code provides `.toStr()`. The binary has no strings
   except the name tables needed for round-trip.

7. **Module data enables filesystem regeneration.** AskiWorld tracks
   which items belong to which module. Deparse recreates files.

8. **Grammar files only get simpler.** If fixing a parsing bug requires
   editing a .aski grammar file, the design is wrong. Edit engine.rs
   or world/aski.rs instead.
