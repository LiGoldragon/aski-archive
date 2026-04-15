;; HISTORICAL — v0.15 design. See v0.16 for current spec.
# Synth Redesign — Sigils, Dialects, Elegance

## Current Synth Sigils

| Synth | Meaning | Produces | Example |
|-------|---------|----------|---------|
| `@Name` | Declare PascalCase | `Item::Declare` | `@Domain` |
| `@name` | Declare camelCase | `Item::Declare` | `@method` |
| `@value` | Literal value | `Item::Value` | `@value` |
| `:Name` | Reference PascalCase | `Item::Reference` | `:Type` |
| `:name` | Reference camelCase | `Item::Reference` | `:name` |
| `<name>` | Push dialect | `Item::DialectRef` | `<domain>` |
| `+item` | One or more | `Item::Cardinality` | `+@Variant` |
| `*item` | Zero or more | `Item::Cardinality` | `*(@V/ :T)` |
| `?item` | Optional | `Item::Cardinality` | `?:Type` |
| `//` | Ordered choice | Alternative | `// *@Field` |
| `!` `*` `?` `+` | Choice cardinality | On `//` line | `// !{@m}` |
| `_..._` | Literal escape | `Item::LiteralEscape` | `_:@_Self` |
| `(...)` | Delimiter rule | `Item::DelimiterRule` | `(@D <d>)` |
| `.name` | Literal dot-name | `Item::Literal` | `.set` |
| `/name` | Literal slash-name | `Item::Literal` | `/new` |
| `//` inline | Or | `Item::Or` | `@a//@A` |

## The Problem

### 1. Synth sigils collide with aski source tokens

`@` means "declare" in synth. `@` means "allocate" in aski source.
`:` means "reference" in synth. `:` means "borrow/type annotation" in source.

To match a LITERAL `@` or `:` in source, you need `_..._` escape.
This creates ugly patterns like `_:@_Self` for what should be a
simple `:@Self` pattern.

### 2. No way to distinguish "synth instruction" from "source match"

When the synth loader sees `@Name`, it ALWAYS means "synth declare."
There's no way to say "match a literal `@` token then match a name."
The escape `_@_` exists but it's syntactically awkward.

### 3. Synth can't express dialect-dependent sigil meaning

In aski source:
- Root: `@Name` in `(...)` declares a type
- Body: `@Name` allocates a variable  
- Param: `@Name` is an owned parameter

These are DIFFERENT parse actions triggered by the same sigil.
But synth has ONE meaning for `@` — "declare."

## Proposal: Two Layers in Synth

### Layer 1: Structure (what we have)

Delimiters, cardinality, dialect references, ordered choice.
These define the SHAPE of constructs. They work well.

```
(@Domain <domain>)     ;; () with PascalCase key, push domain dialect
[+(@signature)]        ;; [] with one-or-more () inside
```

### Layer 2: Token Matching (what's broken)

Matching specific aski source tokens. Currently handled by:
- `@Name` / `:Name` — but these are synth instructions, not matchers
- `_..._` — literal escape, ugly

**Proposal: Separate synth instructions from source matchers.**

What if synth notation used UPPERCASE for instructions and lowercase
for source matching?

No — that conflicts with PascalCase/camelCase distinction.

**Better proposal: synth instructions are the DEFAULT. Source matchers
use a prefix.**

Current: `_:@_Self` — ugly escape for literal `:@Self`
Proposal: Use a clean prefix for "match this literal token sequence"

### Option A: Backtick `` ` `` for literal match

`` `:@Self` `` — backtick wraps literal token sequences.
`` `~@`name `` — literal `~@` then synth `name` declare.

```
;; param.synth with backtick:
// `:@`Self        → match :@Self (borrow Self)
// `~@`Self        → match ~@Self (mut borrow Self)
// `@`Self         → match @Self (owned Self)
// `:@`@name       → match :@ then declare name
// `~@`@name       → match ~@ then declare name
// `@`@name :Type  → match @ then declare name, ref Type
// `@`@name        → match @ then declare name
```

Readable! `` `:@` `` clearly means "literal tokens `:@`".
The closing `` ` `` ends the literal, synth resumes.

### Option B: Backslash `\` for literal token

`\:\@Self` — each `\` escapes the next char as literal.

```
// \:\@Self        → match : then @ then Self
// \~\@Self        → match ~ then @ then Self
```

Too verbose. Every token needs `\`.

### Option C: Keep `_..._` but improve readability

`_:@_Self` is actually not terrible once you know the convention.
The issue is visual — two `_` chars break the flow.

### Recommendation: Option A — Backtick

Backtick `` ` `` is unused everywhere (in synth AND in aski).
It's clean, visible, and familiar (like template literals).

