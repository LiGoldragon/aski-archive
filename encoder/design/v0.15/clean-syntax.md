;; HISTORICAL — v0.15 design. See v0.16 for current spec.
# Clean Syntax — Maximizing Synth, Minimizing Noise

## Problem

The current v0.15 syntax has accumulated cruft:
- `/` after every key is noise — synth knows position
- `#[body]` for loops is ugly — should use a delimiter
- Sigils are context-dependent but this isn't formalized
- Synth drives structure but engine handles 8+ constructs directly
- Dialects assign meaning to delimiters, but we're underusing this

## Proposal: Remove `/` — Position IS Meaning

Synth defines what each position means in each delimiter context.
The first name IS the key. No separator needed.

### Current → Clean

```aski
;; Current                              ;; Clean
(Element/ Fire Earth Air Water)         (Element Fire Earth Air Water)
{Point/ X: F64 Y: F64}                 {Point X: F64 Y: F64}
(describe/ [(describe/ :@Self Quality)])(describe [(describe :@Self Quality)])
[describe/ Element [methods]]           [describe Element [methods]]
{|Pi/ F64 3.14|}                        {|Pi F64 3.14|}
(|Cast/ (toF32/ @Self F32)|)            (|Cast (toF32 @Self F32)|)
{module/ Element Quality describe}      {module Element Quality describe}
```

The `/` was for humans. But the CASING already tells you:
- `(Element ...)` — PascalCase in `()` = Domain
- `(describe ...)` — camelCase in `()` = TraitDecl
- `{Point ...}` — PascalCase in `{}` = Struct
- `{module ...}` — camelCase in `{}` = Module
- `[describe ...]` — camelCase in `[]` = TraitImpl

Synth already distinguishes these via `@Domain` (Pascal) vs `@trait`
(camel). Removing `/` changes nothing for the parser.

### Synth without `/`

Current:
```
// !{@module/ <module>}
// *(@Domain/ <domain>)
```

Clean:
```
// !{@module <module>}
// *(@Domain <domain>)
```

The synth `@Domain` reads one PascalIdent as the key. Everything
after is the body (pushed as dialect). No `/` token needed.

## Proposal: Dialect-Dependent Delimiter Semantics

Each delimiter means something different in each dialect. This is
already true — we just need to formalize it.

### Root dialect (aski.synth)
```
()    Domain, TraitDecl, TraitImpl signature
[]    TraitImpl
{}    Module, Struct
{||}  Const
(||)  FFI
[||]  Process
```

### Body dialect (inside methods)
```
()    Group, Constructor
[]    InlineEval, Block
{}    StructConstruct
{||}  LOOP ← currently unused!
(||)  Match
[||]  TailBlock
```

`{||}` is FREE inside bodies. It should mean **loop**.

### Param dialect (inside method signatures)
```
:@   Immutable borrow (sigil cluster)
~@   Mutable borrow
@    Owned
```

No delimiters in params — just sigils.

## Proposal: `{||}` for Loops in Body Context

Current (ugly):
```aski
# [
  (| @reader.atEnd/ (True) ^ (False) [
    ;; work
  ] |)
]
```

Clean:
```aski
{| @reader.atEnd == False
  ;; work
|}
```

Or infinite loop:
```aski
{|
  ;; work
  (| @reader.atEnd (True) ^ |)
|}
```

The `{||}` delimiter in body context = **loop**. The optional
content before the first newline is the **condition** (while).
The body runs while the condition is true. `^` breaks.

### Synth for loops
```
;; body dialect:
// {|<expr> <body>|}    — while loop
// {|<body>|}           — infinite loop
```

This replaces `#[body]` entirely. The `#` sigil is freed up.

## Proposal: Clean Iteration Without `#`

Current: `#@Self.List.item [StdOut @Item.Name]`

What if iteration uses `[]` with a source:
```aski
[@Self.List.item
  StdOut @Item.Name
]
```

The `[]` in body context, when the first expression is a
method/field chain (not a statement), means "for each."

Or keep `#` but cleaner:
```aski
#@Self.List.item
  StdOut @Item.Name
```

Where `#` takes an expression and the indented block is the body.
No `[]` needed — indentation-sensitive? No, aski isn't indentation-
sensitive. Stick with `[]`.

Actually, simplest clean syntax:
```aski
[@Self.List.item [StdOut @Item.Name]]
```

The outer `[]` is a body/eval block. The inner `[]` is the
iteration body. The first item in the outer `[]` is the source.

Hmm, this is ambiguous with inline eval. Let me keep iteration
with a sigil but clean:

```aski
[#@Self.List.item
  StdOut @Item.Name
]
```

`[#source body]` — bracket with `#` prefix on the source.
The `#` IS inside the bracket, not outside. This is a dialect
rule for `[]` in body context:

```
;; body dialect for []:
// [<body>]            — inline eval / block
// [_#_<expr> <body>]  — iteration
```

## Proposal: Dialect-Dependent Sigils

Sigils have intuitive meaning that shifts by context:

| Sigil | Root | Body | Param |
|-------|------|------|-------|
| `@` | declare type/field | allocate variable | owned param |
| `:` | reference type | type annotation | borrow |
| `~` | (unused) | mutate | mutable borrow |
| `^` | (unused) | return / break | (unused) |
| `#` | (unused) | iterate source | (unused) |
| `$` | (unused) | generic type | (unused) |
| `?` | optional (synth) | try-unwrap | (unused) |

The MEANING is consistent — `@` always means "this is mine" (declare/
allocate/own). `:` always means "this references something" (type ref/
borrow). `~` always means "change" (mutate/mutable). `^` always means
"up/out" (return/break). `#` always means "many" (iterate).

## Proposal: Method Bodies Without Extra Delimiters

Current:
```aski
(describe :@Self Quality (|
  (Fire) Passionate
  (Earth) Grounded
|))
```

The method is `(describe ...)` and the match body is `(| ... |)`.
Two delimiter levels. What if the method body type is determined
by the CONTENT, not an explicit delimiter?

```aski
(describe :@Self Quality
  (Fire) Passionate
  (Earth) Grounded
)
```

If the content after params + return type starts with `(Pattern)`,
it's a match body. If it starts with a statement, it's a block body.
The engine infers the body type.

But this requires lookahead. And it's ambiguous: `(Fire)` could be
a constructor call or a pattern. Better to keep explicit delimiters.

Actually — the match `(||)` and block `[]` delimiters ARE clean.
The issue is nesting inside methods:

```aski
(add :@Self U32 [^(@Self.Left + @Self.Right)])
```

This is already clean! One-liner method with block body `[...]`.
The verbose match example:

```aski
(describe :@Self Quality (|
  (Fire) Passionate
  (Earth) Grounded
  (Air) Intellectual
  (Water) Intuitive
|))
```

This is also fine. The `(|...|)` is the match delimiter. No problem.

## What Actually Needs to Change

### Must do (clear wins):
1. **Remove `/` separator** — position IS meaning
2. **`{||}` for loops** in body context — replaces ugly `#[body]`
3. **Make all 8 unused synth dialects functional**

### Consider (need more thought):
4. **Iteration syntax** — `[#source body]` vs `#source [body]`
5. **Formalize dialect-dependent sigil semantics**
6. **Method body inference** (probably not worth the complexity)

## Impact

Removing `/` changes EVERY .aski file and EVERY .synth delimiter rule.
It's a v0.16 change — clean break, not incremental.

But the parser change is SMALL: `parse_delimiter_rule` currently reads
key then `/` then body. Without `/`, it reads key then body. One fewer
`expect_slash()` call. The synth just drops `/` from delimiter rules.
