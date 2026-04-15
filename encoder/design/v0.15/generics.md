;; HISTORICAL — v0.15 design. See v0.16 for current spec.
# Generics Design — Trait Bounds as Type Identity

## Core Insight

In aski, the type parameter name IS the trait bound. No arbitrary
single-letter placeholders like `T`. The trait combination identifies
the type. Two parameters with the same bounds are the same type.

```
Rust:   fn process<T: Clone + Debug>(item: T) -> T
Aski:   (process/ @item $Clone&Debug $Clone&Debug)
                        ^^^^^^^^^^^^
                        this IS the type — no separate name
```

## The `$` Sigil

`$` marks a generic type parameter in type position. What follows
is the trait bound(s), joined by `&`. The `$` means "any type that
satisfies these bounds."

```aski
$Clone              ;; any type implementing Clone
$Clone&Debug        ;; any type implementing Clone AND Debug
$ResolveName        ;; any type implementing ResolveName
```

Without `$`, a name is a concrete type. With `$`, it's a generic
bounded by traits.

## Syntax

### In trait declarations (signature)

```aski
(process/ [(process/ :@Self @item $Clone&Debug $Clone&Debug)])
;;                                ^^^^^^^^^^^^^
;;                                generic param type
;;                                             ^^^^^^^^^^^^^
;;                                             return: same generic type
```

### In trait implementations (concrete)

```aski
[process/ Element [(process/ :@Self @item Element Element)]]
;;                                  ^^^^^^^ concrete type fills the generic
```

### In struct fields

```aski
{Container/ Item $Clone&Debug}
;;               ^^^^^^^^^^^^^ generic field type
```

### In FFI declarations

```aski
(|VecOps/
  (push/ ~@Self @item $Any)
  (get/ :@Self @idx U32 Option<$Any>)
  (map/ :@Self @f $Fn&FnOnce Vec<$Fn&FnOnce>)
|)
```

## Concrete Generic Usage

For concrete generics (Vec, Option, HashMap), no `$` needed:

```aski
{Items/ List Vec<Item>}              ;; Vec of concrete Item type
{SemaVariant/ Wraps Option<TypeName>} ;; Option of concrete TypeName
```

`Vec<Item>` means "Vec parameterized with Item." No `$` because
Item is a known concrete type, not a generic bound.

## Same Bounds = Same Type

Two parameters with identical bounds must be the same concrete type
at the call site:

```aski
(swap/ @a $Clone @b $Clone $Clone)
;; a and b MUST be the same type — both are $Clone
```

The bound-name IS the type identity. If you need two DIFFERENT types
that both implement Clone, give them different bounds:

```aski
(convert/ @from $Clone&Source @to $Clone&Target $Clone&Target)
;; from and to can be different types — different bound-names
```

## Codegen Mapping

The bootstrap generates Rust from `$`-params:

```aski
(process/ @item $Clone&Debug $Clone&Debug)
```
→
```rust
fn process<CloneDebug: Clone + Debug>(&self, item: CloneDebug) -> CloneDebug
```

The generated Rust generic name is the `&`-joined bounds in PascalCase.
No arbitrary letters. The name describes what it is — structural naming.

Or shorter, if there's only one bound:
```aski
(iter/ @source $Iterator $Iterator)
```
→
```rust
fn iter<Iterator: Iterator>(&self, source: Iterator) -> Iterator
```

Wait — that shadows the trait name. Alternative: prefix with `_`:
```rust
fn iter<_Iterator: Iterator>(&self, source: _Iterator) -> _Iterator
```

Or use the full bound string as-is — Rust allows it:
```rust
fn process<CloneAndDebug: Clone + Debug>(item: CloneAndDebug) -> CloneAndDebug
```

## Synth Representation

The synth doesn't need to change. `:Type` reads a type reference.
The engine handles `$` prefix + `&` joining:

1. Engine sees `$` token in type position
2. Reads PascalIdent (`Clone`)
3. While next token is `&`, reads more PascalIdent bounds
4. Creates a `GenericParam` node with the bound list

In synth notation, type positions already use `:Type`. The engine
just gets smarter about what a "type" can look like.

## Expression-Level: `{Type}` for Generic Arguments

When constructing or referencing generic types in expressions:

```aski
@items Vec<Item>:new                ;; Vec<Item>::new()
@result Result<String>:ok(@value)   ;; Result::<String>::ok(value)
```

## Implementation in Bootstrap

### Parser changes (parse_expr.rs, parse_item.rs)

When reading a type reference:
1. Check for `$` → generic param mode
2. Read PascalIdent → first bound
3. While `&` → read more PascalIdent bounds
4. Create `GenericParam` or `ConcreteGeneric` node

When reading a type reference without `$`:
1. Read PascalIdent → type name
2. If `{` follows → read generic args until `}`
3. Create `GenericType { base: TypeName, args: Vec<TypeName> >` node

### Sema changes (sema.rs)

New types needed:
- Extend TypeName handling for generic params
- `SemaGenericParam { bounds: Vec<TraitName> >`
- Generic type references: `SemaTypeRef::Generic { base: TypeName, args: Vec<SemaTypeRef> >`

Or simpler: intern `Vec<Item>` as a single TypeName string, and
parse it during codegen. Avoids changing the ordinal system.

### Codegen changes (codegen.rs)

When emitting a method signature:
- Collect all `$` params
- Emit Rust generic declaration `<BoundName: Trait + Trait>`
- Replace `$BoundName` with the Rust generic name in params/return

## Summary

| Syntax | Meaning | Example |
|--------|---------|---------|
| `Type` | Concrete type | `U32`, `Element`, `TypeName` |
| `Type<Arg>` | Concrete generic | `Vec<Item>`, `Option<TypeName>` |
| `Type<A B>` | Multi-param generic | `HashMap<String Dialect>` |
| `$Trait` | Generic type param | `$Clone` — any Clone impl |
| `$Trait&Trait` | Multi-bound generic | `$Clone&Debug` |
| `&` | Trait combinator | joins bounds in `$`-params |
| `$` | Generic param sigil | marks type as generic, not concrete |
