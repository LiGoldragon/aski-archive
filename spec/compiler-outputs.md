# Bootstrap Sema Engine — Compiler Outputs

The bootstrap engine is written in Rust. When the engine
can compile aski, all Rust is rewritten in aski (self-hosted).
The cc binary exists only in the bootstrap.


## The Bootstrap Chain

```
aski-core/cc    → Rust types (language anatomy)
                     ↓
askicc          → Rust types (scoped declarations) 
                     ↓
askic           → data-tree (populated node tree) + Rust types (user program)
                     ↓
semac           → .sema binary + .aski-table.sema + Rust codegen
```

Each stage produces Rust types at increasing complexity.
askic also produces a data-tree — the actual populated
program representation that semac serializes.

Two kinds of output:
- **Types** (schema) — what CAN exist. Compile-time.
  Generated Rust enum/struct definitions.
- **Data-tree** (content) — what DOES exist in this
  specific program. Runtime. Populated node tree.


## cc — Core Compiler (lives in aski-core)

A minimal hardcoded Rust binary. Exists because .aski files
are not compilable — cc solves the bootstrap problem by
turning .aski definitions into Rust.

### Reads

The .aski anatomy files in aski-core:
- core/node.aski — NodeKind, Node, NameRef, Span
- core/name.aski — NameDomain, Operator
- core/scope.aski — ScopeKind, Scope, Declaration, Visibility

### Produces

Rust types: the base language anatomy.

```rust
enum NodeKind {
    Root, Module, Domain, Struct, Newtype,
    Variant, DataVariant, StructVariant,
    NestedDomain, NestedStruct,
    TypedField, SelfTypedField,
    TypeApplication, TypeParam, BoundedParam, ...
}

enum NameDomain { Type, Variant, Field, Trait, Method, ... }
enum ScopeKind { Root, Module, Domain, Struct, Trait, ... }
enum Operator { Add, Sub, Mul, ... }
struct Node { ... }
struct Span { ... }
struct Scope { ... }
```

These are FIXED language types — they describe what aski IS.
They change only when the language specification changes.

### Why cc is bootstrap-only

Once the self-hosted engine exists, aski-core's .aski files
are compiled by the engine itself. cc is no longer needed.


## askicc — Bootstrap Compiler

### Built from

- cc's generated Rust (the base language types)
- Hand-written Rust in askicc repo (synth parser, dialect
  engine, scope tree builder)

### Reads

1. The .synth dialect files in askicc/source/ — the grammar
2. The .aski source files that ARE askic's source code

askicc specifically processes askic's own .aski source.

### Produces

Rust types: **scoped declaration types** for everything
declared in askic's .aski source.

The key principle: **enums are lookups, structs are
composites**. The generated Rust mirrors aski's structure:

- Domain → enum (which variant?)
- Struct → struct (all fields together)
- Module → struct (has domains AND structs AND traits)
- Each category within a scope → enum (which specific one?)

Enums serve as **static indexes** — pattern matching on an
enum variant is a jump table. O(1), no hashing, no strings,
exhaustive. The enum IS the hashmap.

For askic .aski source like:

```aski
(Elements Element Quality describe)
(Element Fire Earth Air Water)
(Quality Passionate Grounded Intellectual Intuitive)
{Point (Horizontal F64) (Vertical F64)}
```

askicc generates:

```rust
// Top-level: which module?
enum Modules {
    Elements(Elements),
}

// Module composite: what does Elements contain?
struct Elements {
    Domains: ElementsDomains,
    Structs: ElementsStructs,
    Traits: ElementsTraits,
}

// Lookup: which domain in this module?
enum ElementsDomains {
    Element(Element),
    Quality(Quality),
}

// Lookup: which struct in this module?
enum ElementsStructs {
    Point(Point),
}

// Lookup: which trait?
enum ElementsTraits {
    describe,
}

// Domain — its variants
enum Element { Fire, Earth, Air, Water }
enum Quality { Passionate, Grounded, Intellectual, Intuitive }

// Struct — its fields
struct Point { Horizontal: F64, Vertical: F64 }
```

Recursive nesting works naturally:

