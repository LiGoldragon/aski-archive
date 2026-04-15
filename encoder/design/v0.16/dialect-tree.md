# v0.16 Dialect Tree — Positional, No `/`, Synth-Driven

## Principle

Dialect boundaries ARE position boundaries. Each positional layer
gets its own dialect. No `/` separator — position defines meaning.
Delimiters are dialect-dependent. Sigils are matched by literal escapes.

## Dialect Tree

```
aski (root)
├── {module}        → module (exports, imports)
├── (Domain)        → domain (variants: bare, data-carrying, struct)
├── (trait)         → trait-decl → [signatures] → signature → param
├── [trait]         → trait-impl → +(:Type [type-impl]) → method
│                                                          ├── param
│                                                          ├── body → statement
│                                                          │          ├── loop → statement
│                                                          │          ├── allocation
│                                                          │          ├── mutation
│                                                          │          └── expr (engine)
│                                                          ├── match → pattern
│                                                          └── expr (engine)
├── {Struct}        → struct (fields: explicit or self-typed)
├── {|Const|}       → (inline: :Type @value)
├── (|Ffi|)         → ffi → signature → param
└── [|process|]     → body → statement
```

## Every Synth File

### aski.synth
```
// !{@module <module>}
// *(@Domain <domain>)
// *(@trait <trait-decl>)
// *[@trait <trait-impl>]
// *{@Struct <struct>}
// *{|@Const :Type @value|}
// *(|@Ffi <ffi>|)
// ?[|<process>|]
```

### module.synth
```
+@export//@Export
*[:Module +:import//:Import]
```

### domain.synth
```
// *@Variant
// *(@Variant :Type)
// *{@Variant <struct>}
```

### struct.synth
```
// *@Field _:_ :Type
// *@Field
```

### trait-decl.synth
```
[+(@signature <signature>)]
```

### signature.synth
```
+<param>
?:Type
```

### trait-impl.synth
```
+:Type [<type-impl>]
```

### type-impl.synth
```
+(@method <method>)
```

### method.synth
```
+<param>
?:Type
// [<body>]
// (|<match>|)
// [|<body>|]
```

### param.synth
```
// _:@_Self
// _~@_Self
// _@_Self
// _:@_@name
// _~@_@name
// _@_@name _:_ :Type
// _@_@name
```

### body.synth
```
+<statement>
```

### statement.synth
```
// _^_<expr>
// {|<loop>|}
// _#_<expr> [<body>]
// _~@_<mutation>
// _@_<allocation>
// <expr>
```

### loop.synth (NEW)
```
?<expr>
+<statement>
```

### allocation.synth (NEW)
```
// @name _:_ :Type
// @name (<expr>)
// @name
```

### mutation.synth (NEW)
```
// @name ._method (<expr>)
// @name _:_ :Type
// @name (<expr>)
```

### match.synth
```
?<expr>
+(<pattern> <expr>)
```

### pattern.synth (NEW)
```
// @Variant _@_@binding
// @Variant
// "literal"
```

### ffi.synth
```
+(@foreignFunction <signature>)
```

### main.synth
```
*[:Module +:import//:Import]
+<statement>
```

### process.synth
```
+<statement>
```

## Delimiter Meaning Per Context

| Delim | Root | Body | Match |
|-------|------|------|-------|
| `()` | Domain/TraitDecl/Sig | Group/Constructor | Pattern |
| `[]` | TraitImpl | Block/InlineEval | — |
| `{}` | Module/Struct | StructConstruct | — |
| `{||}` | Const | **Loop** | — |
| `(||)` | FFI | Match | — |
| `[||]` | Process | TailBlock | — |

## Aski Source (Clean, No `/`)

```aski
{elements Element Quality describe}

(Element Fire Earth Air Water)

(Quality Passionate Grounded Intellectual Intuitive)

(describe [(describe :@Self Quality)])

[describe Element [
  (describe :@Self Quality (|
    (Fire) Passionate
    (Earth) Grounded
    (Air) Intellectual
    (Water) Intuitive
  |))
]]

{Addition Left: U32 Right: U32}

(compute [(add :@Self U32)])

[compute Addition [
  (add :@Self U32 [
    ^(@Self.Left + @Self.Right)
  ])
]]

{|Pi F64 3.14159|}

;; Loop (was: # [ (| ... |) ])
{| @reader.atEnd == False
  ;; work
|}

;; Iteration (keeps #)
#@Self.List.item [StdOut @Item.Name]
```

## What Changes In Engine

1. **parse_delimiter_rule**: remove `expect_slash()` — read key then body
2. **parse_params**: replace with `param` dialect dispatch
3. **parse_statement**: replace with `statement` dialect dispatch
4. **parse_body**: replace with `body` dialect → `+<statement>`
5. **parse_match_body**: replace with `match` dialect dispatch
6. **parse_main**: use `main.synth` fully (imports + statements)
7. **Add {||} loop handling**: `parse_item` handles `{||}` in body → loop
8. **parse_method_content**: replace with `method` dialect

## What Stays Engine-Level

- `parse_expr` / `parse_atom` / `parse_infix` — Pratt operator precedence
- Expression atom dispatch: literals, @instance, ^return, identifiers
- These are too token-granular for synth
