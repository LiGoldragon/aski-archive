;; HISTORICAL — v0.15 design. See v0.16 for current spec.
# Synth Audit — What's Real, What's Aspirational

## Status

| File | Used by parser? | Could be synth-driven? |
|------|----------------|----------------------|
| aski.synth | YES | Already is |
| module.synth | YES | Already is |
| domain.synth | YES | Already is |
| struct.synth | YES | Already is (new Field: Type syntax) |
| trait-decl.synth | YES | Already is |
| trait-impl.synth | YES | Already is |
| type-impl.synth | YES | Already is |
| ffi.synth | YES | Delegates to engine for method content |
| param.synth | NO | YES — sigil dispatch via ordered choice |
| statement.synth | NO | MOSTLY — sigil dispatch + expression fallback |
| body.synth | NO | YES — once statement works |
| method.synth | NO | YES — just needs body rules active |
| signature.synth | NO | Already accurate (same as method minus body) |
| expr.synth | NO | PARTIAL — delimiters yes, operators no (Pratt) |
| match.synth | NO | YES — target + arms |
| main.synth | PARTIAL | Imports yes, body bypassed to engine |

## What MUST stay engine-level

1. **Operator precedence** — Pratt parser with binding power. Synth
   has no precedence mechanism. The infix loop in parse_infix stays.

2. **Expression atoms** — @instance, ^return, literals, qualified paths.
   Token-level dispatch that synth can't express without literal escapes
   for every sigil.

## What CAN be synth-driven

### param.synth → replace parse_params

Currently parse_params manually checks Token::Colon, Token::Tilde,
Token::At and builds BorrowParam/MutBorrowParam/NamedParam/OwnedParam.

Synth can do this with ordered choice + literal escapes:
```
// _:@_Self          → BorrowParam("Self")
// _~@_Self          → MutBorrowParam("Self")
// _@_Self           → OwnedParam("Self")
// _:@_@name         → BorrowParam(name)
// _~@_@name         → MutBorrowParam(name)
// _@_@name _:_:Type → NamedParam(name) with TypeRef
// _@_@name          → OwnedParam(name)
```

The engine would push "param" dialect and use parse_dialect_until_close.
But the synth needs to CREATE the right node types (BorrowParam etc.)
from the Declare items. Currently Declare kind drives registration,
not node type. Need: Declare kind → node constructor mapping.

### statement.synth → replace parse_statement

The engine dispatches on sigils. Synth can do this:
```
// _^_<expr>                     → Return
// _#_[<body>]                   → Loop
// _#_<expr> [<body>]            → Iteration
// _~@_@name ._method (<expr>)   → MutCall
// _~@_@name _:_:Type            → MutAlloc
// _@_@name _:_:Type             → Alloc
// _@_@name (<expr>)             → Alloc with constructor
// <expr>                        → expression statement
```

### method.synth → already almost right

Just needs the body rules uncommented:
```
+<param>
?:Type
// ?[<body>]
// ?(|<match>|)
// ?[|<body>|]
```

Should be:
```
+<param>
?:Type
[<body>]
(|<match>|)
[|<body>|]
```

Where the body alternatives are ordered choice (try each).

### match.synth → replace parse_match_body

```
?<expr>/
+(<pattern>) <expr>
```

Remove the `[<pattern>]` alternative (not implemented).
The `<pattern>` dialect would handle variant names, string literals,
@binding, and | for or-patterns.

### body.synth → works once statement works

`+<statement>` is already correct. Just needs statement.synth to
be functional.

### main.synth → add body

```
*[:Module/ +:import//:Import]
+<statement>
```

The `+<statement>` handles the process body after imports.

## Implementation Plan

Order matters — dependencies flow upward:

1. **param.synth** — make functional, replace parse_params
2. **statement.synth** — make functional, replace parse_statement
3. **body.synth** — automatically works once statement works
4. **method.synth** — uncomment body rules, wire to engine
5. **match.synth** — make functional, replace parse_match_body
6. **main.synth** — add `+<statement>`, remove manual parse_body call

expr.synth stays documentation-only (Pratt parser is fundamental).

## Key Insight

The Declare kind (e.g., `@name` with kind "name") determines what
node type gets created. To make param.synth work, the register
system needs to map kinds to node constructors:

- `@Self` with kind from literal escape `_:@_` → constructor "BorrowParam"
- `@name` with kind from literal escape `_~@_` → constructor "MutBorrowParam"

Currently Declare creates a node with the kind as the constructor
(e.g., `constructor: "Field"` for `@Field`). For params, the
constructor needs to come from the CONTEXT (literal escape prefix),
not just the Declare kind.
