# Compiler Stage Outputs

Each stage produces a specific data structure consumed by
the next. This document specifies what each output contains
and why.


## Stage 1: askicc → DeclarationTree

askicc reads .synth dialect files and .aski source. It only
parses the **declarative surface** — modules, domains, structs,
newtypes, traits, signatures, constants, FFI. Not method bodies.

### What it produces

A **DeclarationTree** containing:

1. **Scope tree** — the recursive scope tree with all
   declarations. Each scope knows its kind, its declared
   names, visibility (exported/local), and child scopes.
   Nested definitions via (| |) and {| |} create arbitrarily
   deep scope chains.

2. **Type table** — every declared type with its form:
   - Domain: variant names, payload types, type parameters
   - Struct: field names, field types, type parameters
   - Newtype: the wrapped type
   - Alias: the aliased type

3. **Trait table** — every declared trait with its method
   signatures. Each signature has: method name, parameter
   list (name, type, borrow kind), optional return type.

4. **Module table** — every module with its exports and
   imports. Exports reference declarations by scope position.
   Imports reference source module + imported names.

5. **Constant table** — name, type, literal value.

6. **FFI table** — library name, function signatures.

7. **Parsed dialect rules** — the synth grammar itself,
   indexed by DialectKind. This is askicc's unique
   contribution — it reads the .synth files and produces
   the grammar that askic uses to parse bodies.

### What it does NOT contain

- Method bodies (no expressions, statements, match arms)
- Binding-level names (local variables)
- Expression trees
- Resolved types (just declared names)

### Why this separation

askicc runs ONCE. Its output is baked into askic. It needs
to capture everything about the language's shape (types,
traits, grammar rules) but nothing about specific programs.
Method bodies are program-specific — they belong to askic.


## Stage 2: askic → TypedTree

askic reads askicc's DeclarationTree and parses full .aski
programs. It handles everything askicc skipped: method bodies,
expressions, statements, scope enforcement, type checking.

### What it produces

A **TypedTree** containing:

1. **Full node tree** — every syntactic construct as a Node
   with:
   - Kind (NodeKind — which construct)
   - Name (resolved to scope position)
   - Children (recursive)
   - Span (source position)
   - Value (literal data if applicable)

2. **Complete scope tree** — the declaration-level scope tree
   from askicc, extended with body-level scopes:
   - Method scopes (parameters)
   - Block scopes (local instance declarations)
   - Match arm scopes (pattern bindings)
   - Loop/iteration scopes

3. **Type resolution** — every name reference resolved to its
   declaration. Every expression has a known result type.
   Type parameters resolved where concrete types are provided.

4. **Trait impl map** — for each type + trait combination,
   which methods are implemented and where.

### Key design: no flat arenas

v0.15 used a flat ExprArena with ExprRef/StmtRef/BodyRef
indices. This was because v0.15 needed rkyv-serializable
data. v0.17 uses recursive Node trees instead — children
are owned, not referenced by index.

The tree IS the structure. No separate arena. No indices.
Semac walks the tree directly.

### What askic trusts from askicc

- All type names, variant names, field names are valid
- The scope tree's declaration layer is complete
- The dialect rules correctly describe the grammar
- Export/import visibility is resolved


## Stage 3: semac → .sema + .aski-table.sema + .rs

semac walks askic's TypedTree and produces three outputs.

### Output 1: module.sema (pure binary)

The canonical artifact. Contains:

1. **Type records** — one per type, with:
   - Form (Domain/Struct/Newtype)
   - For domains: variant count, payload types per variant,
     type parameters
   - For structs: field count, field types per field,
     type parameters
   - For newtypes: wrapped type

2. **Trait records** — one per trait declaration, with
   method signatures.

3. **Impl records** — one per trait implementation, with
   method bodies as expression records.

4. **Expression records** — flat arena of typed expressions.
   Each expression is a tagged variant:
   - Literals (int, float, string ref)
   - Instance reference (scope-resolved)
   - Qualified variant (Type/Variant)
   - Binary operation (op + two refs)
   - Field access (object ref + field)
   - Method call (object ref + method + arg refs)
   - Control flow (loop, match, early return)

5. **Statement records** — instance declarations, mutations,
   expression statements, loops, iterations.

6. **Module record** — name, exports, declaration order.

7. **Constant records** — name, type, value expression.

8. **FFI records** — library name, function signatures.

No strings anywhere in this file. Every name is a domain
variant identified by its scope-position. Serialized with
rkyv. Zero-copy, mmap-ready, deterministic.

### Output 2: module.aski-table.sema

The name projection. Maps scope-position identifiers back
to their aski source names. One possible projection — other
projections (rust-table, display-table) could exist for
other targets.

Contains:
- Type names (scope position → "Element")
- Variant names (scope position → "Fire")
- Field names (scope position → "Left")
- Trait names (scope position → "describe")
- Method names (scope position → "polarity")
- Module names
- String literals
- Export list

This is the ONLY file that contains strings. The .sema file
is pure binary. The name table is for tooling, display, and
codegen — not for runtime.

### Output 3: module.rs (Rust codegen)

Temporary bootstrap output. Reads FROM the .sema file (not
from in-memory data). Produces:

1. Name enums with Display:
   ```rust
   enum TypeName { Element, Quality, Point }
   ```

2. Domain enums:
   ```rust
   enum Element { Fire, Earth, Air, Water }
   ```

3. Structs:
   ```rust
   struct Point { horizontal: f64, vertical: f64 }
   ```

4. Trait declarations and implementations

5. Constants

This codegen goes away when the engine self-hosts. The .sema
binary becomes the direct input to the criome runtime.


## What Changed from v0.15

v0.15 had a monolithic pipeline: parse → AskiWorld (string-
based ParseNodes) → lower (string matching) → Sema (flat
arenas with u32 refs) → codegen.

v0.17 splits this into three stages with clean boundaries:

- askicc produces declarations only (no bodies)
- askic produces full typed trees (no flat arenas)
- semac produces binary (no strings)

The flat ExprArena from v0.15's Sema is preserved in semac's
.sema output (expressions need flat storage for binary
serialization) but the intermediate representations
(DeclarationTree, TypedTree) use recursive trees.


## aski-core's Role

aski-core defines the ANATOMY — the types that describe aski's
structure. It does NOT define the compiler's internal data
structures. The distinction:

**Belongs in aski-core:**
- NodeKind (what syntactic constructs exist)
- NameDomain (what kinds of names exist)
- ScopeKind (what creates scopes)
- Node, Span, NameRef (the tree structure)

**Belongs in askicc (not aski-core):**
- DialectKind (derived from .synth filenames)
- Rule (parsed synth grammar)
- DeclarationTree (askicc's output format)

**Belongs in askic (not aski-core):**
- TypedTree (askic's output format)
- Type resolution data

**Belongs in semac (not aski-core):**
- Sema (the binary format)
- ExprArena (flat expression storage)
- AskiNameTable (name projection)
- Codegen

tree.aski should be reconsidered — it currently tries to
define compiler outputs (SynthOutput, DataTree) in the
language anatomy, but these are compiler infrastructure.
