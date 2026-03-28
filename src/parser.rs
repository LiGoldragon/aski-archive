use chumsky::prelude::*;

use crate::ast::*;
use crate::lexer::Token;

/// Convenience type for our parser's span — byte offsets.
type PSpan = std::ops::Range<usize>;

/// Create a parser that matches a specific token.
fn tok(expected: Token) -> impl Parser<Token, Token, Error = Simple<Token>> + Clone {
    filter(move |t: &Token| *t == expected).labelled("token")
}

/// Match a PascalCase identifier and extract its string.
fn pascal() -> impl Parser<Token, String, Error = Simple<Token>> + Clone {
    filter_map(|span, t: Token| match t {
        Token::PascalIdent(s) => Ok(s),
        _ => Err(Simple::custom(span, "expected PascalCase identifier")),
    })
}

/// Match a camelCase identifier and extract its string.
fn camel() -> impl Parser<Token, String, Error = Simple<Token>> + Clone {
    filter_map(|span, t: Token| match t {
        Token::CamelIdent(s) => Ok(s),
        _ => Err(Simple::custom(span, "expected camelCase identifier")),
    })
}

/// Match an integer literal.
fn integer() -> impl Parser<Token, i64, Error = Simple<Token>> + Clone {
    filter_map(|span, t: Token| match t {
        Token::Integer(v) => Ok(v),
        _ => Err(Simple::custom(span, "expected integer")),
    })
}

/// Match a float literal.
fn float() -> impl Parser<Token, f64, Error = Simple<Token>> + Clone {
    filter_map(|span, t: Token| match t {
        Token::Float(s) => s
            .parse::<f64>()
            .map_err(|_| Simple::custom(span, "invalid float")),
        _ => Err(Simple::custom(span, "expected float")),
    })
}

/// Match a string literal.
fn string_lit() -> impl Parser<Token, String, Error = Simple<Token>> + Clone {
    filter_map(|span, t: Token| match t {
        Token::StringLit(s) => Ok(s),
        _ => Err(Simple::custom(span, "expected string literal")),
    })
}

/// Match an ordinal suffix `_N`.
fn ordinal_suffix() -> impl Parser<Token, u32, Error = Simple<Token>> + Clone {
    filter_map(|span, t: Token| match t {
        Token::OrdinalSuffix(n) => Ok(n),
        _ => Err(Simple::custom(span, "expected ordinal suffix")),
    })
}

/// Skip optional newlines.
fn skip_newlines() -> impl Parser<Token, (), Error = Simple<Token>> + Clone {
    tok(Token::Newline).repeated().ignored()
}

/// Type reference parser.
fn type_ref() -> impl Parser<Token, TypeRef, Error = Simple<Token>> + Clone {
    recursive(|tr| {
        let self_type = filter(|t: &Token| *t == Token::PascalIdent("Self".into()))
            .map(|_| TypeRef::SelfType);

        // Named type, possibly parameterized: `Vec(T)` or just `Vec`
        let named = pascal().then(
            tr.clone()
                .repeated()
                .at_least(1)
                .delimited_by(tok(Token::LParen), tok(Token::RParen))
                .or_not(),
        ).map(|(name, params)| {
            if name == "Self" && params.is_none() {
                TypeRef::SelfType
            } else if let Some(params) = params {
                TypeRef::Parameterized(name, params)
            } else {
                TypeRef::Named(name)
            }
        });

        // Immutable borrow: `&T` or `&'a T`
        let borrow = tok(Token::Ampersand)
            .ignore_then(
                tok(Token::Tick)
                    .ignore_then(camel())
                    .or_not(),
            )
            .then(tr.clone())
            .map(|(lt, inner)| TypeRef::Borrow(lt, Box::new(inner)));

        // Mutable borrow: `~T` or `~'a T`
        let mut_borrow = tok(Token::Tilde)
            .ignore_then(
                tok(Token::Tick)
                    .ignore_then(camel())
                    .or_not(),
            )
            .then(tr.clone())
            .map(|(lt, inner)| TypeRef::MutBorrow(lt, Box::new(inner)));

        // Closure type: `[T T | ReturnType]`
        let closure_type = tr.clone()
            .repeated()
            .then_ignore(tok(Token::Pipe))
            .then(tr.clone())
            .delimited_by(tok(Token::LBracket), tok(Token::RBracket))
            .map(|(inputs, output)| TypeRef::Closure(inputs, Box::new(output)));

        // Order matters — try most specific first
        choice((
            borrow,
            mut_borrow,
            closure_type,
            self_type,
            named,
        ))
    })
}