## Proposal: Dialect-Dependent Sigil Registration

Each dialect declares what sigils mean in its context.
This is a new section at the top of .synth files.

```
;; body.synth
;; sigil declarations:
;; @ = allocate    (creates Alloc node)
;; ~ = mutate      (creates MutAlloc or MutCall node)
;; ^ = return      (creates Return node)
;; # = iterate     (creates Iteration node)

;; rules:
+<statement>
```

The synth dialect carries sigil-to-action mappings. When the parser
enters a body dialect and encounters `@`, it knows to create an
Alloc node (not a Declare node like in root context).

### How this works in the engine

Currently, `@Name` in synth ALWAYS creates `Item::Declare`. The
engine then uses the `kind` field to decide what to do with it.

With dialect-dependent sigils:
1. The dialect defines: `@ → Alloc`
2. When synth processes `@Name` in this dialect, it creates
   `Item::Declare { kind: "Alloc", ... }` (or a new item type)
3. The engine creates an Alloc node, not a generic Declare

This makes the synth-to-node mapping explicit per dialect.

### What this enables

**param.synth becomes clean:**
```
;; sigils: :@ = borrow, ~@ = mutBorrow, @ = owned
// `:@`Self
// `~@`Self
// `@`Self
// `:@`@name
// `~@`@name
// `@`@name :Type
// `@`@name
```

Each line is short, readable, and produces the right node type.

**statement.synth becomes clean:**
```
;; sigils: @ = allocate, ~ = mutate, ^ = return
// `^`<expr>
// `@`@name :Type
// `@`@name (<expr>)
// `~@`@name .@method (<expr>)
// `~@`@name _:_:Type
// <expr>
```

**body.synth stays simple:**
```
+<statement>
```

## Proposal: Remove `/` From Delimiter Rules

The `/` between key and body is noise. Synth already knows the
key is the first item. Position defines role.

### Synth change

Current: `(@Domain/ <domain>)` — the `/` is in the synth notation
AND in the aski source.

Clean: `(@Domain <domain>)` — no `/` anywhere.

### Parser change

`parse_delimiter_rule` currently calls `expect_slash()` after reading
the key. Remove that call. Everything else stays the same.

### Aski source change

Every `.aski` file drops `/` after the key:
```aski
(Element Fire Earth Air Water)
{Point X: F64 Y: F64}
(describe [(describe :@Self Quality)])
[describe Element [(describe :@Self Quality ...)]]
{|Pi F64 3.14|}
```

### Match target separator

Currently: `(| target/ arms |)` — `/` separates target from arms.

Without `/` in general, the match needs a different separator.
Options:
- `(| target: arms |)` — `:` after target
- `(| target -> arms |)` — arrow
- `(| target | arms |)` — pipe

Or: the target is simply the expression before the first `(pattern)`:
```aski
(| @reader.atEnd
  (True) ^
  (False) [work]
|)
```

The parser reads expressions until it hits `(Pattern)`. Everything
before the first pattern arm is the target. No separator needed.

## Proposal: `{||}` for Loops

In body context, `{||}` means loop:

```aski
;; while:
{| @reader.atEnd == False
  ;; work
|}

;; infinite:
{|
  ;; work
  (| @done (True) ^ |)
|}
```

The body.synth dialect defines `{||}` as loop:
```
;; body.synth additions:
// {|<expr> <body>|}    — while loop
// {|<body>|}           — infinite loop
```

## Summary of Changes

| What | Current | Proposed |
|------|---------|----------|
| Literal match | `_:@_Self` | `` `:@`Self `` |
| Key separator | `(Name/ body)` | `(Name body)` |
| Match separator | `(| target/ arms |)` | `(| target (arm) |)` |
| Loop | `#[body]` | `{| body |}` |
| While | `#[(| cond/ arms |)]` | `{| cond body |}` |
| Iteration | `#source [body]` | Keep or `[#source body]` |
| Synth sigil | Always "declare" | Dialect-dependent |

## Impact

This is a v0.16 redesign affecting:
- Every .synth file (remove `/`, add backtick escapes)
- Every .aski file (remove `/` from keys)
- parse_delimiter_rule (remove expect_slash)
- parse_match_body (remove `/` separator logic)
- Synth loader (backtick handling)
- Synth types (dialect sigil registration?)

But the result is CLEANER aski that reads like natural structure,
not punctuation soup.