```rust
// Struct with nested domain
struct Engine {
    Domains: EngineDomains,
    Fields: EngineFields,
}

enum EngineDomains {
    State(State),
}

enum State { Ready, Active, Done }

enum EngineFields {
    Current(State),  // typed field
}
```

Data-carrying domain variants:

```rust
enum Shape {
    Circle(F64),
    Rectangle(Rectangle),
    Triangle(F64),
}

struct Rectangle { Width: F64, Height: F64 }
```

askicc also produces the parsed dialect rules (the synth
grammar) for askic to use when parsing bodies.


## askic — Compiler

### Built from

- cc's generated Rust (base language types)
- askicc's generated Rust (scoped types for askic's own
  source — the schema)
- Hand-written Rust in askic repo (data-tree builder, codegen)

### Key property

askic has TWO kinds of knowledge:

1. **Schema** (compile-time) — the scoped enum/struct types
   from askicc. These define what CAN exist. When askic
   references its own types, every name is a compiled enum
   variant. Zero strings.

2. **Content** (runtime) — the data-tree it builds while
   parsing. This is a populated Node tree with actual values
   from the source being compiled.

### Reads

User .aski source files.

### Produces

1. **Rust types** — scoped enum/struct declarations for the
   user's program, same structure as askicc's output but
   generated from the user's source. This is the schema for
   the user's types.

2. **Data-tree** — a populated Node tree representing the
   user's actual program. Each node has a Kind (from cc's
   NodeKind), a name (a variant from the scoped enums), and
   children (more nodes). This is the content.

The data-tree uses the generated types as its vocabulary.
When askic encounters `(Element Fire Earth Air Water)` in
user source, it builds:

```rust
Node {
    kind: NodeKind::Domain,
    name: /* Element, from generated enum */,
    children: vec![
        Node { kind: NodeKind::Variant, name: /* Fire */, .. },
        Node { kind: NodeKind::Variant, name: /* Earth */, .. },
        Node { kind: NodeKind::Variant, name: /* Air */, .. },
        Node { kind: NodeKind::Variant, name: /* Water */, .. },
    ],
    ..
}
```

The types are the schema. The data-tree is the content.
semac needs BOTH — the types to know the shape, the
data-tree to know the program.

### Strings inside askic

When parsing USER source: strings exist (reading tokens from
text). askic's OWN types: zero strings (compiled enum
variants from askicc). Output: Rust source text (strings as
generated code) + data-tree (populated with enum variants,
not strings).


## semac — Sema Generator

### Built from

- cc's generated Rust (base language types)
- askic's output (user's scoped types + data-tree)
- Hand-written Rust in semac repo (serialization, name
  table generation)

### Reads

The data-tree from askic — the populated Node tree
representing the user's program. Plus the generated types
for the user's declarations.

### Produces

1. **module.sema** — pure binary. The data-tree serialized
   as domain variants. rkyv zero-copy, mmap-ready. No
   strings.

2. **module.aski-table.sema** — name projection. Maps domain
   variants back to aski source names. The only file with
   strings. For tooling and display.

3. **module.rs** — Rust codegen. Temporary bootstrap output.
   Goes away when the engine self-hosts.


## Advantages of the Enum-as-Index Architecture

**Zero-cost lookup.** Pattern matching on an enum is a jump
table. O(1), no hashing, no string comparison, no runtime
allocation. `match module.Domains { Element(e) => e }` is
a single branch.

**Exhaustive by construction.** Add a variant to a domain,
the enum changes, every match that doesn't handle it fails
to compile. No silent missing cases.

**Shape IS the meaning.** Enum = one-of (domain). Struct =
all-of (struct/module). The generated Rust isn't a
representation of aski — it IS aski in Rust syntax.

**Scope IS the type hierarchy.** No separate scope tree data
structure at runtime. The nesting of types IS the scoping.
`Engine::Domains::State::Active` — the path through types
IS the scope path.

**Strings eliminated at compilation.** Each stage reads
source text (strings) and produces types (enums). Once
compiled, the enum variants are machine discriminants. The
only surviving strings are in .aski-table.sema for display.


## Self-Hosted Engine

After bootstrap succeeds, replace "Rust" with "aski" at
every level. cc disappears — the engine compiles aski-core
directly. The architecture is identical, the output format
changes.