/// Generic parameter list: `{T Display}` or `{T [Display Clone]}` or `{'a}`
fn generic_params() -> impl Parser<Token, Vec<GenericParam>, Error = Simple<Token>> + Clone {
    let lifetime_param = tok(Token::Tick)
        .ignore_then(camel())
        .map(|name| GenericParam {
            name,
            bounds: vec![],
            is_lifetime: true,
        });

    let bounds_list = pascal()
        .repeated()
        .at_least(1)
        .delimited_by(tok(Token::LBracket), tok(Token::RBracket));

    let type_param = pascal()
        .then(
            choice((
                bounds_list.clone(),
                pascal().map(|s| vec![s]),
            ))
            .or_not(),
        )
        .map(|(name, bounds)| GenericParam {
            name,
            bounds: bounds.unwrap_or_default(),
            is_lifetime: false,
        });

    let param = choice((lifetime_param, type_param));

    param
        .repeated()
        .at_least(1)
        .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
}

/// Parse a contract: `#(condition)`
fn contract() -> impl Parser<Token, Contract, Error = Simple<Token>> + Clone {
    tok(Token::Hash)
        .ignore_then(
            // For the MVP, just capture everything inside the parens as raw tokens
            // and convert to a simple expression
            filter(|t: &Token| *t != Token::RParen)
                .repeated()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|_tokens, span: PSpan| Contract {
            kind: ContractKind::Requires, // pre vs post determined by position
            condition: vec![],
            span,
        })
}

