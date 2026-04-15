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
the Rust will be rewritten in aski — producing the self-hosted
engine.


## The Stages

```
aski-core  →  askicc  →  askic  →  semac
(anatomy)    (bootstrap)  (compiler)  (sema gen)
```

**aski-core** defines the anatomy of aski — the .aski files that
name every kind of construct in the language. Domains, structs,
traits. Pure data, no logic.

**askicc** is the bootstrap compiler. It reads the .synth grammar
(28 PascalCase dialect files whose filenames ARE the DialectKind
variants) and the aski-core definitions. It produces a data-tree:
a fully-explicit representation of every construct, name, and
relationship. Built once — its output is baked into askic.

**askic** is the compiler. It takes askicc's binary output (the
data-tree) and parses any .aski program — expressions, statements,
match arms, scope enforcement. It produces a fully-typed parse tree.

**semac** is the sema generator. It walks askic's typed parse tree
and produces .sema binary (pure ordinals, no strings), a name
table (.aski-table.sema), and Rust codegen. It trusts askic —
no re-validation.


## What Flows Between Stages

**aski-core → askicc:**
The .aski anatomy files. askicc reads these to discover all the
types, domains, structs, and traits that make up the language.

**askicc → askic:**
The data-tree. Every name interned into typed ordinals. Every
construct explicitly represented. The dialect table indexed by
kind. The scope graph with per-module visibility.

**askic → semac:**
The typed parse tree. Every node has a derived kind and a resolved
name reference. Every expression, statement, and match arm typed.
Binding names and string literals interned.

**semac → output:**
.sema binary (the artifact — pure ordinals, no strings),
.aski-table.sema (name projection for tooling), and Rust source
(codegen — until semac has its own assembler).


## Synth IS the Grammar

28 PascalCase .synth dialect files define the entire aski language.
Each file's name is its DialectKind variant. The root dialect
(Root.synth) is order-derived: the first () is always the module.

Synth is part of the aski language family. No newline significance.
Whitespace is only a token separator. `//` is the "or" operator
within synth specifically.


## Delimiters Are Context-Dependent

At root level:
- `()` — Module (first, required), Domain (PascalCase), TraitDecl (camelCase)
- `[]` — TraitImpl
- `{}` — Struct
- `{||}` — Const
- `(||)` — FFI
- `[||]` — Process

In body context:
- `()` — Group, Constructor
- `[]` — Block, InlineEval
- `{}` — StructConstruct
- `{||}` — Loop
- `(||)` — Match
- `[||]` — Early return


## Naming Convention

PascalCase names things (types, domains, structs, modules, variants).
camelCase names actions (traits, methods, fields, bindings).


## Principles

- Sema is the core. Aski is the stepping stone. The criome is the endgoal.
- Enums are defined in .aski data. Rust types are derived, not hand-written.
- DialectKind comes from .synth filenames. NodeKind comes from aski-core.
- No strings in sema. Domain ordinals ARE the bytes.
- No newline significance in any aski-family language.
- .aski defines data, Rust implements behavior — until self-hosted.
- Each repo is its own crate, its own flake, its own stage.
- The sema repo is the Nix authority. `nix flake check` is truth.
