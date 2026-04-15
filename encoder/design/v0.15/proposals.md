;; HISTORICAL — v0.15 design. See v0.16 for current spec.
# v0.15 Syntax Proposals — Generics + Error Handling

## Current Token/Sigil Inventory

**Taken (have meaning in aski or synth):**
```
()  []  {}  (||)  [||]  {||}    — six delimiters
@   — declare/allocate
:   — reference/borrow/qualified path
~   — mutable
^   — return
#   — iteration
/   — key separator
.   — field/method access
+  -  *  %                      — arithmetic
==  !=  <  >  <=  >=  &&  ||   — comparison/logic
|   — or-pattern separator
;;  — comment
"   — string literal
```

**Available (tokens exist in lexer but unused in aski):**
```
?   — Question    (used in synth as Optional cardinality, NOT in expressions)
!   — Bang        (used in synth as One cardinality, NOT in expressions)
$   — Dollar      (completely unused)
&   — Ampersand   (unused in expressions)
`   — Tick        (completely unused)
,   — Comma       (unused — aski uses space separation)
_   — Underscore  (unused in expressions, used in synth _.._ escape)
=   — Equals      (single equals, unused — assignment?)
..  — Range       (RangeExclusive exists)
..= — Range       (RangeInclusive exists)
```

---

## Proposal 1: Generic Types

### The need

Stage2 uses `Vec<SemaType>`, `Option<TypeName>`, `HashMap<String, Dialect>`,
`Result<T, E>`. These must be representable in aski.

### Design A: Brace generics — `Vec<Item>`

Already in the v0.15 spec (`{Items/ List Vec<Item>}`). The `{` after
a PascalCase name in type position means "generic parameters."

```aski
{Items/ List Vec<Item>}                    ;; Vec of Item
{SemaType/ Name TypeName Form SemaTypeForm} ;; no generics
{SemaVariant/ Wraps Option<TypeName>}       ;; Option of TypeName
{Dialect/ Name String Rules Vec<Rule>}      ;; Vec of Rule
```

**Disambiguation:** At root level, `{Name/ ...}` is a struct (has `/`).
In type position (after a field name or in a type ref), `Vec<Item>`
is a generic (PascalIdent + `{` without `/`).

**Nested generics:** `Result<Vec<String> String>` — space-separated args.

**Pros:** Already in spec. Natural — braces "contain" the type params.
**Cons:** Parser must distinguish struct-at-root from generic-in-type.

### Design B: Angle generics — `Vec<Item>`

```aski
{Items/ List Vec<Item>>
{SemaVariant/ Wraps Option<TypeName>>
```

**Pros:** Familiar from Rust/C++/Java.
**Cons:** `<` and `>` are comparison operators. Context-dependent.
Parser must distinguish `a < b` (comparison) from `Vec<Item>` (generic).
This is the problem C++ has. Not clean for aski.

### Design C: Colon generics — `Vec:Item`

```aski
{Items/ List Vec:Item}
{SemaVariant/ Wraps Option:TypeName}
```

**Pros:** `:` already means "reference." `Vec:Item` reads as "Vec of Item."
**Cons:** `:` is also the qualified path separator (`Element:Fire`).
`Vec:Item` — is Item a generic param or a member? Ambiguous if Item
is camelCase. PascalCase could disambiguate (generic args are types,
members are methods). But `HashMap:String:Dialect` is ugly.

### Chosen: Design B — angle brackets — `Vec<Item>`

Already in spec. Unambiguous. The parser handles it in type position.
Synth notation for type references (`:Type`) would need to handle
the `{` lookahead after a PascalIdent.

---

## Proposal 2: Error Handling

### The need

Bootstrap uses `Result<T, String>` + `?` everywhere. Stage2 needs
a way to propagate errors without verbose match-on-every-call.

### The domain

```aski
(Result/ (Ok/ :T) (Err/ String))
```

Result is a data-carrying domain. Matching on it works:
```aski
(| @result/
  (Ok) @result.value
  (Err) ^(Result:Err @result.message)
|)
```

But this is verbose. Every fallible call needs a match block.

### Design A: `?` postfix — propagate error

```aski
@tokens lex(@source)?
@content readToString(@path)?
@sema @world.lower()?
```

`?` after an expression means: if Result is Err, return Err immediately.
If Ok, unwrap the value. Identical to Rust's `?`.

**In the parser:** `?` handled in `parse_infix` as a postfix operator.
Creates a node `TryUnwrap` with the expression as child.

**In codegen:** `expr?` emits as-is (Rust has the same operator).

**In synth:** `?` already means Optional cardinality. No conflict —
synth and expressions are different contexts.

**Pros:** Familiar. Concise. 1:1 with Rust codegen.
**Cons:** Adds a postfix operator. Needs `Result` to be a known type.

### Design B: `!` prefix — assert success

```aski
@tokens !lex(@source)
@content !readToString(@path)
```

`!` before a call means: unwrap or propagate error.

**Pros:** Prefix is more visible. `!` means "must succeed."
**Cons:** `!` is used as synth cardinality (exactly-one). Also,
`!expr` could mean "not" (logical negation) in other contexts.
Ambiguous.

### Design C: `$` error pipe

```aski
@tokens $lex(@source)
@content $readToString(@path)
```

`$` is completely unused. Could mean "try" or "pipe error."

**Pros:** No conflicts. Fresh sigil.
**Cons:** Unfamiliar. No prior art. Arbitrary.

### Design D: No special syntax — explicit match

```aski
@result lex(@source)
(| @result/
  (Ok) @result
  (Err) ^@result
|)
```

**Pros:** No new syntax. Everything explicit.
**Cons:** Extremely verbose. Every fallible call needs 4 lines.

### Chosen: Design B — angle brackets — `?` postfix

Familiar, concise, maps 1:1 to Rust, no ambiguity in expression
context. The parser adds it as a postfix operator alongside `.field`
and `.method()`.

---

## Proposal 3: Synth Loader in Aski

### The question

The synth loader is ~495 lines of Rust that reads .synth files
character-by-character. Can it be written in aski?

### What it needs

1. Read file to string (FFI)
2. Split by newlines (FFI or aski string op)
3. For each line: classify (comment, //, sequential)
4. Parse line into Items: character iteration, lookahead
5. Build Dialect/Rule/Item structs

### FFI requirements

```aski
(|StringOps/
  (lines/ :@Self Vec<String>)        ;; split by \n
  (trim/ :@Self String)              ;; strip whitespace
  (charAt/ :@Self @idx U32 U32)      ;; char at index (as u32)
  (substring/ :@Self @start U32 @end U32 String)
  (startsWith/ :@Self @prefix String Bool)
  (len/ :@Self U32)
  (isEmpty/ :@Self Bool)
  (find/ :@Self @needle String Option<U32>)
|)
```

### Feasibility

Yes. The synth loader is a text parser — exactly what aski should
be good at. The main loop is:
```
#lines.line [
  (| @line.startsWith(";;") /
    (True) ;; skip comment
    (False) (| @line.startsWith("//") /
      (True) ;; parse ordered choice
      (False) ;; parse sequential
    |)
  |)
]
```

The item parsing (character-by-character) is more involved but
doable with FFI string operations.

**Recommendation:** Write the synth loader in aski. It's a good
test of the language's capability. If aski can't parse text,
something is fundamentally wrong.

---

## Summary

| Feature | Syntax | Sigil | Context |
|---------|--------|-------|---------|
| Generics | `Vec<Item>` | `<` after PascalIdent in type position | Type references |
| Error propagation | `expr?` | `?` postfix in expressions | Expression |
| Synth loader | Written in aski | N/A | Module |