/// Expression parser (recursive).
fn expr_parser() -> impl Parser<Token, Spanned<Expr>, Error = Simple<Token>> + Clone {
    recursive(|expr| {
        let int_lit = integer()
            .map_with_span(|v, span| Spanned::new(Expr::IntLit(v), span));

        let float_lit = float()
            .map_with_span(|v, span| Spanned::new(Expr::FloatLit(v), span));

        let str_lit = string_lit()
            .map_with_span(|s, span| Spanned::new(Expr::StringLit(s), span));

        let stub = tok(Token::Stub)
            .map_with_span(|_, span| Spanned::new(Expr::Stub, span));

        // Instance reference: `@Type` or `@Type_N` or positional `@0` `@1`
        let positional_ref = tok(Token::At)
            .ignore_then(integer())
            .map_with_span(|n, span| {
                Spanned::new(Expr::PositionalRef(n as u32), span)
            });

        let instance_ref = tok(Token::At)
            .ignore_then(pascal())
            .then(ordinal_suffix().or_not())
            .map_with_span(|(name, ord), span| {
                Spanned::new(Expr::InstanceRef(name, ord), span)
            });

        // Const reference: `!Name`
        let const_ref = tok(Token::Bang)
            .ignore_then(pascal())
            .map_with_span(|name, span| Spanned::new(Expr::ConstRef(name), span));

        // Return: `^expr`
        let return_expr = tok(Token::Caret)
            .ignore_then(expr.clone())
            .map_with_span(|e, span| Spanned::new(Expr::Return(Box::new(e)), span));

        // Yield: `>expr`
        let yield_expr = tok(Token::Yield)
            .ignore_then(expr.clone())
            .map_with_span(|e, span| Spanned::new(Expr::YieldExpr(Box::new(e)), span));

        // Named instantiation: `Name(args)` — PascalCase followed immediately by (
        let instantiation = pascal()
            .then(
                expr.clone()
                    .repeated()
                    .delimited_by(tok(Token::LParen), tok(Token::RParen)),
            )
            .map_with_span(|(name, args), span| {
                Spanned::new(Expr::Instantiation(name, args), span)
            });

        // Inline evaluation: `[expr expr ...]` — Luna brackets with expressions inside
        let inline_eval = skip_newlines()
            .ignore_then(expr.clone())
            .separated_by(skip_newlines())
            .at_least(1)
            .allow_trailing()
            .then_ignore(skip_newlines())
            .delimited_by(tok(Token::LBracket), tok(Token::RBracket))
            .map_with_span(|exprs, span| Spanned::new(Expr::InlineEval(exprs), span));

        // Universal match: `(| targets (pattern) result ... |)`
        let wildcard_pat = tok(Token::Underscore)
            .map(|_| Pattern::Wildcard);

        let variant_pat = pascal()
            .map(|name| Pattern::Variant(name, None));

        // Single pattern: variant or wildcard
        let single_pattern = choice((wildcard_pat.clone(), variant_pat.clone()));

        // Or-pattern: `Fire | Air` — multiple patterns separated by |
        let or_pattern = single_pattern.clone()
            .separated_by(tok(Token::Pipe))
            .at_least(1)
            .map(|pats| {
                if pats.len() == 1 {
                    pats.into_iter().next().unwrap()
                } else {
                    Pattern::Or(pats)
                }
            });

        // Match arm patterns: space-separated (one per target) inside ()
        let arm_patterns = or_pattern
            .separated_by(skip_newlines())
            .at_least(1)
            .delimited_by(tok(Token::LParen), tok(Token::RParen));

        // Match arm body: a single expression (value, string, instance ref, inline eval, etc.)
        let match_arm = skip_newlines()
            .ignore_then(arm_patterns)
            .then(skip_newlines().ignore_then(expr.clone()))
            .map_with_span(|(patterns, body_expr), span| {
                MatchArm { patterns, body: vec![body_expr], span }
            });

        // Match target: specifically @Instance, @0, [computed], or dotted access on those.
        // Targets are NOT arbitrary expressions — they are instance refs or computed brackets.
        let match_target_positional = tok(Token::At)
            .ignore_then(integer())
            .map_with_span(|n, span| Spanned::new(Expr::PositionalRef(n as u32), span));

        let match_target_instance = tok(Token::At)
            .ignore_then(pascal())
            .then(ordinal_suffix().or_not())
            .map_with_span(|(name, ord), span| Spanned::new(Expr::InstanceRef(name, ord), span));

        // Allow .field access on match targets: @Sign.element
        let match_target_atom = choice((
            match_target_positional,
            match_target_instance,
        ));

        let match_target = match_target_atom
            .then(
                tok(Token::Dot)
                    .ignore_then(choice((pascal(), camel())))
                    .repeated(),
            )
            .foldl(|base, field| {
                let span = base.span.start..base.span.end + field.len() + 1;
                Spanned::new(Expr::Access(Box::new(base), field), span)
            });

        // Also allow [computed] as a match target
        let match_target_computed = skip_newlines()
            .ignore_then(expr.clone())
            .separated_by(skip_newlines())
            .at_least(1)
            .allow_trailing()
            .then_ignore(skip_newlines())
            .delimited_by(tok(Token::LBracket), tok(Token::RBracket))
            .map_with_span(|exprs, span| Spanned::new(Expr::InlineEval(exprs), span));

        let any_match_target = choice((match_target_computed, match_target));

        let match_expr = skip_newlines()
            .ignore_then(any_match_target.separated_by(skip_newlines()).at_least(1))
            .then(
                match_arm.separated_by(skip_newlines()).at_least(1)
            )
            .then_ignore(skip_newlines())
            .delimited_by(tok(Token::CompositionOpen), tok(Token::CompositionClose))
            .map_with_span(|(targets, arms), span| {
                Spanned::new(
                    Expr::MatchExpr(MatchExprData { targets, arms }),
                    span,
                )
            });

        // Grouping: `(expr)`
        let group = expr
            .clone()
            .delimited_by(tok(Token::LParen), tok(Token::RParen))
            .map_with_span(|e, span| Spanned::new(Expr::Group(Box::new(e)), span));

        // Bare PascalCase — could be a type name in various contexts
        let pascal_bare = pascal()
            .map_with_span(|name, span| {
                Spanned::new(Expr::InstanceRef(name, None), span)
            });

        // Bare camelCase — method/function reference
        let camel_bare = camel()
            .map_with_span(|name, span| {
                Spanned::new(Expr::InstanceRef(name, None), span)
            });

        // Atom — the simplest expressions
        let atom = choice((
            stub,
            const_ref,
            return_expr,
            yield_expr,
            match_expr,
            positional_ref,
            instance_ref,
            float_lit,
            int_lit,
            str_lit,
            instantiation,
            inline_eval,
            group,
            pascal_bare,
            camel_bare,
        ));

        // Dot access chain: `expr.name`
        let dotted = atom
            .then(
                tok(Token::Dot)
                    .ignore_then(choice((pascal(), camel())))
                    .repeated(),
            )
            .foldl(|base, field| {
                let span = base.span.start..base.span.end + field.len() + 1;
                Spanned::new(Expr::Access(Box::new(base), field), span)
            });

        // Error propagation: `expr?`
        let propagated = dotted
            .then(tok(Token::Question).or_not())
            .map_with_span(|(e, q), span| {
                if q.is_some() {
                    Spanned::new(Expr::Propagate(Box::new(e)), span)
                } else {
                    e
                }
            });

        // Binary operators with proper precedence (PEMDAS)
        // Level 1 (highest): *, /, %
        let mul_op = choice((
            tok(Token::Star).to(BinOp::Mul),
            tok(Token::Slash).to(BinOp::Div),
            tok(Token::Percent).to(BinOp::Rem),
        ));

        let mul_expr = propagated
            .clone()
            .then(mul_op.then(propagated).repeated())
            .foldl(|left, (op, right)| {
                let span = left.span.start..right.span.end;
                Spanned::new(Expr::BinOp(Box::new(left), op, Box::new(right)), span)
            });

        // Level 2: +, -
        let add_op = choice((
            tok(Token::Plus).to(BinOp::Add),
            tok(Token::Minus).to(BinOp::Sub),
        ));

        let add_expr = mul_expr
            .clone()
            .then(add_op.then(mul_expr).repeated())
            .foldl(|left, (op, right)| {
                let span = left.span.start..right.span.end;
                Spanned::new(Expr::BinOp(Box::new(left), op, Box::new(right)), span)
            });

        // Level 3: comparison ==, !=, <, >, <=, >=
        let cmp_op = choice((
            tok(Token::Neq).to(BinOp::Neq),
            tok(Token::Gte).to(BinOp::Gte),
            tok(Token::Lte).to(BinOp::Lte),
            tok(Token::Eq).to(BinOp::Eq),
            tok(Token::Yield).to(BinOp::Gt),
        ));

        let cmp_expr = add_expr
            .clone()
            .then(cmp_op.then(add_expr).repeated())
            .foldl(|left, (op, right)| {
                let span = left.span.start..right.span.end;
                Spanned::new(Expr::BinOp(Box::new(left), op, Box::new(right)), span)
            });

        // Level 4: && (and)
        let and_expr = cmp_expr
            .clone()
            .then(tok(Token::And).to(BinOp::And).then(cmp_expr).repeated())
            .foldl(|left, (op, right)| {
                let span = left.span.start..right.span.end;
                Spanned::new(Expr::BinOp(Box::new(left), op, Box::new(right)), span)
            });

        // Level 5 (lowest): || (or)
        let or_expr = and_expr
            .clone()
            .then(tok(Token::Or).to(BinOp::Or).then(and_expr).repeated())
            .foldl(|left, (op, right)| {
                let span = left.span.start..right.span.end;
                Spanned::new(Expr::BinOp(Box::new(left), op, Box::new(right)), span)
            });

        or_expr
    })
}

