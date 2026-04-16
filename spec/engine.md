;; The Sema Engine
;;
;; This document describes the intent behind the sema engine —
;; the compiler pipeline that turns .aski source into .sema binary.
;; It is not a specification of code. The code will be derived
;; from the data, not from this document.


## What the Sema Engine Is

The sema engine compiles aski source into sema binary. It is built
in three stages, each its own repo and crate. We are writing the
bootstrap engine in Rust. When the engine can compile aski, all
the engine itself will be written in aski — but still
compiling to Rust.


## The Stages

```
aski-core  →  askicc  →  askic  →  semac
(anatomy)    (bootstrap)  (compiler)  (sema gen)
```

**aski-core** defines the anatomy of aski — the .aski files that
name every kind of construct in the language. Domains, structs,
traits. Pure data, no logic.

**askicc** is the bootstrap compiler. It reads the .synth grammar
(PascalCase dialect files whose filenames ARE the DialectKind
variants) and the aski-core definitions. It produces a data-tree:
a fully-explicit representation of every construct, name, and
relationship. Built once — its output is baked into askic.

**askic** is the compiler. It takes askicc's binary output (the
data-tree) and parses any .aski program — expressions, statements,
match arms, scope enforcement. It produces a fully-typed parse tree.

**semac** is the sema generator. It walks askic's typed parse tree
and produces .sema binary (pure domain variants, no strings), a name
table (.aski-table.sema), and Rust codegen. It trusts askic —
no re-validation.


## What Flows Between Stages

**aski-core → askicc:**
The .aski anatomy files. askicc reads these to discover all the
types, domains, structs, and traits that make up the language.

**askicc → askic:**
The data-tree. Every name scoped in a recursive scope tree. Every
construct explicitly represented. The dialect table indexed by
kind.

**askic → semac:**
The typed parse tree. Every node has a derived kind and a resolved
name reference. Every expression, statement, and match arm typed.

**semac → output:**
.sema binary (the artifact — pure domain variants, no strings),
.aski-table.sema (name projection for tooling), and Rust source
(codegen — until semac has its own assembler).


## The Dialect Tree

Synth dialects nest hierarchically. Each dialect defines what
constructs appear inside it.

```
Root
├── (Module)        → Module
├── (Enum)          → Enum → variants (bare, data, struct)
│                              → (| |) nested enum
│                              → {| |} nested struct
│                              → [] type application
├── (traitDecl)     → TraitDecl → [signatures] → Signature → Param, Type
├── [traitImpl]     → TraitImpl → Type [TypeImpl] → Method
│                                                    ├── Param, Type
│                                                    ├── Body → Statement
│                                                    │          ├── Loop → Statement
│                                                    │          ├── Instance (@)
│                                                    │          ├── Mutation (~@)
│                                                    │          └── Expr (engine)
│                                                    ├── Match → Pattern
│                                                    └── Expr (engine)
├── {Struct}        → Struct → (Field Type), bare self-typed
│                              → (| |) nested enum
│                              → {| |} nested struct
├── {| Const |}     → inline: Type @Value
├── (| Ffi |)       → Ffi → Signature → Param, Type
├── [| Process |]   → Body → Statement
└── Newtype         → (bare) PascalCase followed by Type
```


## Synth IS the Grammar

PascalCase .synth dialect files define the entire aski language.
Each file's name is its DialectKind variant. The root dialect
(Root.synth) is order-derived: the first () is always the module.

Synth is part of the aski language family. No newline significance.
Whitespace is only a token separator. `//` is the "or" operator
within synth.


## Delimiters Are Context-Dependent

At root level:
- `()`     — Module (first, required), Enum, TraitDecl
- `[]`     — TraitImpl
- `{}`     — Struct
- `{| |}`  — Const
- `(| |)`  — FFI
- `[| |]`  — Process

In body context:
- `()`     — Group, Constructor
- `[]`     — Block, InlineEval
- `{}`     — StructConstruct
- `{| |}`  — Loop
- `(| |)`  — Match
- `[| |]`  — Early return

In definitions (recursive nesting):
- `()`     — Typed field (inside struct)
- `[]`     — Type application (everywhere)
- `(| |)`  — Nested enum (inside domain/struct)
- `{| |}`  — Nested struct (inside domain/struct)

See delimiter-budget.md for the complete per-dialect allocation.


## Node Architecture

The data-tree uses typed green nodes. Each synth rule that
produces a parse node corresponds to one NodeKind variant.
The variant IS the identity — not a string.

Every syntactic nesting level creates a scope in the scope
tree. Name resolution walks up from the current scope through
ancestors. First match wins (shadowing). Recursive nesting
via (| |) and {| |} creates arbitrarily deep scope chains.

Nodes hold:
- `Kind` — NodeKind enum (derived from synth)
- `Name` — NameRef (which name domain + resolved scope position)
- `Children` — recursive node tree (not flat vec + id refs)
- `Span` — source position (start, end)
- `Value` — optional literal value

No strings. No i64 IDs. No parent pointers. No global counters.
No `find_node()`. No `children_of()`. Direct tree structure.


## Why This Architecture (v0.15 Problems)

v0.15 used `ParseNode { constructor: String, key: String,
dialect: String, parent_id: i64 }`. Every field was untyped:

- `constructor` was a string — no exhaustive matching
- `key` was a string — name IS value, no type safety
- `parent_id` was a global i64 counter — not addressable
- Children lived in a separate `Vec<ParseChild>` — O(n) lookups
- Lowering did `match constructor.as_str()` — fragile
- Name registries were `Vec<String>` — flat, unscopable

The v0.16+ rewrite eliminates ~20 string fields across 6 structs,
replaces i64 IDs with tree ownership, replaces string matching
with exhaustive enum patterns, and replaces flat name registries
with a recursive scope tree.


## Research Foundations

The architecture draws from proven approaches:

**Green/red trees (Roslyn):** Immutable green nodes, bottom-up,
no parent pointers, content-addressable. On-demand red facades
for traversal with parents + positions. Aski uses green nodes
for the data-tree; red facades are transient during parsing.

**Tree-sitter:** Grammar defines node types with named fields.
Auto-generates schemas. This is what synth does — the dialect
files ARE the type definitions.

**Nanopass:** Each compiler stage is a formally specified language.
Each synth dialect IS a language. The dialect tree IS nanopass.

**Content-addressed trees (Unison):** Node identity is hash of
kind + children. Structural sharing, O(delta) diffing. Connects
to arbor (sema's versioning system).

**Datalog (CodeQL):** AST as relations. One table per node kind.
This is what sema does — flat vectors indexed by variant.


## Principles

- Sema is the core. Aski is the stepping stone. The criome is
  the endgoal.
- Enums are defined in .aski data. Rust types are derived, not
  hand-written.
- DialectKind comes from .synth filenames. NodeKind comes from
  aski-core.
- No strings in sema. Domain variants ARE the bytes.
- No newline significance in any aski-family language.
- .aski defines data, Rust implements behavior in the bootstrap.
  Self-hosted: aski defines both, still targets Rust.
- Each repo is its own crate, its own flake, its own stage.
- The sema repo is the Nix authority. `nix flake check` is truth.
