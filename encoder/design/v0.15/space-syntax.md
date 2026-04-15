;; HISTORICAL — v0.15 design. See v0.16 for current spec.
# Space Syntax in Synth — Design Research

## The Problem

The synth currently operates on tokens stripped of whitespace. The
parser can't distinguish `X:F64` from `X : F64` from `X: F64`.
But in aski, adjacency carries meaning:

- `Type:member` — qualified path (adjacent, no spaces)
- `Field: Type` — type annotation (space after colon)
- `:@Self` — borrow param (adjacent colon-at)
- `@Self .Left` vs `@Self.Left` — field access (adjacent dot)

If synth can express adjacency rules, the language becomes more
precise and the parser can distinguish constructs that are currently
ambiguous at the token level.

## Current State

The lexer produces `Vec<Spanned>` where each `Spanned` has:
- `token: Token` — the token variant
- `start: usize` — byte position of token start
- `end: usize` — byte position of token end (exclusive)

Two tokens are **adjacent** if `token_a.end == token_b.start` (no
gap between them). Two tokens are **spaced** if `token_a.end < token_b.start`.

This information exists but is discarded — the parser never checks it.

## Proposed Synth Notation

### Option A: Explicit space token `_`

`_` between two items means "must have space." No `_` means "don't care."
A new `·` or `!_` means "must be adjacent (no space)."

```
@Field _:_ :Type      ;; Field SPACE : SPACE Type  → annotation style
@Field ·:· :Type      ;; Field:Type               → adjacent style
```

Problem: `_` is already used for literal escape `_..._`.

### Option B: `~` for adjacency (glue)

`~` between synth items means "adjacent — no space allowed between
the tokens these items produce/consume."

Default: space allowed (current behavior).

```
;; Struct fields:
@Field ~:~ :Type     ;; Field:Type — all glued (path style)
@Field : :Type       ;; Field : Type — spaces allowed (annotation)
@Field :~ :Type      ;; Field :Type — colon glued to type

;; Params:
_:~@_ Self           ;; :@Self — colon and @ are adjacent
_~@_ @name           ;; ~@name — tilde and @ adjacent
```

Problem: `~` is already the mutable sigil.

### Option C: `.` for adjacency (join)

`.` between synth items means "must be adjacent."

```
@Field .:. :Type     ;; Field:Type (all adjacent)
@Field : :Type       ;; Field : Type (spaced)
```

Problem: `.` is already field access.

### Option D: No separator = adjacent, space = spaced

The most natural: if synth items are written WITHOUT space between
them, the corresponding tokens must be adjacent. If written WITH
space, tokens may have space between them.

```
@Field:Type          ;; Field:Type (no space in synth → adjacent)
@Field : :Type       ;; Field : Type (space in synth → space ok)
@Field:  :Type       ;; Field:Type (: adjacent to Field, space to Type)
```

Problem: synth items are already separated by spaces for readability.
`@Field:Type` is hard to parse in the synth loader — where does `@Field`
end and `:Type` begin?

### Option E: `^` prefix for "adjacent to previous"

A prefix on a synth item meaning "this token must be adjacent to the
previous one." Default: spacing doesn't matter.

```
@Field ^: ^:Type     ;; Field:Type (: adjacent to Field, Type adjacent to :)
@Field : :Type       ;; Field : Type (spacing ok)
```

`^` is already return in expressions, but synth is a different context.
Still, reusing `^` is confusing.

### Option F: Bracket notation `[adjacent]`

Square brackets group items that must be adjacent:

```
[@Field : :Type]     ;; Field:Type — all adjacent
@Field : :Type       ;; Field : Type — spaced
[@Field :] :Type     ;; Field: Type — colon on field, type spaced
```

Problem: `[]` is a delimiter in aski.

### Recommendation: Option D variant — whitespace-significant synth

The cleanest approach: synth notation becomes whitespace-significant.
Items separated by space(s) mean "tokens may have space." Items
written with no space mean "tokens must be adjacent."

But the synth loader needs to be able to distinguish items written
adjacently. This works if item boundaries are unambiguous:

```
@Field:Type          ;; @Field then :Type, written adjacent
                     ;; → Field and : must be adjacent, : and Type adjacent

@Field :Type         ;; @Field then :Type, with space
                     ;; → spacing between Field and :Type doesn't matter

@Field _:_:Type      ;; @Field, literal :, then :Type
                     ;; old syntax, no adjacency info
```

The issue: `@Field:Type` — the synth loader sees `@`, reads name
"Field", then sees `:`, which starts a Reference. So `@Field` and
`:Type` are naturally separable. If there's NO whitespace between
them in the synth file, the loader can mark them as "must be adjacent."

## What Space-Awareness Enables

### 1. Struct field annotation vs path

```synth
;; struct.synth
@Field: :Type        ;; Field: Type — colon attached to field (annotation)
@Field               ;; Field — self-typed
```

The `:` attached to `@Field` (no space after Field, colon adjacent)
means annotation. In source: `Names: AskiNameTable` (space after
colon is ok, but colon is on the field side).

vs. `Type:member` — colon adjacent on BOTH sides. Different synth
pattern.

### 2. Borrow params become cleaner

```synth
;; param.synth — current uses _:@_ literal escape
;; with adjacency:
:@Self               ;; :@Self — all adjacent, one token cluster
~@Self               ;; ~@Self — all adjacent
@name :Type          ;; name Type — spaced (separate)
```

No more `_:@_` literal escapes. Adjacency is expressed by writing
the synth items without space.

### 3. Qualified paths vs spaced constructs

```synth
:Name::Name          ;; Type:member — adjacent
:Name :Name          ;; two separate type references
```

### 4. Sigil clusters

```synth
:@Name               ;; :@ adjacent (borrow + declare)
: @Name              ;; : then @ spaced (different meaning)
~@Name               ;; ~@ adjacent (mutable + declare)
```

### 5. Operator attachment

```synth
@expr?               ;; ? adjacent to expression (try-unwrap)
@expr ?              ;; ? spaced (different — maybe optional)
```

## Implementation

### Lexer

Already has span info. No change needed.

### Synth loader

When parsing synth items, track whether there was whitespace
between the current item and the previous one. Store an `adjacent`
flag on each item (or between pairs).

### Parse engine

When matching a synth item, if it's marked as "must be adjacent to
previous," check that the current token's start position equals the
previous token's end position. If not, fail the match (trigger
ordered choice backtracking).

### Synth types

```rust
pub struct SynthItem {
    pub item: Item,
    pub adjacent_to_prev: bool,  // true = no space before this
}
```

Or simpler: a wrapper flag on sequences.

## Impact Assessment

This is a foundational change — it affects:
1. Synth loader (whitespace-significant parsing)
2. Synth types (adjacency flags)
3. Parse engine (span checking during match)
4. All .synth files (may need review for intentional adjacency)

But it SIMPLIFIES many things:
- Removes most `_..._` literal escapes
- Makes param syntax cleaner (:@Self instead of _:@_Self)
- Enables struct field annotation (Field: Type)
- Disambiguates constructs that currently need ordered choice hacks

## Open Question

Should "no space in synth = must be adjacent" or should there be an
explicit adjacency marker? The former is more natural but makes the
synth loader whitespace-sensitive (currently it's not). The latter
is more explicit but adds notation.