/// Statement in a function body — either a binding or an expression.
fn statement() -> impl Parser<Token, Spanned<Expr>, Error = Simple<Token>> + Clone {
    let expr = expr_parser();

    // Binding: `Type.new(expr)` or `Type_N.new(expr)`
    let binding = pascal()
        .then(ordinal_suffix().or_not())
        .then_ignore(tok(Token::Dot))
        .then_ignore(filter(|t: &Token| *t == Token::CamelIdent("new".into())))
        .then(
            expr.clone()
                .repeated()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|((name, ord), args), span| {
            // If single arg, use it directly; if multiple, use first
            let value = if args.len() == 1 {
                args.into_iter().next().unwrap()
            } else if args.is_empty() {
                Spanned::new(Expr::Stub, span.clone())
            } else {
                args.into_iter().next().unwrap()
            };
            Spanned::new(Expr::Binding(name, ord, Box::new(value)), span)
        });

    // Mutable rebinding: `~@Var.new(expr)`
    let mut_bind = tok(Token::Tilde)
        .ignore_then(tok(Token::At))
        .ignore_then(pascal())
        .then(ordinal_suffix().or_not())
        .then_ignore(tok(Token::Dot))
        .then_ignore(filter(|t: &Token| *t == Token::CamelIdent("new".into())))
        .then(
            expr.clone()
                .repeated()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|((name, ord), args), span| {
            let value = if args.len() == 1 {
                args.into_iter().next().unwrap()
            } else if args.is_empty() {
                Spanned::new(Expr::Stub, span.clone())
            } else {
                args.into_iter().next().unwrap()
            };
            Spanned::new(Expr::MutBind(name, ord, Box::new(value)), span)
        });

    choice((
        mut_bind,
        binding,
        expr,
    ))
}

/// Function body: `{ stmts }` or `{ ___ }`
fn body() -> impl Parser<Token, Body, Error = Simple<Token>> + Clone {
    let stub_body = tok(Token::Stub).map(|_| Body::Stub);

    let block_body = skip_newlines()
        .ignore_then(
            statement()
                .separated_by(skip_newlines())
                .allow_trailing(),
        )
        .then_ignore(skip_newlines())
        .map(Body::Block);

    choice((stub_body, block_body))
        .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
}

