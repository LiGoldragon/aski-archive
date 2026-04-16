# Bootstrap Sema Engine — Architecture

The bootstrap engine is written in Rust. The self-hosted
engine will be written in aski but still compile to Rust.


## One Binary, Three Passes

askic is a single self-contained binary. You give it .aski
source files. Everything else is built in.

```
askic program.aski → data-tree + Rust types + .sema
```

Internally, askic contains three layers, each built from
the previous:

```
cc      (aski-core crate)  — .aski → Rust types
askicc  (askicc crate)     — uses cc + .synth → scoped types + dialect structures
askic   (askic crate)      — uses askicc → parser, data-tree builder, codegen
```

Each layer is a Rust crate. askic depends on askicc, which
depends on cc. The final binary is askic — it contains
everything.


## cc — Core Compiler (aski-core crate)

A Rust crate that reads .aski declaration files and emits
Rust types. The minimal bootstrap: turns .aski into
compilable Rust.

### Reads (at build time)

aski-core's .aski anatomy files:
- core/node.aski — NodeKind, Node, NameRef, Span
- core/name.aski — NameDomain, Operator
- core/scope.aski — ScopeKind, Scope, Declaration, Visibility

### Produces

Rust enum/struct definitions for the language anatomy:

```rust
enum NodeKind { Root, Module, Enum, Struct, Newtype, ... }
enum NameDomain { Type, Variant, Field, Trait, Method, ... }
enum ScopeKind { Root, Module, Enum, Struct, ... }
enum Operator { Add, Sub, Mul, ... }
struct Node { ... }
struct Span { ... }
```

These are the fixed language types. They describe what aski
IS — not any particular program.

### Bootstrap-only

cc is a hardcoded .aski parser written in Rust. Once the
engine can compile aski, cc is replaced by the engine's own
.aski parser — no more hardcoded Rust for declaration reading.


## askicc — Bootstrap Compiler (askicc crate)

A Rust crate that uses cc's types and adds two capabilities:

1. Reads .synth dialect files → structured dialect data
2. Reads askic's .aski source → scoped type definitions

Both are BUILD-TIME inputs. Their outputs are compiled into
the askic binary as generated Rust code. At runtime, askic
has no files to read except user programs.

### Synth processing

Reads the .synth dialect files and produces structured
grammar data — dialect rules indexed by DialectKind. This
is the grammar that askic's parser uses. Baked in, not read
at runtime.

### Scoped type generation

Reads askic's own .aski source and produces scoped Rust
types using the enum-as-index architecture:

**Enums are lookups** — which specific domain? O(1) pattern
match, exhaustive, zero strings.

**Structs are composites** — a module HAS enums AND structs
AND traits.

```rust
enum Modules {
    Elements(Elements),
}

struct Elements {
    Enums: ElementsEnums,
    Structs: ElementsStructs,
    Traits: ElementsTraits,
}

enum ElementsEnums {
    Element(Element),
    Quality(Quality),
}

enum Element { Fire, Earth, Air, Water }
enum Quality { Passionate, Grounded, Intellectual, Intuitive }

struct Point { Horizontal: F64, Vertical: F64 }
```

Recursive nesting produces nested types:

```rust
struct Engine {
    Enums: EngineEnums,
    Fields: EngineFields,
}

enum EngineEnums { State(State) }
enum State { Ready, Active, Done }
enum EngineFields { Current(State) }
```

### Why askicc exists

askicc does the heavy lifting so askic doesn't have to.
Without it, askic would need to read .synth files at runtime,
parse its own declarations, intern strings, build scope
trees from scratch. askicc front-loads all of that into
generated code. askic just uses what askicc prepared.


## askic — Compiler (askic crate)

The compiler. Everything above is built into it.

### Contains (compiled in)

- cc's language types (NodeKind, NameDomain, etc.)
- askicc's scoped types (askic's own declarations as enums)
- askicc's dialect structures (the grammar, from .synth)
- Hand-written Rust: parser, data-tree builder, codegen

### Reads (at runtime)

User .aski source files. Nothing else.

### Two kinds of knowledge

1. **Schema** (compile-time) — askic's own types are compiled
   enum variants from askicc. Zero strings. Every name is a
   machine discriminant.

2. **Content** (runtime) — the data-tree askic builds while
   parsing user source. Populated Node tree with values from
   the user's program.

### Produces

1. **Rust types** — scoped enum/struct declarations for the
   user's program. Same architecture as askicc's output.

2. **Data-tree** — populated Node tree representing the
   user's actual program. Each node has Kind (NodeKind),
   name (variant from scoped enums), children, span.

The types are the schema. The data-tree is the content.


## semac — Sema Generator

Walks the data-tree from askic. Produces:

1. **module.sema** — pure binary. rkyv zero-copy, mmap-ready.
   No strings.

2. **module.aski-table.sema** — name projection. The only
   file with strings. For tooling and display.

3. **module.rs** — Rust codegen. The compilation target
   for the bootstrap engine.


## Repo Structure

```
aski-core    — .aski anatomy files + cc crate (Rust)
askicc       — askicc crate (depends on cc) + .synth files
askic        — askic crate (depends on askicc) + hand-written parser/codegen
semac        — semac crate (depends on askic)
sema         — Nix aggregator
aski         — language spec
```

### Nix Build

```
aski-core/flake.nix  — builds cc, runs cc on .aski → Rust types
askicc/flake.nix     — inputs aski-core, builds askicc
askic/flake.nix      — inputs askicc, builds askic (the compiler binary)
semac/flake.nix      — inputs askic
sema/flake.nix       — aggregator, nix flake check runs all
```

The user installs askic. One binary. Feeds it .aski files.


## Advantages

**Self-contained.** askic has no runtime dependencies. No
grammar files, no anatomy files, no separate tools. One
binary, one input format.

**Zero-cost type system.** Scoped enums are jump tables.
Pattern matching is O(1). Exhaustive by construction. The
Rust compiler enforces completeness.

**No strings in askic's own types.** Every name in askic's
own source is a compiled enum variant. Strings exist only
transiently while parsing user source.

**Shape IS meaning.** Generated Rust mirrors aski structure
exactly. Enum = one-of. Struct = all-of. Newtype = wrapper.
No impedance mismatch.

**Scope IS the type hierarchy.** No runtime scope data
structure. The nesting of generated types IS the scoping.

**Each layer makes the next elegant.** cc makes askicc
elegant. askicc makes askic elegant. The complexity is
front-loaded into build-time code generation.


## Self-Hosted Engine

After bootstrap: the engine itself is written in aski instead
of Rust. cc is replaced by the engine's own .aski parser.
Same architecture, same passes. The engine still compiles
to Rust — Rust is the target, not the implementation language.
