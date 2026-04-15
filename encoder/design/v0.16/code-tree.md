# Code Tree Design — From Research to Aski

## Research Summary (10 approaches)

**1. CST vs AST:** Modern compilers store lossless CST, build typed
AST views on top. Source text is recoverable from the tree.

**2. Typed ASTs (syn, OCaml):** Every syntactic form is a distinct type
with named fields. `ExprIf { condition, then_branch, else_branch }`.
Exhaustive pattern matching catches missing cases at compile time.

**3. Red-green trees (Roslyn):** Green nodes are immutable, bottom-up,
no parent pointers, sharable. Red nodes are on-demand facades adding
parents + positions. 99.99% memory reuse on edits.

**4. Tree-sitter:** Grammar defines node types with named fields.
Auto-generates `node-types.json`. CodeQL generates relational schemas
from the grammar. This is what synth should do.

**5. Unison:** Code is content-addressed. AST normalized (de Bruijn
indices), then hashed. Names are separate metadata. Codebase is a
database of hashed definitions.

**6. Lisp:** Delimiters-as-type. `()` IS the list type. Aski does
this: `()` IS domain, `{}` IS struct. Synth formalizes this.

**7. Datalog (CodeQL, Doop):** AST as relations in a database. One
table per node kind. This is what sema already does — flat vectors
indexed by enum discriminants.

**8. Nanopass:** Each compiler stage is a formally specified language.
Each synth dialect IS a language. The dialect tree IS nanopass.

**9. ADTs for syntax (ML/Haskell):** Each form is a sum type variant.
Named fields. Exhaustive matching. Invalid trees unrepresentable.

**10. Content-addressed trees:** Merkle trees for code. Node identity
is hash(kind + children). Structural sharing, O(delta) diffing.
Connects directly to arbor.

## Current Problem

`ParseNode { constructor: String, key: String, parent_id: i64 }`

- `constructor` is a string — no exhaustive matching
- `key` is a string — the name IS the value, no type safety
- `parent_id` is a global i64 counter — not content-addressable
- Children are in a separate `Vec<ParseChild>` — O(n) lookups
- Lowering does `match constructor.as_str() { "(" => ... }` — fragile

## Proposed: Synth-Generated Typed Nodes

### The insight

Synth dialects already define what each construct looks like:
```
(@Domain <domain>)     — () with PascalCase key = Domain
{@Struct <struct>}     — {} with PascalCase key = Struct
[@trait <trait-impl>]  — [] with camelCase key = TraitImpl
```

Each delimiter + casing + dialect = a SPECIFIC node type. The synth
file IS the type definition. The parser should produce typed nodes
directly, not generic string-tagged nodes.

### Layer 1: Green Nodes (Sema)

Immutable. Content-addressed. No strings. No parent pointers.

```rust
enum NodeKind {
    // Root-level (from aski.synth)
    Module, Domain, TraitDecl, TraitImpl, Struct, Const, Ffi, Process,
    // Domain children (from domain.synth)
    Variant, DataVariant, StructVariant,
    // Struct children (from struct.synth)
    Field, SelfTypedField,
    // Trait children
    Signature, Method, TypeImpl,
    // Body (from body.synth + statement.synth)
    Block, MatchBody, TailBlock,
    Return, Allocation, MutAllocation, Mutation, Loop, Iteration,
    // Expressions (from expr-*.synth)
    BinOp, FieldAccess, MethodCall, Group, TryUnwrap,
    IntLit, FloatLit, StringLit, InstanceRef, QualifiedVariant,
    // Params (from param.synth)
    BorrowParam, MutBorrowParam, OwnedParam, NamedParam,
    // Match (from match.synth + pattern.synth)
    MatchArm, Pattern, PatternBind,
    // Meta
    ReturnType, TypeRef, Export, Import,
}
```

This enum IS generated from the synth dialect tree. Each synth
rule that creates a node corresponds to one variant. The variant
IS the identity. Not a string — an enum.