/// Method signature for trait declarations.
fn method_sig() -> impl Parser<Token, MethodSig, Error = Simple<Token>> + Clone {
    let pre_contracts = contract().repeated();

    camel()
        .then(generic_params().or_not())
        .then(
            type_ref()
                .repeated()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .then(type_ref().or_not())
        .then(pre_contracts)
        .then(body().or_not())
        .then(contract().repeated())
        .map_with_span(
            |((((((name, generics), inputs), output), pre_c), default_body), post_c), span| {
                let mut contracts = pre_c;
                for mut c in post_c {
                    c.kind = ContractKind::Ensures;
                    contracts.push(c);
                }
                MethodSig {
                    name,
                    inputs,
                    output,
                    generic_params: generics.unwrap_or_default(),
                    default_body,
                    contracts,
                    span,
                }
            },
        )
}

/// Method definition for impl blocks — same as method_sig but body is required.
fn method_def() -> impl Parser<Token, MethodDef, Error = Simple<Token>> + Clone {
    let pre_contracts = contract().repeated();

    // Associated type: `Factor Element` — PascalCase PascalCase inside impl
    // This will be handled separately.

    camel()
        .then(generic_params().or_not())
        .then(
            type_ref()
                .repeated()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .then(type_ref().or_not())
        .then(pre_contracts)
        .then(body())
        .then(contract().repeated())
        .map_with_span(
            |((((((name, generics), inputs), output), pre_c), body), post_c), span| {
                let mut contracts = pre_c;
                for mut c in post_c {
                    c.kind = ContractKind::Ensures;
                    contracts.push(c);
                }
                MethodDef {
                    name,
                    inputs,
                    output,
                    generic_params: generics.unwrap_or_default(),
                    body,
                    contracts,
                    span,
                }
            },
        )
}

// === Top-level item parsers ===

/// Domain declaration: `Name (Variant1 Variant2 ...)`
/// A domain is PascalCase followed by space then `(` with PascalCase names inside.
fn domain_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    pascal()
        .then(
            skip_newlines()
                .ignore_then(
                    pascal()
                        .then(
                            type_ref()
                                .delimited_by(tok(Token::LParen), tok(Token::RParen))
                                .or_not(),
                        )
                        .map_with_span(|(name, wraps), span| Variant {
                            name,
                            wraps,
                            span,
                        }),
                )
                .separated_by(skip_newlines())
                .allow_trailing()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|(name, variants), span| {
            Item::Domain(DomainDecl {
                name,
                variants,
                span,
            })
        })
}

/// Struct declaration: `Name { SubType Type ... }`
fn struct_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    let const_field = tok(Token::Bang)
        .ignore_then(pascal())
        .then(type_ref())
        .then(body().or_not())
        .map_with_span(|((name, tr), val), span| ConstDecl {
            name,
            type_ref: tr,
            value: val,
            span,
        });

    let field = pascal()
        .then(type_ref())
        .map_with_span(|(name, tr), span| Field {
            name,
            type_ref: tr,
            span,
        });

    enum StructEntry {
        Field(Field),
        Const(ConstDecl),
    }

    let entry = choice((
        const_field.map(StructEntry::Const),
        field.map(StructEntry::Field),
    ));

    pascal()
        .then(
            skip_newlines()
                .ignore_then(entry)
                .separated_by(skip_newlines())
                .allow_trailing()
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBrace), tok(Token::RBrace)),
        )
        .map_with_span(|(name, entries), span| {
            let mut fields = Vec::new();
            let mut consts = Vec::new();
            for e in entries {
                match e {
                    StructEntry::Field(f) => fields.push(f),
                    StructEntry::Const(c) => consts.push(c),
                }
            }
            Item::Struct(StructDecl {
                name,
                fields,
                consts,
                span,
            })
        })
}

