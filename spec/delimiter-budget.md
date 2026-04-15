# Delimiter Budget — Per Dialect (Final)

## The Six Delimiter Pairs

```
()      Paren
[]      Bracket
{}      Brace
(| |)   ParenPipe
{| |}   BracePipe
[| |]   BracketPipe
```

## Root.synth — Top Level

```
()      Module (first), Domain, TraitDecl
[]      TraitImpl
{}      Struct
{| |}   Const
(| |)   FFI
[| |]   Process
(bare)  Newtype — PascalCase Type (undelimited)
```

ALL SIX USED. Newtype is the only undelimited root construct.


## Domain.synth — Inside (Domain ...)

```
()      data-carrying variant                 EXISTING
{}      struct variant                        EXISTING
[]      type application in variant payload   NEW
(| |)   nested domain definition              NEW
{| |}   nested struct definition              NEW
[| |]   free                                  RESERVE
```


## Struct.synth — Inside {Struct ...}

```
()      typed field                           NEW
{}      (enclosing)
[]      type application in field type        NEW (via Type.synth)
(| |)   nested domain definition              NEW
{| |}   nested struct definition              NEW
[| |]   free                                  RESERVE
```


## Type.synth — Type expressions (NEW)

```
[]      type application: [Vec Element]
$       dispatches to GenericParam.synth
@[]     instance of applied type
(bare)  simple type reference
```


## TraitDecl.synth — Inside (trait ...)

```
()      signature                             EXISTING
[]      signature block                       EXISTING
{}      free
{| |}   free
(| |)   free
[| |]   free
```


## TraitImpl.synth — Inside [trait ...]

```
[]      type impl block                       EXISTING
()      free
{}      free
{| |}   free
(| |)   free
[| |]   free
```


## Signature.synth / Param.synth

```
(all)   free — params are sigil-driven
```


## Method.synth — Inside (method ...)

```
[]      body (block)                          EXISTING
(| |)   match body                            EXISTING
[| |]   tail block                            EXISTING
()      free
{}      free
{| |}   free
```


## Statement.synth — Inside body

```
{}      loop                                  NEW
{| |}   iteration                             NEW
[| |]   early return                          EXISTING
()      constructor (via Expr → ExprAtom)
[]      inline eval (via Expr → ExprAtom)
(| |)   match (via Expr → ExprAtom)
```


## ExprAtom.synth — Leaf expressions

```
[]      inline eval                           EXISTING
(| |)   match expression                      EXISTING
{| |}   loop expression                       EXISTING
()      free
{}      free
[| |]   free
```


## Instance.synth / Mutation.synth

```
()      expression                            EXISTING
[]      free (available for type application)
{}      free
{| |}   free
(| |)   free
[| |]   free
```
