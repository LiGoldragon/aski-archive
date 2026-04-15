;; HISTORICAL — v0.15 design. See v0.16 for current spec.
# Synth Rewrite — Every Dialect, Functional

## Design Principles

1. Synth IS the grammar. Every construct is synth-driven.
2. Engine only handles: Pratt operator precedence + atom dispatch.
3. Delimiters carry meaning per dialect. Use ALL six where possible.
4. Sigils in source are matched by synth literal escapes.
5. No `/` separator — position defines key vs body.

## Delimiter Map By Dialect

| Delim | Root | Body | Match |
|-------|------|------|-------|
| `()` | Domain, TraitDecl | Group, Constructor | Pattern |
| `[]` | TraitImpl | Block, InlineEval | (unused) |
| `{}` | Module, Struct | StructConstruct | (unused) |
| `{||}` | Const | **Loop** | (unused) |
| `(||)` | FFI | Match | (unused) |
| `[||]` | Process | TailBlock | (unused) |

`{||}` is free in body context → **loop**.

## Sigils In Aski Source

| Sigil | Root | Body | Param |
|-------|------|------|-------|
| `@` | (none) | allocate | owned |
| `:` | (none) | type annotation | borrow |
| `~` | (none) | mutate | mutable |
| `^` | (none) | return/break | (none) |
| `$` | (none) | generic type | (none) |
| `?` | (none) | try-unwrap | (none) |
| `#` | (none) | iterate | (none) |

Root has NO sigils in source. All root constructs are pure
delimiter + name + body. Sigils only appear inside method bodies
and parameter lists.

## Rewritten Synth Files

### aski.synth — root dialect

No `/`. Casing disambiguates. All ordered choice.

```synth
// !{@module <module>}
// *(@Domain <domain>)
// *(@trait <trait-decl>)
// *[@trait <trait-impl>]
// *{@Struct <struct>}
// *{|@Const :Type @value|}
// *(|@Ffi <ffi>|)
// ?[|<process>|]
```

### module.synth — inside module header

```synth
+@export//@Export
*[:Module +:import//:Import]
```

Unchanged — functional as-is.

### domain.synth — inside domain body

```synth
// *@Variant
// *(@Variant :Type)
// *{@Variant <struct>}
```

No `/` after variant key in data-carrying forms.

### struct.synth — inside struct body

```synth
// *@Field _:_ :Type
// *@Field
```

Field: Type with literal `:`, or self-typed bare name.

### trait-decl.synth — inside trait declaration

```synth
[+(@signature)]
```

No `/` after signature key.

### trait-impl.synth — inside trait implementation

```synth
+:Type [<type-impl>]
```

One-or-more (Type [methods]) pairs. No `/`.

### type-impl.synth — inside type implementation bracket

```synth
+(@method)
```

No `/` after method key.

### ffi.synth — inside FFI block

```synth
+(@foreignFunction)
```

No `/`. Engine delegates to parse_method_content for params + return type.

### method.synth — inside method body

Sequential: params, optional return type, then body.

```synth
+<param>
?:Type
// [<body>]
// (|<match>|)
// [|<body>|]
```

Three body forms as ordered choice. Each is optional (method may
have no body — trait signature).

### signature.synth — inside trait signature

```synth
+<param>
?:Type
```

Same as method minus body.

### param.synth — parameters

```synth
// _:@_Self
// _~@_Self
// _@_Self
// _:@_@name
// _~@_@name
// _@_@name _:_ :Type
// _@_@name
```

MUST BE SYNTH-DRIVEN. Currently engine-level (parse_params).
The literal escapes match source tokens `:@`, `~@`, `@`.
The Declare kind inside the escape determines the node type:
- After `_:@_` → BorrowParam
- After `_~@_` → MutBorrowParam
- After `_@_` → OwnedParam / NamedParam (if followed by type)

### body.synth — inside block bodies

```synth
+<statement>
```

One-or-more statements. Works once statement.synth is functional.

### statement.synth — one statement

```synth
// _^_<expr>
// {|<expr> <body>|}
// {|<body>|}
// _#_<expr> [<body>]
// _~@_@name ._method (<expr>)
// _~@_@name _:_ :Type
// _~@_@name (<expr>)
// _@_@name _:_ :Type
// _@_@name (<expr>)
// <expr>
```

Ordered choice, tried top to bottom:
1. `^expr` — return
2. `{| expr body |}` — while loop
3. `{| body |}` — infinite loop
4. `#source [body]` — iteration
5. `~@name.method(args)` — mutation
6. `~@name: Type` — mutable allocation with type
7. `~@name (constructor)` — mutable allocation
8. `@name: Type` — allocation with type
9. `@name (constructor)` — allocation
10. `expr` — expression statement (fallback)

### match.synth — inside match body

```synth
?<expr>
+(<pattern>) <expr>
```

Optional target expression (if present, before first arm).
Then one-or-more arms: `(pattern) result`.

No `/` to separate target from arms — the parser sees `(` and
knows an arm started. Everything before the first `(pattern)` is
the target.

### main.synth — executable files

```synth
*[:Module +:import//:Import]
+<statement>
```

Imports then statements. No engine bypass for body.

### process.synth — inside [| |]

Same as body:
```synth
+<statement>
```

## What Changes In The Engine

### Remove `/` handling
- `parse_delimiter_rule`: remove `expect_slash()` call
- `read_key()`: no longer reads until `/`
- Match body: no longer uses `/` to separate target

### Make param.synth functional
- `parse_method_content` no longer calls engine `parse_params`
- Instead pushes "param" dialect and uses `parse_dialect_until_close`
- The literal escapes in param.synth drive the node creation

### Make statement.synth functional
- `parse_body` pushes "statement" dialect via body.synth `+<statement>`
- `parse_statement` is replaced by synth dispatch
- Each statement form is a synth alternative with literal escapes

### Make match.synth functional
- `parse_match_body` replaced by pushing "match" dialect
- Arms are `(<pattern>) <expr>` — synth handles the structure

### Add {||} loop to body dialect
- `parse_item` handles `{||}` in body context as Loop
- statement.synth includes `{|<expr> <body>|}` and `{|<body>|}`

### Keep engine-level
- `parse_expr` / `parse_atom` / `parse_infix` — Pratt parser stays
- Atom dispatch (@, identifiers, literals) stays engine-level
- Operator precedence stays engine-level

## Example: Complete Method In Clean Syntax

Current:
```aski
[describe/ Element [
  (describe/ :@Self Quality (|
    (Fire) Passionate
    (Earth) Grounded
    (Air) Intellectual
    (Water) Intuitive
  |))
]]
```

Clean (no `/`):
```aski
[describe Element [
  (describe :@Self Quality (|
    (Fire) Passionate
    (Earth) Grounded
    (Air) Intellectual
    (Water) Intuitive
  |))
]]
```

Loop example — current:
```aski
# [
  (| @reader.atEnd/ (True) ^ (False) [
    ;; work
  ] |)
]
```

Clean (with {||} loop):
```aski
{| @reader.atEnd == False
  ;; work
|}
```

Or infinite:
```aski
{|
  (| @reader.atEnd (True) ^ |)
  ;; work
|}
```