/// Trait declaration: `Name (SuperTraits... [method signatures])`
fn trait_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    // Inside the () we have: optional supertraits (PascalCase names),
    // then a [] containing method sigs, associated types, associated consts.

    let associated_type = pascal()
        .then(generic_params().or_not())
        .map_with_span(|(name, gp), span| AssociatedType {
            name,
            generic_params: gp.unwrap_or_default(),
            span,
        });

    let associated_const = tok(Token::Bang)
        .ignore_then(pascal())
        .then(type_ref())
        .map_with_span(|(name, tr), span| ConstDecl {
            name,
            type_ref: tr,
            value: None,
            span,
        });

    enum TraitEntry {
        Method(MethodSig),
        AssocType(AssociatedType),
        AssocConst(ConstDecl),
    }

    let trait_entry = choice((
        associated_const.map(TraitEntry::AssocConst),
        method_sig().map(TraitEntry::Method),
        associated_type.map(TraitEntry::AssocType),
    ));

    let methods_block = skip_newlines()
        .ignore_then(trait_entry)
        .separated_by(skip_newlines())
        .allow_trailing()
        .then_ignore(skip_newlines())
        .delimited_by(tok(Token::LBracket), tok(Token::RBracket));

    // Supertraits: zero or more PascalCase names before the []
    let supertrait_names = pascal().repeated();

    pascal()
        .then(generic_params().or_not())
        .then(
            skip_newlines()
                .ignore_then(supertrait_names)
                .then(methods_block)
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|((name, gp), (supertraits, entries)), span| {
            let mut methods = Vec::new();
            let mut associated_types = Vec::new();
            let mut associated_consts = Vec::new();
            for e in entries {
                match e {
                    TraitEntry::Method(m) => methods.push(m),
                    TraitEntry::AssocType(t) => associated_types.push(t),
                    TraitEntry::AssocConst(c) => associated_consts.push(c),
                }
            }
            Item::Trait(TraitDecl {
                name,
                supertraits,
                methods,
                associated_types,
                associated_consts,
                generic_params: gp.unwrap_or_default(),
                span,
            })
        })
}

/// Trait impl: `TraitName [TypeName [methods...]]`
/// Or inherent impl: `TypeName [methods...]`
fn impl_block() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    // An impl entry inside []: either an associated const, associated type, or method
    enum ImplEntry {
        Method(MethodDef),
        AssocType(String, TypeRef),
        AssocConst(ConstDecl),
    }

    let assoc_const_impl = tok(Token::Bang)
        .ignore_then(pascal())
        .then(type_ref())
        .then(body().or_not())
        .map_with_span(|((name, tr), val), span| {
            ImplEntry::AssocConst(ConstDecl {
                name,
                type_ref: tr,
                value: val,
                span,
            })
        });

    // Associated type assignment: `Factor Element` (PascalCase PascalCase, no parens)
    let assoc_type_impl = pascal()
        .then(type_ref())
        .map(|(name, tr)| ImplEntry::AssocType(name, tr));

    let impl_entry = choice((
        assoc_const_impl,
        method_def().map(ImplEntry::Method),
        assoc_type_impl,
    ));

    // Inner impl block for one type: `TypeName [entries...]`
    // Or blanket: `{T Bound} [entries...]`
    let blanket_target = generic_params()
        .map(|params| {
            // First param is the type variable, rest contribute bounds
            if let Some(first) = params.first() {
                ImplTarget::Blanket {
                    param: first.name.clone(),
                    bounds: first.bounds.clone(),
                }
            } else {
                ImplTarget::Concrete("???".into())
            }
        });

    let concrete_target = pascal().map(ImplTarget::Concrete);

    let impl_target = choice((blanket_target, concrete_target));

    let type_impl = impl_target
        .then(
            skip_newlines()
                .ignore_then(impl_entry)
                .separated_by(skip_newlines())
                .allow_trailing()
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBracket), tok(Token::RBracket)),
        )
        .map_with_span(|(target, entries), span| {
            let mut methods = Vec::new();
            let mut associated_types = Vec::new();
            let mut associated_consts = Vec::new();
            for e in entries {
                match e {
                    ImplEntry::Method(m) => methods.push(m),
                    ImplEntry::AssocType(n, t) => associated_types.push((n, t)),
                    ImplEntry::AssocConst(c) => associated_consts.push(c),
                }
            }
            TypeImpl {
                target,
                methods,
                associated_types,
                associated_consts,
                span,
            }
        });

    // Trait impl: Name [TypeImpl TypeImpl ...]
    // Or inherent impl: Name [methods directly...]
    // The distinction: trait impl has nested [], inherent doesn't.
    // For the MVP, we try trait impl first (has inner [] blocks),
    // then fall back to inherent (methods directly in []).

    let trait_impl = pascal()
        .then(
            skip_newlines()
                .ignore_then(type_impl)
                .separated_by(skip_newlines())
                .allow_trailing()
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBracket), tok(Token::RBracket)),
        )
        .map_with_span(|(name, impls), span| {
            Item::TraitImpl(TraitImplDecl {
                trait_name: name,
                impls,
                span,
            })
        });

    let inherent_impl = pascal()
        .then(
            skip_newlines()
                .ignore_then(method_def())
                .separated_by(skip_newlines())
                .allow_trailing()
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBracket), tok(Token::RBracket)),
        )
        .map_with_span(|(name, methods), span| {
            Item::InherentImpl(InherentImplDecl {
                type_name: name,
                methods,
                span,
            })
        });

    choice((trait_impl, inherent_impl))
}

