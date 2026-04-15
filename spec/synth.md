# Synth — The Grammar Specification Language

Synth is the language that defines aski's grammar. Every
syntactic construct in aski is specified by a synth dialect
file. The synth files ARE the grammar — there is no separate
grammar specification.

Synth is part of the aski language family. No newline
significance. Whitespace is only a token separator.


## Synth Operates on Tokens

Synth rules match against the **token stream** produced by
the lexer, not against raw characters. Whitespace in aski
source is consumed by the lexer — synth never sees it.

This means synth cannot enforce adjacency. `Element/Fire`
and `Element / Fire` produce the same three tokens
(`Element`, `/`, `Fire`) and match the same synth rule.


## File Structure

Each `.synth` file defines one dialect. The filename (without
extension) IS the dialect name and becomes a DialectKind
variant.

```
Root.synth       → DialectKind::Root
Domain.synth     → DialectKind::Domain
ExprAtom.synth   → DialectKind::ExprAtom
```

A synth file contains **rules**. Rules are either:
- **Sequential** — a sequence of items matched in order
- **Ordered choice** — alternatives tried in order, prefixed
  with `//`


## Ordered Choice (`//`)

Lines starting with `//` form an ordered choice group.
The engine tries each alternative top to bottom, taking the
first one that matches:

```synth
// @Variant
// (@Variant <Type>)
// {@Variant <Struct>}
```

Order matters — put more specific patterns before general
ones.


## Items

Each synth rule is a sequence of **items**. Items are
space-separated in the synth file:

### Declare — `@Name` or `@name`

Reads a token and declares it in the current scope.
PascalCase `@Name` reads a PascalCase identifier.
camelCase `@name` reads a camelCase identifier.

```synth
@Domain          ;; reads a PascalCase name, declares it
@trait           ;; reads a camelCase name, declares it
```

### Dialect Reference — `<Name>`

Pushes into another dialect to parse a sub-construct:

```synth
<Domain>         ;; parse using Domain.synth
<Type>           ;; parse using Type.synth
<Expr>           ;; parse using Expr.synth
```

### Literal Escape — `_X_`

Matches a literal token that would otherwise conflict with
synth syntax. The underscores delimit the token:

```synth
_@_              ;; match a literal @ token in source
_~@_             ;; match literal ~ then @ tokens
_$_              ;; match a literal $ token
_^_              ;; match a literal ^ token
_*_              ;; match a literal * (not synth cardinality)
_+_              ;; match a literal + (not synth cardinality)
_?_              ;; match a literal ? (not synth cardinality)
```

Only needed for characters that have synth-level meaning:
`@ $ ~ ^ # * + ?`. All other tokens (operators, delimiters,
identifiers) can appear bare.

### Bare Tokens

Tokens that don't conflict with synth syntax appear directly:

```synth
||               ;; match logical-or operator
&&               ;; match logical-and operator
==               ;; match equality operator
-                ;; match minus operator
%                ;; match modulo operator
/                ;; match slash token
.                ;; match dot token
```

### Delimiter Matching

Delimiters in synth match their aski source delimiters.
Content between them is parsed by the specified dialect:

```synth
(<Expr>)         ;; match ( ... ) with Expr inside
[<Body>]         ;; match [ ... ] with Body inside
{<Struct>}       ;; match { ... } with Struct inside
(|<Match>|)      ;; match (| ... |) with Match inside
{|<Loop>|}       ;; match {| ... |} with Loop inside
[|<Expr>|]       ;; match [| ... |] with Expr inside
```

### Cardinality Markers

Applied to the SINGLE item immediately after them:

```synth
+<Param>         ;; one or more Param
*@Variant        ;; zero or more Variant declarations
?<Type>          ;; optional Type
```

Cardinality applies to ONE item. For multi-item repetition,
use `//` ordered choice with recursion:

```synth
;; WRONG — no grouping syntax exists
;; <ExprAnd> *(_||_ <ExprAnd>)

;; RIGHT — recursion via ordered choice
// <ExprAnd> || <ExprOr>
// <ExprAnd>
```

### String Literal

Matches a quoted string token in source:

```synth
"literal"        ;; match a string literal token
```


## Example: Root.synth

```synth
(@Module <Module>)
// *(@Domain <Domain>)
// *(@trait <TraitDecl>)
// *[@trait <TraitImpl>]
// *{@Struct <Struct>}
// *{|@Const <Type> @Literal|}
// *(|@Ffi <Ffi>|)
// ?[|<Process>|]
// *@Newtype <Type>
```

The first rule is sequential: match `(`, parse Module
inside, match `)`. Required, runs once.

The remaining rules are an ordered choice with `*` (zero
or more). For each top-level construct after the module,
try each alternative until one matches.


## Synth Does NOT Handle

- **Adjacency** — synth operates on tokens. Whether tokens
  are adjacent in source is invisible to synth.
- **Grouping for repetition** — `()` in synth always means
  "match paren delimiter." Use `//` recursion instead.
- **Expression precedence** — handled by the dialect chain
  (ExprOr → ExprAnd → ... → ExprAtom), not by synth
  mechanisms.
- **Scope resolution** — synth defines syntax. The scope
  tree (built by the engine from synth output) handles
  name resolution.