```rust
struct GreenNode {
    kind: NodeKind,     // enum variant, not string
    name: TypeName,     // the declared/referenced name (enum, not string)
    children: Vec<GreenChild>,
}

enum GreenChild {
    Node(GreenNode),
    Token(TokenKind),   // leaf tokens preserved for CST losslessness
}
```

### Layer 2: Red Nodes (AskiWorld)

On-demand facades for traversal during parsing. Add parent + position.

```rust
struct RedNode<'a> {
    green: &'a GreenNode,
    parent: Option<&'a RedNode<'a>>,
    offset: u32,        // byte offset in source
}
```

Built top-down during traversal. Borrowed, not owned. Thrown away
after lowering.

### Layer 3: Typed Accessors (Generated from Synth)

Each synth dialect generates a typed accessor:

```rust
// Generated from aski.synth + domain.synth:
struct DomainNode<'a>(&'a GreenNode);
impl<'a> DomainNode<'a> {
    fn name(&self) -> TypeName { /* position 0 child */ }
    fn variants(&self) -> impl Iterator<Item = VariantNode<'a>> { /* children */ }
}

// Generated from struct.synth:
struct StructNode<'a>(&'a GreenNode);
impl<'a> StructNode<'a> {
    fn name(&self) -> TypeName { /* position 0 */ }
    fn fields(&self) -> impl Iterator<Item = FieldNode<'a>> { /* children */ }
}

// Generated from method.synth:
struct MethodNode<'a>(&'a GreenNode);
impl<'a> MethodNode<'a> {
    fn name(&self) -> MethodName { /* position 0 */ }
    fn params(&self) -> impl Iterator<Item = ParamNode<'a>> { /* param children */ }
    fn return_type(&self) -> Option<TypeName> { /* ReturnType child */ }
    fn body(&self) -> Option<BodyNode<'a>> { /* body child */ }
}
```

### How synth generates types

Each synth item maps to a child type:
- `@Domain` → `name: TypeName` (position 0, declared)
- `<domain>` → children parsed by domain dialect
- `+@Variant` → `Vec<VariantNode>` (repeated)
- `?:Type` → `Option<TypeName>` (optional reference)
- `[<body>]` → `Option<BodyNode>` (bracket child)

The synth file IS the struct definition. No hand-writing needed.

## What This Eliminates

- `match constructor.as_str()` everywhere in lower.rs — replaced by
  `match node.kind { NodeKind::Domain => ..., NodeKind::Struct => ... }`
- `ParseNode` with string fields — replaced by `GreenNode` with enums
- `ParseChild` with i64 parent/child IDs — replaced by tree structure
- `find_node(id)` O(n) lookups — replaced by direct child access
- `children_of(id)` O(n) filter — replaced by `node.children`
- Most of lower.rs — typed accessors provide direct field access

## What This Enables

- **Exhaustive matching** — add a new synth rule, compiler tells you
  everywhere that needs updating
- **Content-addressing** — `blake3(kind + children_hashes)` = arbor
- **Structural sharing** — identical subtrees are the same object
- **O(delta) diffing** — compare hashes, recurse only on differences
- **Self-documenting** — the NodeKind enum IS the language spec
- **Smaller compiler** — typed accessors replace manual tree walking

## Connection to Sema

Currently: parse → generic ParseNodes → lower → Sema (typed enums).
The lowering step exists because ParseNodes are untyped.

With typed green nodes: parse → GreenNodes (already typed) → Sema.
The lowering becomes a thin mapping, not a reconstruction. Or the
green tree IS the sema, with name enums as a separate projection.

## Implementation Path

1. Generate `NodeKind` enum from synth dialect tree
2. Replace `ParseNode` with `GreenNode`
3. Replace `ParseChild` list with `children: Vec<GreenChild>`
4. Generate typed accessors from synth files
5. Rewrite lower.rs to use typed accessors
6. Delete `find_node`, `children_of`, `add_child` machinery