/// Function declaration: `name{generics}(inputs) ReturnType { body }`
fn function_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    let pre_contracts = contract().repeated();

    camel()
        .then(generic_params().or_not())
        .then(
            type_ref()
                .repeated()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .then(type_ref().or_not())
        .then(pre_contracts)
        .then(body())
        .then(contract().repeated())
        .map_with_span(
            |((((((name, generics), inputs), output), pre_c), body), post_c), span| {
                let mut contracts = pre_c;
                for mut c in post_c {
                    c.kind = ContractKind::Ensures;
                    contracts.push(c);
                }
                Item::Function(FunctionDecl {
                    name,
                    inputs,
                    output,
                    generic_params: generics.unwrap_or_default(),
                    body,
                    contracts,
                    span,
                })
            },
        )
}

/// Constant declaration: `!Name Type {value}`
fn const_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    tok(Token::Bang)
        .ignore_then(pascal())
        .then(type_ref())
        .then(body().or_not())
        .map_with_span(|((name, tr), val), span| {
            Item::Const(ConstDecl {
                name,
                type_ref: tr,
                value: val,
                span,
            })
        })
}

/// Type alias: `Name TargetType` (PascalCase PascalCase at top level, no delimiters)
/// Or with generics: `Name{T} TargetType`
fn alias_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    pascal()
        .then(generic_params().or_not())
        .then(type_ref())
        .then(contract().repeated())
        .map_with_span(|(((name, gp), target), contracts), span| {
            if contracts.is_empty() {
                Item::Alias(AliasDecl {
                    name,
                    generic_params: gp.unwrap_or_default(),
                    target,
                    span,
                })
            } else {
                Item::Refinement(RefinementDecl {
                    name,
                    base_type: target,
                    contracts,
                    span,
                })
            }
        })
}

/// Composition matrix: `Name (| factors {matrix} |)`
fn composition_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    // Factor: `(DomainName {@Variant1 @Variant2 ...})`
    let variant_ref = tok(Token::At)
        .ignore_then(pascal());

    let factor = pascal()
        .then(
            skip_newlines()
                .ignore_then(variant_ref)
                .separated_by(skip_newlines())
                .allow_trailing()
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
                .or_not(),
        )
        .map(|(domain, variants)| CompositionFactor {
            domain,
            variants: variants.unwrap_or_default(),
        });

    let factors = factor
        .separated_by(skip_newlines())
        .allow_trailing()
        .delimited_by(tok(Token::LParen), tok(Token::RParen));

    // Matrix row: `[Variant1 Variant2 ...]`
    let matrix_row = skip_newlines()
        .ignore_then(
            choice((
                tok(Token::At).ignore_then(pascal()),
                pascal(),
            ))
                .separated_by(skip_newlines())
                .allow_trailing(),
        )
        .then_ignore(skip_newlines())
        .delimited_by(tok(Token::LBracket), tok(Token::RBracket));

    let matrix = skip_newlines()
        .ignore_then(matrix_row)
        .separated_by(skip_newlines())
        .allow_trailing()
        .then_ignore(skip_newlines())
        .delimited_by(tok(Token::LBrace), tok(Token::RBrace));

    pascal()
        .then(
            skip_newlines()
                .ignore_then(factors)
                .then_ignore(skip_newlines())
                .then(matrix)
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::CompositionOpen), tok(Token::CompositionClose)),
        )
        .map_with_span(|(name, (factors, matrix)), span| {
            Item::Composition(CompositionDecl {
                name,
                factors,
                matrix,
                span,
            })
        })
}

/// Top-level item parser.
fn item() -> impl Parser<Token, Spanned<Item>, Error = Simple<Token>> {
    choice((
        const_decl(),
        composition_decl(),
        // Domain must come before alias because both start with PascalCase
        domain_decl(),
        struct_decl(),
        trait_decl(),
        impl_block(),
        function_decl(),
        alias_decl(),
    ))
    .map_with_span(|item, span| Spanned::new(item, span))
}

/// Parse a full aski source file.
pub fn parse_file(
    tokens: Vec<Token>,
) -> (Vec<Spanned<Item>>, Vec<Simple<Token>>) {
    let parser = skip_newlines()
        .ignore_then(
            item()
                .separated_by(skip_newlines().then(skip_newlines()))
                .allow_trailing(),
        )
        .then_ignore(skip_newlines())
        .then_ignore(end());

    let (result, errors) = parser.parse_recovery(chumsky::Stream::from_iter(
        tokens.len()..tokens.len() + 1,
        tokens.into_iter().enumerate().map(|(i, t)| (t, i..i + 1)),
    ));

    (result.unwrap_or_default(), errors)
}

