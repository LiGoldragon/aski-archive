# Aski v0 — Design Research

**Design principle: Highest signal-to-noise ratio for both humans and LLMs.**

Every syntax decision optimizes for maximum meaning per character. No keywords,
no redundancy, no ambiguity. Context-dependent delimiters over keyword
proliferation. Types as names over arbitrary variable binding. Explicit return
over implicit convention. Every symbol carries meaning — if it doesn't, it
shouldn't exist.

This is not minimalism for aesthetics. It is compression for bandwidth: the
same information in fewer tokens means faster parsing, less hallucination,
and clearer intent for both human readers and language models.

Examples: `examples/domains.aski`, `examples/structs.aski`,
`examples/traits.aski`, `examples/functions.aski`, `examples/generics.aski`

## Delimiter–Planet Mapping

The three delimiters correspond to the three planetary principles of the sema
triad. The mapping is grounded in traditional astrological symbolism (glyph
resemblance and essential nature).

### () — Sol ☉

**Glyph:** The circle is the solar glyph.

**Essential nature:** Identity, form, archetype, the law, what IS.

- Valens: "form, kingship, ordinance of the gods, intellectual light"
- Ficino: "the sole image of pure intelligence"
- Plato (Republic VI): the Sun/Good is the cause of *being*, not just visibility
- Lilly: "always direct, never retrograde" — the declaration doesn't change

**Type-level:** Domain/Enum declarations. "Domain" literally means dominion,
sovereignty. The variants ARE the identity.

**Trait declarations** use `()` wrapping `[]` — a solar envelope of lunar
content. A trait is a domain of behavior.

**Domain composition** uses `(| |)` — solar with guard markers. The composition
is a matrix: factor headers declare axes, body holds the variant grid.

### [] — Luna ☽

**Glyph:** The square brackets resemble the crescent.

**Essential nature:** Reflection, manifestation, interaction, how things change.

- Ptolemy: the Moon "shares in heating power because of the light which it
  receives from the sun" — no essential heat of its own
- Lilly: "changes nature according to the sign it is found in" — the chameleon.
  This is polymorphism: same trait, different impl per type.
- Valens: "man's life, body" — the impl is the *body* of the method
- Lilly: "embassies, voyages, envoys, messages" — methods are how things
  interact, communicate, relate
- Hellenistic doctrine: Moon "receives planetary effluents and dispenses them
  to earth" — receives the abstract contract, dispenses concrete behavior

**Type-level:** Methods, behavior, implementation blocks. How a type changes
and interacts with the world.

### {} — Saturn ♄

**Glyph:** The curly braces resemble the cross-and-curve of Saturn's glyph.

**Essential nature:** Structure, boundary, containment, skeleton.

- Cosmological: Saturn is the outermost boundary of the visible planetary system
- Abu Ma'shar: "appraising, apportioning of lands" — dividing parts into wholes
- Lilly: caves, walls, enclosed spaces — bounded containers
- Medical astrology: Saturn rules the bones and skeleton — the framework that
  holds the body together
- Lilly: if begun when Saturn is strong, a structure "may continue 465 years"
  — durability through proper structure

**Type-level:** Struct declarations. Named fields as bones. The skeleton.
Opens a full type-object context — can contain nested domains and structs.

**Expression-level:** Local binding (`Type {expr}`), function body containment.

## Trait vs Implementation

**Trait = Solar.** The archetype, the form, the law of what must exist.
A trait is "always direct, never retrograde" (Lilly) — it does not change.
The Sun is the cause of being (Plato) — a trait gives being to the category.
Form: `TraitName ([method signatures])` — solar envelope of lunar content.

**Implementation = Lunar.** The reflection that has no light of its own.
The trait gathers its reflections: `TraitName [Type [method bodies]]`.
The Moon is context-dependent: different types implement the same trait
differently. The chameleon.

## Instance References

No variable names. Types ARE names. `@` prefix marks an instance reference.
When the same type appears more than once, zero-indexed suffix disambiguates:
`@U32_0`, `@U32_1`. When a type appears once, just `@U32`.

This is deterministic — the "name" is computed from the type symbol, not
chosen by the programmer.

This eliminates: arbitrary variable names, `:` type annotation syntax, the
concept of "binding a name to a type", `let` as a keyword.

## Local Binding

`Type {expr}` — the type names what's contained, the braces hold the
expression that produces it. Same pattern as every other form in aski:
`PascalCase + delimiter`. Saturn contains.

