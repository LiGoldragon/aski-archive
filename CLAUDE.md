# aski

The language that specifies sema. Six delimiters, no keywords, grammar
rules as compiler. Everything is a domain. The World IS the code.

## What Aski Is

Aski is how you define sema types. Domains, structs, traits, methods,
grammar rules — all specified in aski syntax. The compiler reads aski,
builds a World (typed binary rkyv), and codegen emits Rust.

Aski is not just for samskara or nexus — it's the specification language
for every sema type that will ever exist, from knowledge schemas to
multimedia compositions.

## Design Principles

- Grammar rules ARE the compiler — they define how aski reads itself
- No keywords — every symbol carries meaning
- Six delimiters: () Sol/identity, [] Luna/reflection, {} Saturn/structure,
  (||) Match/dispatch, [||] Iteration/tail-call, {||} Bound/constraint
- PascalCase = nouns (domains, types), camelCase = verbs (traits, methods)
- Move by default, borrow is the exception
- Everything is a domain. World is the top-level Domain
- Binary first — rkyv snapshots are canonical. Strings are projections
- String — boundary-only text (interior data = domain ordinals)

## Dialects

Aski dialects inherit the delimiter system but assign their own meanings.
nexus is an aski dialect — same six delimiters, different roles
(assert/observe/shape/constrain instead of domain/body/struct/bound).

## Key Files

- `encoder/design/v0.12/syntax.aski` — complete v0.12 spec
- `bootstrap/` — parser, tokens, AST, core, main (in aski)

## VCS

Jujutsu (`jj`) is mandatory. Always pass `-m`.