/// Convenience: lex + parse in one step.
pub fn parse_source(source: &str) -> Result<Vec<Spanned<Item>>, String> {
    let spanned_tokens = crate::lexer::lex(source).map_err(|errs| {
        errs.into_iter()
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;

    // Strip newlines for position-independent token stream,
    // but keep them since they matter for statement separation.
    let tokens: Vec<Token> = spanned_tokens.into_iter().map(|s| s.token).collect();

    let (items, errors) = parse_file(tokens);

    if !errors.is_empty() && items.is_empty() {
        Err(errors
            .into_iter()
            .map(|e| format!("{:?}", e))
            .collect::<Vec<_>>()
            .join("\n"))
    } else {
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_simple_domain() {
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Domain(d) => {
                assert_eq!(d.name, "Element");
                assert_eq!(d.variants.len(), 4);
                assert_eq!(d.variants[0].name, "Fire");
                assert_eq!(d.variants[3].name, "Water");
            }
            other => panic!("expected Domain, got {:?}", other),
        }
    }

    #[test]
    fn parse_simple_struct() {
        let items = parse_source("Point { X F64 Y F64 }").unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Struct(s) => {
                assert_eq!(s.name, "Point");
                assert_eq!(s.fields.len(), 2);
                assert_eq!(s.fields[0].name, "X");
                assert_eq!(s.fields[1].name, "Y");
            }
            other => panic!("expected Struct, got {:?}", other),
        }
    }

    #[test]
    fn parse_simple_trait() {
        let items = parse_source("Sortable ([compare(Self Self) Ordering])").unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Trait(t) => {
                assert_eq!(t.name, "Sortable");
                assert_eq!(t.methods.len(), 1);
                assert_eq!(t.methods[0].name, "compare");
                assert_eq!(t.methods[0].inputs.len(), 2);
            }
            other => panic!("expected Trait, got {:?}", other),
        }
    }

    #[test]
    fn parse_function_with_stub() {
        let items = parse_source("now() Timestamp { ___ }").unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Function(f) => {
                assert_eq!(f.name, "now");
                assert!(f.inputs.is_empty());
                assert!(matches!(f.body, Body::Stub));
            }
            other => panic!("expected Function, got {:?}", other),
        }
    }

    #[test]
    fn parse_const_decl() {
        let items = parse_source("!MaxSigns U32 {12}").unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Const(c) => {
                assert_eq!(c.name, "MaxSigns");
            }
            other => panic!("expected Const, got {:?}", other),
        }
    }

    #[test]
    fn parse_multiline_domain() {
        let src = "Sign (Aries Taurus Gemini Cancer Leo Virgo\n      Libra Scorpio Sagittarius Capricorn Aquarius Pisces)";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Domain(d) => {
                assert_eq!(d.name, "Sign");
                assert_eq!(d.variants.len(), 12);
            }
            other => panic!("expected Domain, got {:?}", other),
        }
    }

    #[test]
    fn parse_multiple_items() {
        let src = "Polarity (Solar Lunar)\nModality (Cardinal Fixed Mutable)\nElement (Fire Earth Air Water)";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 3);
    }

    #[test]
    fn parse_struct_with_const() {
        let src = "NatalChart {\n  !MaxPlacements U32\n  Placements Vec\n}";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Struct(s) => {
                assert_eq!(s.name, "NatalChart");
                assert_eq!(s.consts.len(), 1);
                assert_eq!(s.consts[0].name, "MaxPlacements");
            }
            other => panic!("expected Struct, got {:?}", other),
        }
    }

    #[test]
    fn parse_trait_with_supertraits() {
        let src = "Printable (Display [print(&Self)])";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Trait(t) => {
                assert_eq!(t.name, "Printable");
                assert_eq!(t.supertraits, vec!["Display"]);
                assert_eq!(t.methods.len(), 1);
                assert_eq!(t.methods[0].name, "print");
            }
            other => panic!("expected Trait, got {:?}", other),
        }
    }

    #[test]
    fn parse_function_with_body() {
        let src = "add(U32 U32) U32 { ^(@U32_0 + @U32_1) }";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Function(f) => {
                assert_eq!(f.name, "add");
                assert_eq!(f.inputs.len(), 2);
                assert!(f.output.is_some());
                assert!(matches!(f.body, Body::Block(_)));
            }
            other => panic!("expected Function, got {:?}", other),
        }
    }
}