## Domain Composition

Composite domains have a separate `(| |)` declaration that expresses their
factorization as a matrix.

Factor values are declared as row/column headers in the signature. The body
is the pure variant grid — rows correspond to first factor order, columns
to second factor order.

Fully declared headers (body is pure matrix):
```
Element (| (Polarity {@Solar @Lunar}
            Polarity {@Solar @Lunar})
  {[Fire  Air]
   [Earth Water]}
|)
```

Partially declared (first factor inline):
```
Sign (| (Element
         Modality {@Cardinal @Fixed @Mutable})
  {[@Fire  Aries       Leo         Sagittarius]
   [@Earth Capricorn   Taurus      Virgo]
   [@Air   Libra       Aquarius    Gemini]
   [@Water Cancer      Scorpio     Pisces]}
|)
```

Both headers declared (pure grid):
```
Sign (| (Element  {@Fire @Earth @Air @Water}
         Modality {@Cardinal @Fixed @Mutable})
  {[Aries       Leo         Sagittarius]
   [Capricorn   Taurus      Virgo]
   [Libra       Aquarius    Gemini]
   [Cancer      Scorpio     Pisces]}
|)
```

## Struct as Type-Object Context

Struct declarations open a full context — they can contain nested domain
declarations, nested structs, and sub-types. The `{}` is truly saturnian:
a bounded world. There are no "fields" in the traditional sense — every
entry creates a sub-type scoped to the parent.

`Color { R U8 }` — fields are implicitly named (`Color.R`) and can create a
new private type if one doesn't already exist in context. `R` is a
single-member struct wrapping `U8`, scoped to `Color`. `Color.R` and
`Color.G` are distinct types even though both wrap `U8`.

```
User {
  Variant (One Two Three)
  Name (Arthur Dorothee Adam)
  Access { Level (Minimum Medium Maximum)
           Branches (Main Development Research) }
}

NatalChart {
  SunSign Sign
  MoonSign Sign
  Rising Sign
}
;; SunSign, MoonSign, Rising are distinct types — cannot be interchanged
```

## Generics — Named Delimiters

Generic types use **named delimiters**: `Name(...)` for instantiation (no space
before paren), distinguished from domain declaration `Name (...)` (with space).

Declaration uses saturnian `{}` to bind type parameters:
`Pair{T} { First T Second T }`. Instantiation is just `Pair(F64)`.

Generic bounds in functions use the Capability domain with variants Sort,
Display, Clone, etc. A generic bound is a domain reference.

- Single bound: `[{T Display}]`
- Multiple bounds: `[{T [Sort Display]}]`
- Where clause: `{T [Sort Display]}`

## Type-Objects as Instances

Type-objects (domains, structs, traits) are also instances — they can be
used as values, have methods called on them. `$X` is sugar for `X.into_string`,
enabling metaprogramming: `Triad{(X) (Solar_$X Lunar_$X Saturnian_$X)}`
generates variant names from the type parameter's string representation.

This means `@` is for value-level instances, while bare `PascalCase` is the
type-object-as-instance. No ambiguity: `@U32_0` is a value reference,
`Solar_0` is a compound symbol name.

## Eliminated Concepts

| Concept              | Reason                                           |
|----------------------|--------------------------------------------------|
| Visibility           | Lives in module header object                    |
| async keyword        | Everything is async by default                   |
| unsafe keyword       | Not needed yet                                   |
| extern keyword       | Not needed yet                                   |
| Arbitrary var names  | Deterministic: @Type or @Type_N                  |
| Newtype/tuple        | Eliminated — even Age has a unit, so it's a struct|
| let keyword          | Replaced by Type {expr} binding                  |
| return keyword       | Tail position                                    |
| if/else              | Bool domain match                                |
| Commas               | No separators; whitespace only                   |
| Composition in decl  | Separate (| |) matrix form                       |

## Sources

- Vettius Valens, Anthology I.1
- Ptolemy, Tetrabiblos I.4
- Marsilio Ficino, De Sole (1493)
- Plato, Republic VI (508a-509b) — Analogy of the Sun
- William Lilly, Christian Astrology (1647)
- Agrippa, Three Books of Occult Philosophy
- Abu Ma'shar (9th c.)
- Emperor Julian, Hymn to King Helios
- Corpus Hermeticum / Poimandres
