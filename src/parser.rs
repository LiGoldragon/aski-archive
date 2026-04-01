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

/// Skip optional newlines.
fn skip_newlines() -> impl Parser<Token, (), Error = Simple<Token>> + Clone {
    tok(Token::Newline).repeated().ignored()
}

/// Type reference parser.
fn type_ref() -> impl Parser<Token, TypeRef, Error = Simple<Token>> + Clone {
    let self_type = filter(|t: &Token| *t == Token::PascalIdent("Self".into()))
        .map(|_| TypeRef::SelfType);

    // Parameterized type: Name{T U ...} — no space before {
    let parameterized = pascal()
        .then(
            recursive(|tr| {
                let inner_self = filter(|t: &Token| *t == Token::PascalIdent("Self".into()))
                    .map(|_| TypeRef::SelfType);
                let inner_param = pascal()
                    .then(
                        tr.clone()
                            .repeated()
                            .at_least(1)
                            .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
                            .or_not()
                    )
                    .map(|(name, params)| {
                        if let Some(ps) = params {
                            TypeRef::Parameterized(name, ps)
                        } else if name == "Self" {
                            TypeRef::SelfType
                        } else {
                            TypeRef::Named(name)
                        }
                    });
                choice((inner_self, inner_param))
            })
            .repeated()
            .at_least(1)
            .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
        )
        .map(|(name, params)| TypeRef::Parameterized(name, params));

    let named = pascal().map(|name| {
        if name == "Self" {
            TypeRef::SelfType
        } else {
            TypeRef::Named(name)
        }
    });

    choice((self_type, parameterized, named))
}

/// Parameter parser for v0.6.
/// `:@Self` — borrow self
/// `~@Self` — mut borrow self
/// `:@Type` — borrow type
/// `~@Type` — mut borrow type
/// `@Type` — owned param (the type is a struct name)
/// `@Name Type` — named param with explicit type
fn param() -> impl Parser<Token, Param, Error = Simple<Token>> + Clone {
    // `:@Self`
    let borrow_self = tok(Token::Colon)
        .ignore_then(tok(Token::At))
        .ignore_then(filter(|t: &Token| *t == Token::PascalIdent("Self".into())))
        .map(|_| Param::BorrowSelf);

    // `~@Self`
    let mut_borrow_self = tok(Token::Tilde)
        .ignore_then(tok(Token::At))
        .ignore_then(filter(|t: &Token| *t == Token::PascalIdent("Self".into())))
        .map(|_| Param::MutBorrowSelf);

    // `:@Type` (non-Self borrow)
    let borrow_type = tok(Token::Colon)
        .ignore_then(tok(Token::At))
        .ignore_then(pascal())
        .map(|name| {
            if name == "Self" {
                Param::BorrowSelf
            } else {
                Param::Borrow(name)
            }
        });

    // `~@Type` (non-Self mut borrow)
    let mut_borrow_type = tok(Token::Tilde)
        .ignore_then(tok(Token::At))
        .ignore_then(pascal())
        .map(|name| {
            if name == "Self" {
                Param::MutBorrowSelf
            } else {
                Param::MutBorrow(name)
            }
        });

    // `@Name Type` — named param: @Other Point
    let named_param = tok(Token::At)
        .ignore_then(pascal())
        .then(type_ref())
        .map(|(name, tr)| Param::Named(name, tr));

    // `@Type` — owned param (just a type name)
    let owned_param = tok(Token::At)
        .ignore_then(pascal())
        .map(Param::Owned);

    choice((
        borrow_self,
        mut_borrow_self,
        borrow_type,
        mut_borrow_type,
        named_param,
        owned_param,
    ))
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

        // Const reference: `!Name`
        let const_ref = tok(Token::Bang)
            .ignore_then(pascal())
            .map_with_span(|name, span| Spanned::new(Expr::ConstRef(name), span));

        // Return: `^expr`
        let return_expr = tok(Token::Caret)
            .ignore_then(expr.clone())
            .map_with_span(|e, span| Spanned::new(Expr::Return(Box::new(e)), span));

        // Instance reference: `@Type` — just the @ prefix + name
        let instance_ref = tok(Token::At)
            .ignore_then(pascal())
            .map_with_span(|name, span| Spanned::new(Expr::InstanceRef(name), span));

        // Comprehension: `[| @Source expr {guard} |]`
        // Three forms:
        //   [| source |]                    — identity (rare)
        //   [| source {guard} |]            — filter
        //   [| source output |]             — map
        //   [| source output {guard} |]     — filter + map
        //
        // Guard is always {expr} — Saturn braces distinguish it from output.
        // Output is any expr that doesn't start with {.

        let comp_guard = expr.clone()
            .delimited_by(tok(Token::LBrace), tok(Token::RBrace));

        // Filter only: [| source {guard} |]
        let comp_filter = tok(Token::ComprehensionOpen)
            .ignore_then(skip_newlines())
            .ignore_then(expr.clone())
            .then(skip_newlines().ignore_then(comp_guard.clone()))
            .then_ignore(skip_newlines())
            .then_ignore(tok(Token::ComprehensionClose))
            .map_with_span(|(source, guard), span| {
                Spanned::new(Expr::Comprehension {
                    source: Box::new(source),
                    output: None,
                    guard: Some(Box::new(guard)),
                }, span)
            });

        // Map + optional guard: [| source output {guard}? |]
        let comp_map = tok(Token::ComprehensionOpen)
            .ignore_then(skip_newlines())
            .ignore_then(expr.clone())
            .then(skip_newlines().ignore_then(expr.clone()))
            .then(skip_newlines().ignore_then(comp_guard).or_not())
            .then_ignore(skip_newlines())
            .then_ignore(tok(Token::ComprehensionClose))
            .map_with_span(|((source, output), guard), span| {
                Spanned::new(Expr::Comprehension {
                    source: Box::new(source),
                    output: Some(Box::new(output)),
                    guard: guard.map(|g| Box::new(g)),
                }, span)
            });

        // Source only: [| source |]
        let comp_source = tok(Token::ComprehensionOpen)
            .ignore_then(skip_newlines())
            .ignore_then(expr.clone())
            .then_ignore(skip_newlines())
            .then_ignore(tok(Token::ComprehensionClose))
            .map_with_span(|source, span| {
                Spanned::new(Expr::Comprehension {
                    source: Box::new(source),
                    output: None,
                    guard: None,
                }, span)
            });

        let comprehension = choice((comp_filter, comp_map, comp_source));

        // Inline evaluation: `[expr expr ...]` — Luna brackets
        let inline_eval = skip_newlines()
            .ignore_then(expr.clone())
            .separated_by(skip_newlines())
            .at_least(1)
            .allow_trailing()
            .then_ignore(skip_newlines())
            .delimited_by(tok(Token::LBracket), tok(Token::RBracket))
            .map_with_span(|exprs, span| Spanned::new(Expr::InlineEval(exprs), span));

        // Universal match: `(| target (pattern) result ... |)`
        let wildcard_pat = tok(Token::Underscore)
            .map(|_| Pattern::Wildcard);

        let variant_pat = pascal()
            .map(|name| match name.as_str() {
                "True" => Pattern::BoolLit(true),
                "False" => Pattern::BoolLit(false),
                _ => Pattern::Variant(name),
            });

        let single_pattern = choice((wildcard_pat, variant_pat));

        let arm_patterns = single_pattern
            .separated_by(skip_newlines())
            .at_least(1)
            .delimited_by(tok(Token::LParen), tok(Token::RParen));

        // Match arm body: a single expression
        let match_arm = skip_newlines()
            .ignore_then(arm_patterns)
            .then(skip_newlines().ignore_then(expr.clone()))
            .map_with_span(|(patterns, body_expr), span| {
                MatchArm { patterns, body: vec![body_expr], span }
            });

        // Match target
        let match_target = tok(Token::At)
            .ignore_then(pascal())
            .map_with_span(|name, span| Spanned::new(Expr::InstanceRef(name), span));

        let match_expr = skip_newlines()
            .ignore_then(match_target.separated_by(skip_newlines()).at_least(1))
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

        // StdOut: `StdOut expr` — recognized by name
        let stdout = filter(|t: &Token| *t == Token::PascalIdent("StdOut".into()))
            .ignore_then(expr.clone())
            .map_with_span(|e, span| Spanned::new(Expr::StdOut(Box::new(e)), span));

        // Struct field for construction: `FieldName(value)`
        let struct_field_pair = pascal()
            .then(
                expr.clone()
                    .delimited_by(tok(Token::LParen), tok(Token::RParen)),
            );

        // Struct construction: `TypeName(Field(val) Field(val) ...)`
        let struct_construct = pascal()
            .then(
                struct_field_pair
                    .separated_by(skip_newlines())
                    .at_least(1)
                    .delimited_by(tok(Token::LParen), tok(Token::RParen)),
            )
            .map_with_span(|(name, fields), span| {
                let field_pairs: Vec<(String, Spanned<Expr>)> = fields
                    .into_iter()
                    .map(|(fname, val)| (fname, val))
                    .collect();
                Spanned::new(Expr::StructConstruct(name, field_pairs), span)
            });

        // camelCase bare — method name reference (no free function calls in v0.8)
        let camel_name = camel()
            .map_with_span(|name, span| {
                Spanned::new(Expr::BareName(name), span)
            });

        // Bare PascalCase — variant or type reference
        let pascal_bare = pascal()
            .map_with_span(|name, span| {
                Spanned::new(Expr::BareName(name), span)
            });

        // Bare camelCase — identifier

        // Atom — the simplest expressions
        let atom = choice((
            stub,
            const_ref,
            return_expr,
            match_expr,
            float_lit,
            int_lit,
            str_lit,
            instance_ref,
            comprehension,
            inline_eval,
            group,
            stdout,
            struct_construct,
            pascal_bare,
            camel_name,
        ));

        // Field pair for method args: FieldName(value)
        let method_field_pair = pascal()
            .then(
                expr.clone()
                    .delimited_by(tok(Token::LParen), tok(Token::RParen)),
            )
            .map_with_span(|(fname, val), span| {
                Spanned::new(Expr::StructConstruct(fname, vec![("_value".to_string(), val)]), span)
            });

        // Dot access chain: `expr.name` or `expr.name(args)` (method call with args)
        let method_or_access = tok(Token::Dot)
            .ignore_then(choice((pascal(), camel())))
            .then(
                choice((method_field_pair, expr.clone()))
                    .separated_by(skip_newlines())
                    .allow_trailing()
                    .delimited_by(tok(Token::LParen), tok(Token::RParen))
                    .or_not(),
            );

        let dotted = atom
            .then(method_or_access.repeated())
            .foldl(|base, (field, args)| {
                let span = base.span.start..base.span.end + field.len() + 1;
                if let Some(args) = args {
                    Spanned::new(Expr::MethodCall(Box::new(base), field, args), span)
                } else {
                    Spanned::new(Expr::Access(Box::new(base), field), span)
                }
            });

        // Binary operators with proper precedence (PEMDAS)
        // Level 1 (highest): *, /, %
        let mul_op = choice((
            tok(Token::Star).to(BinOp::Mul),
            tok(Token::Slash).to(BinOp::Div),
            tok(Token::Percent).to(BinOp::Rem),
        ));

        let mul_expr = dotted
            .clone()
            .then(mul_op.then(dotted).repeated())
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
            tok(Token::DoubleEq).to(BinOp::Eq),
            tok(Token::Yield).to(BinOp::Gt),
            tok(Token::Lt).to(BinOp::Lt),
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

/// Statement in a function body.
/// Can be: binding declaration `@Name Type`, binding new `@Name.new([expr])`, or expression.
fn statement() -> impl Parser<Token, Spanned<Expr>, Error = Simple<Token>> + Clone {
    let expr = expr_parser();

    // v0.8 binding forms:

    // Struct field pair inside .new(): `FieldName(value)`
    let new_field_pair = pascal()
        .then(
            expr.clone()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|(fname, val), span| {
            Spanned::new(Expr::StructConstruct(fname, vec![("_value".to_string(), val)]), span)
        });

    // Sub-type binding: `@Name Type.new(args)` — creates wrapper
    let subtype_new = tok(Token::At)
        .ignore_then(pascal())
        .then(type_ref())
        .then_ignore(tok(Token::Dot))
        .then_ignore(filter(|t: &Token| *t == Token::CamelIdent("new".into())))
        .then(
            choice((new_field_pair.clone(), expr.clone()))
                .separated_by(skip_newlines())
                .allow_trailing()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|((name, tr), args), span| {
            Spanned::new(Expr::SubTypeNew(name, tr, args), span)
        });

    // Same-type binding: `@Name.new(args)` — name matches existing type
    // Inside .new(), args are either field pairs FieldName(val) or plain expressions
    let same_type_new = tok(Token::At)
        .ignore_then(pascal())
        .then_ignore(tok(Token::Dot))
        .then_ignore(filter(|t: &Token| *t == Token::CamelIdent("new".into())))
        .then(
            choice((new_field_pair, expr.clone()))
                .separated_by(skip_newlines())
                .allow_trailing()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|(name, args), span| {
            Spanned::new(Expr::SameTypeNew(name, args), span)
        });

    // Mutable set: `~@Name.set(expr)`
    let mutable_set = tok(Token::Tilde)
        .ignore_then(tok(Token::At))
        .ignore_then(pascal())
        .then_ignore(tok(Token::Dot))
        .then_ignore(filter(|t: &Token| *t == Token::CamelIdent("set".into())))
        .then(
            expr.clone()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|(name, val), span| {
            Spanned::new(Expr::MutableSet(name, Box::new(val)), span)
        });

    // Mutable binding: `~@Name Type.new(args)`
    let mutable_new = tok(Token::Tilde)
        .ignore_then(tok(Token::At))
        .ignore_then(pascal())
        .then(type_ref())
        .then_ignore(tok(Token::Dot))
        .then_ignore(filter(|t: &Token| *t == Token::CamelIdent("new".into())))
        .then(
            expr.clone()
                .separated_by(skip_newlines())
                .allow_trailing()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|((name, tr), args), span| {
            Spanned::new(Expr::MutableNew(name, tr, args), span)
        });

    // Two-step declaration: `Name Type` (no @)
    let subtype_decl = pascal()
        .then(type_ref())
        .map_with_span(|(name, tr), span| {
            Spanned::new(Expr::SubTypeDecl(name, tr), span)
        });

    // Deferred allocation: `@Name.new(args)` after a SubTypeDecl
    // (structurally same as same_type_new, resolved semantically later)

    choice((
        mutable_set,
        mutable_new,
        subtype_new,
        same_type_new,
        subtype_decl,
        expr,
    ))
}

/// Function/method body: `[ stmts ]` or `[ ___ ]`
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
        .delimited_by(tok(Token::LBracket), tok(Token::RBracket))
}

/// Const value body: `{value}` — uses braces
fn const_body() -> impl Parser<Token, Body, Error = Simple<Token>> + Clone {
    let block_body = skip_newlines()
        .ignore_then(
            expr_parser()
                .separated_by(skip_newlines())
                .allow_trailing(),
        )
        .then_ignore(skip_newlines())
        .map(Body::Block);

    block_body
        .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
}

/// Method signature for trait declarations: `name(params) ReturnType`
fn method_sig() -> impl Parser<Token, MethodSig, Error = Simple<Token>> + Clone {
    camel()
        .then(
            param()
                .separated_by(skip_newlines())
                .allow_trailing()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .then(type_ref().or_not())
        .map_with_span(|((name, params), output), span| {
            MethodSig {
                name,
                params,
                output,
                span,
            }
        })
}

/// Pattern inside a match arm.
fn match_pattern() -> impl Parser<Token, Pattern, Error = Simple<Token>> + Clone {
    let wildcard = tok(Token::Underscore).map(|_| Pattern::Wildcard);

    let variant = pascal().map(|name| match name.as_str() {
        "True" => Pattern::BoolLit(true),
        "False" => Pattern::BoolLit(false),
        _ => Pattern::Variant(name),
    });

    let string_pat = string_lit().map(Pattern::StringLit);

    let instance_bind = tok(Token::At)
        .ignore_then(pascal())
        .map(Pattern::InstanceBind);

    choice((wildcard, string_pat, instance_bind, variant))
}

/// A single match method arm: commit `(patterns) result {guard?}`
/// or backtrack `[patterns] result {guard?}`
fn match_method_arm() -> impl Parser<Token, MatchMethodArm, Error = Simple<Token>> + Clone {
    let patterns = match_pattern()
        .separated_by(skip_newlines())
        .at_least(1);

    // Commit arm: (patterns) result {guard?}
    let commit_arm = patterns.clone()
        .delimited_by(tok(Token::LParen), tok(Token::RParen))
        .then(skip_newlines().ignore_then(expr_parser()))
        .then(
            skip_newlines()
                .ignore_then(
                    expr_parser()
                        .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
                )
                .or_not()
        )
        .map_with_span(|((pats, body_expr), guard), span| {
            MatchMethodArm {
                kind: ArmKind::Commit,
                patterns: pats,
                body: vec![body_expr],
                guard: guard.map(|g| Box::new(g)),
                span,
            }
        });

    // Backtrack arm: [patterns] result {guard?}
    let backtrack_arm = patterns
        .delimited_by(tok(Token::LBracket), tok(Token::RBracket))
        .then(skip_newlines().ignore_then(expr_parser()))
        .then(
            skip_newlines()
                .ignore_then(
                    expr_parser()
                        .delimited_by(tok(Token::LBrace), tok(Token::RBrace))
                )
                .or_not()
        )
        .map_with_span(|((pats, body_expr), guard), span| {
            MatchMethodArm {
                kind: ArmKind::Backtrack,
                patterns: pats,
                body: vec![body_expr],
                guard: guard.map(|g| Box::new(g)),
                span,
            }
        });

    skip_newlines().ignore_then(choice((commit_arm, backtrack_arm)))
}

/// Matching body: `(| arm1 arm2 ... |)` — pattern dispatch
fn matching_body() -> impl Parser<Token, Body, Error = Simple<Token>> + Clone {
    match_method_arm()
        .repeated()
        .at_least(1)
        .then_ignore(skip_newlines())
        .delimited_by(tok(Token::CompositionOpen), tok(Token::CompositionClose))
        .map(Body::MatchBody)
}

/// Method body: either computed `[...]` or matching `(| ... |)`
fn method_body() -> impl Parser<Token, Body, Error = Simple<Token>> + Clone {
    choice((matching_body(), body()))
}

/// Method definition for impl blocks:
/// `name(params) ReturnType [ body ]` — computed
/// `name(params) ReturnType (| arms |)` — matching
fn method_def() -> impl Parser<Token, MethodDef, Error = Simple<Token>> + Clone {
    camel()
        .then(
            param()
                .separated_by(skip_newlines())
                .allow_trailing()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .then(type_ref().or_not())
        .then(method_body())
        .map_with_span(|(((name, params), output), body), span| {
            MethodDef {
                name,
                params,
                output,
                body,
                span,
            }
        })
}

// === Top-level item parsers ===

/// Domain declaration: `Name (Variant1 Variant2 ...)`
/// Parse a single variant inside a domain declaration.
/// Four forms:
///   `Name`              — unit
///   `Name (Type)`       — newtype wrap (single type in parens)
///   `Name (A B C)`      — inline domain (multiple PascalCase names in parens)
///   `Name { F T ... }`  — struct variant
fn variant_parser() -> impl Parser<Token, Variant, Error = Simple<Token>> + Clone {
    let field = pascal()
        .then(type_ref())
        .map_with_span(|(name, tr), span| Field {
            name,
            type_ref: tr,
            span,
        });

    // Struct variant: Name { fields }
    let struct_variant = pascal()
        .then(
            skip_newlines()
                .ignore_then(field)
                .separated_by(skip_newlines())
                .at_least(1)
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBrace), tok(Token::RBrace)),
        )
        .map_with_span(|(name, fields), span| Variant {
            name,
            wraps: None,
            fields: Some(fields),
            sub_variants: None,
            span,
        });

    // Inline domain variant: Name (A B C) — multiple PascalCase names
    let inline_domain = pascal()
        .then(
            skip_newlines()
                .ignore_then(
                    pascal()
                        .map_with_span(|name, span| Variant {
                            name,
                            wraps: None,
                            fields: None,
                            sub_variants: None,
                            span,
                        })
                )
                .separated_by(skip_newlines())
                .at_least(2)  // 2+ names = inline domain (1 name = newtype wrap)
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|(name, sub_vars), span| Variant {
            name,
            wraps: None,
            fields: None,
            sub_variants: Some(sub_vars),
            span,
        });

    // Newtype wrap: Name (Type) — single type in parens
    let newtype_wrap = pascal()
        .then(
            type_ref()
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|(name, tr), span| Variant {
            name,
            wraps: Some(tr),
            fields: None,
            sub_variants: None,
            span,
        });

    // Unit variant: just Name
    let unit_variant = pascal()
        .map_with_span(|name, span| Variant {
            name,
            wraps: None,
            fields: None,
            sub_variants: None,
            span,
        });

    choice((
        struct_variant,
        inline_domain,
        newtype_wrap,
        unit_variant,
    ))
}

/// Domain declaration: `Name (Variant1 Variant2 ...)`
fn domain_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    pascal()
        .then(
            skip_newlines()
                .ignore_then(variant_parser())
                .separated_by(skip_newlines())
                .at_least(1)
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

/// Struct declaration: `Name { Field Type ... }`
fn struct_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    let field = pascal()
        .then(type_ref())
        .map_with_span(|(name, tr), span| Field {
            name,
            type_ref: tr,
            span,
        });

    pascal()
        .then(
            skip_newlines()
                .ignore_then(field)
                .separated_by(skip_newlines())
                .allow_trailing()
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBrace), tok(Token::RBrace)),
        )
        .map_with_span(|(name, fields), span| {
            Item::Struct(StructDecl {
                name,
                fields,
                span,
            })
        })
}

/// Trait declaration: `Name ([method signatures])`
fn trait_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    let methods_block = skip_newlines()
        .ignore_then(method_sig())
        .separated_by(skip_newlines())
        .allow_trailing()
        .then_ignore(skip_newlines())
        .delimited_by(tok(Token::LBracket), tok(Token::RBracket));

    pascal()
        .then(
            skip_newlines()
                .ignore_then(methods_block)
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LParen), tok(Token::RParen)),
        )
        .map_with_span(|(name, methods), span| {
            Item::Trait(TraitDecl {
                name,
                methods,
                span,
            })
        })
}

/// Trait impl: `TraitName [TypeName [methods...]]`
/// Or inherent impl: `TypeName [methods...]`
fn impl_block() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    // Inner impl block for one type: `TypeName [method1 method2 ...]`
    let type_impl = pascal()
        .then(
            skip_newlines()
                .ignore_then(method_def())
                .separated_by(skip_newlines())
                .allow_trailing()
                .then_ignore(skip_newlines())
                .delimited_by(tok(Token::LBracket), tok(Token::RBracket)),
        )
        .map_with_span(|(target, methods), span| {
            TypeImpl {
                target,
                methods,
                span,
            }
        });

    // Trait impl: Name [TypeImpl TypeImpl ...]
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

/// Constant declaration: `!Name Type {value}`
fn const_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    tok(Token::Bang)
        .ignore_then(pascal())
        .then(type_ref())
        .then(const_body().or_not())
        .map_with_span(|((name, tr), val), span| {
            Item::Const(ConstDecl {
                name,
                type_ref: tr,
                value: val,
                span,
            })
        })
}

/// Main entry point: `Main [ body ]`
fn main_decl() -> impl Parser<Token, Item, Error = Simple<Token>> + Clone {
    filter(|t: &Token| *t == Token::PascalIdent("Main".into()))
        .ignore_then(body())
        .map_with_span(|body, span| {
            Item::Main(MainDecl { body, span })
        })
}

/// Top-level item parser.
fn item() -> impl Parser<Token, Spanned<Item>, Error = Simple<Token>> {
    choice((
        const_decl(),
        main_decl(),
        // Domain must come before struct because both start with PascalCase
        domain_decl(),
        struct_decl(),
        trait_decl(),
        impl_block(),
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
    fn parse_inherent_method() {
        let src = "Addition [ add(:@Self) U32 [ ^(@Self.Left + @Self.Right) ] ]";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::InherentImpl(ii) => {
                assert_eq!(ii.type_name, "Addition");
                assert_eq!(ii.methods.len(), 1);
                assert_eq!(ii.methods[0].name, "add");
            }
            other => panic!("expected InherentImpl, got {:?}", other),
        }
    }

    #[test]
    fn parse_const_decl() {
        let items = parse_source("!Pi F64 {3.14159265358979}").unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Const(c) => {
                assert_eq!(c.name, "Pi");
            }
            other => panic!("expected Const, got {:?}", other),
        }
    }

    #[test]
    fn parse_main() {
        let items = parse_source("Main [ StdOut \"hello\" ]").unwrap();
        assert_eq!(items.len(), 1);
        assert!(matches!(&items[0].node, Item::Main(_)));
    }

    #[test]
    fn parse_trait_decl() {
        let src = "Classifiable ([element(:@Self) Element])";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Trait(t) => {
                assert_eq!(t.name, "Classifiable");
                assert_eq!(t.methods.len(), 1);
                assert_eq!(t.methods[0].name, "element");
                assert!(matches!(&t.methods[0].params[0], Param::BorrowSelf));
            }
            other => panic!("expected Trait, got {:?}", other),
        }
    }

    #[test]
    fn parse_multiple_items() {
        let src = "Element (Fire Earth Air Water)\nModality (Cardinal Fixed Mutable)";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 2);
    }

    // === v0.8 tests ===

    #[test]
    fn parse_matching_method() {
        let src = r#"Element [
  describe(:@Self) String (|
    (Fire)  "passionate"
    (Earth) "grounded"
    (Air)   "intellectual"
    (Water) "intuitive"
  |)
]"#;
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::InherentImpl(ii) => {
                assert_eq!(ii.type_name, "Element");
                assert_eq!(ii.methods.len(), 1);
                assert_eq!(ii.methods[0].name, "describe");
                match &ii.methods[0].body {
                    Body::MatchBody(arms) => {
                        assert_eq!(arms.len(), 4);
                        assert!(matches!(arms[0].kind, ArmKind::Commit));
                        assert_eq!(arms[0].patterns.len(), 1);
                        assert!(matches!(&arms[0].patterns[0], Pattern::Variant(v) if v == "Fire"));
                    }
                    other => panic!("expected MatchBody, got {:?}", other),
                }
            }
            other => panic!("expected InherentImpl, got {:?}", other),
        }
    }

    #[test]
    fn parse_same_type_binding() {
        let src = "Main [ @Radius.new(Value(5.0)) ]";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Main(m) => {
                match &m.body {
                    Body::Block(stmts) => {
                        assert_eq!(stmts.len(), 1);
                        assert!(matches!(&stmts[0].node, Expr::SameTypeNew(name, _) if name == "Radius"));
                    }
                    other => panic!("expected Block, got {:?}", other),
                }
            }
            other => panic!("expected Main, got {:?}", other),
        }
    }

    #[test]
    fn parse_subtype_binding() {
        let src = "Main [ @Area F64.new(42.0) ]";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Main(m) => {
                match &m.body {
                    Body::Block(stmts) => {
                        assert_eq!(stmts.len(), 1);
                        assert!(matches!(&stmts[0].node, Expr::SubTypeNew(name, _, _) if name == "Area"));
                    }
                    other => panic!("expected Block, got {:?}", other),
                }
            }
            other => panic!("expected Main, got {:?}", other),
        }
    }

    #[test]
    fn parse_matching_method_with_wildcard() {
        let src = r#"Element [
  isFire(:@Self) Bool (|
    (Fire) True
    (_)    False
  |)
]"#;
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::InherentImpl(ii) => {
                match &ii.methods[0].body {
                    Body::MatchBody(arms) => {
                        assert_eq!(arms.len(), 2);
                        assert!(matches!(&arms[1].patterns[0], Pattern::Wildcard));
                    }
                    other => panic!("expected MatchBody, got {:?}", other),
                }
            }
            other => panic!("expected InherentImpl, got {:?}", other),
        }
    }

    #[test]
    fn parse_multi_value_matching() {
        let src = r#"Element [
  classify(:@Self @Modality) String (|
    (Fire Cardinal) "initiator"
    (_ _)           "other"
  |)
]"#;
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::InherentImpl(ii) => {
                match &ii.methods[0].body {
                    Body::MatchBody(arms) => {
                        assert_eq!(arms[0].patterns.len(), 2);
                        assert!(matches!(&arms[0].patterns[0], Pattern::Variant(v) if v == "Fire"));
                        assert!(matches!(&arms[0].patterns[1], Pattern::Variant(v) if v == "Cardinal"));
                    }
                    other => panic!("expected MatchBody, got {:?}", other),
                }
            }
            other => panic!("expected InherentImpl, got {:?}", other),
        }
    }

    #[test]
    fn parse_inline_domain_variant() {
        let src = "Domain (One (A B C) Two)";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Domain(d) => {
                assert_eq!(d.name, "Domain");
                assert_eq!(d.variants.len(), 2);
                assert_eq!(d.variants[0].name, "One");
                assert!(d.variants[0].sub_variants.is_some());
                let subs = d.variants[0].sub_variants.as_ref().unwrap();
                assert_eq!(subs.len(), 3);
                assert_eq!(subs[0].name, "A");
                assert_eq!(subs[1].name, "B");
                assert_eq!(subs[2].name, "C");
                assert_eq!(d.variants[1].name, "Two");
                assert!(d.variants[1].sub_variants.is_none());
            }
            other => panic!("expected Domain, got {:?}", other),
        }
    }

    #[test]
    fn parse_struct_variant() {
        let src = "Shape (Circle (F64) Rectangle { Width F64 Height F64 })";
        let items = parse_source(src).unwrap();
        assert_eq!(items.len(), 1);
        match &items[0].node {
            Item::Domain(d) => {
                assert_eq!(d.name, "Shape");
                assert_eq!(d.variants.len(), 2);
                assert_eq!(d.variants[0].name, "Circle");
                assert!(d.variants[0].wraps.is_some());
                assert_eq!(d.variants[1].name, "Rectangle");
                assert!(d.variants[1].fields.is_some());
                let fields = d.variants[1].fields.as_ref().unwrap();
                assert_eq!(fields.len(), 2);
                assert_eq!(fields[0].name, "Width");
                assert_eq!(fields[1].name, "Height");
            }
            other => panic!("expected Domain, got {:?}", other),
        }
    }

    #[test]
    fn parse_subtype_decl_in_body() {
        // SubTypeDecl (Name Type) parses as a statement — used for local sub-types
        let src = "Main [ Result String ]";
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::Main(m) => {
                match &m.body {
                    Body::Block(stmts) => {
                        assert_eq!(stmts.len(), 1);
                        assert!(matches!(&stmts[0].node, Expr::SubTypeDecl(name, _) if name == "Result"));
                    }
                    other => panic!("expected Block, got {:?}", other),
                }
            }
            other => panic!("expected Main, got {:?}", other),
        }
    }

    #[test]
    fn parse_mutable_binding() {
        let src = "Main [ ~@Counter U32.new(0) ]";
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::Main(m) => {
                match &m.body {
                    Body::Block(stmts) => {
                        assert_eq!(stmts.len(), 1);
                        assert!(matches!(&stmts[0].node, Expr::MutableNew(name, _, _) if name == "Counter"));
                    }
                    other => panic!("expected Block, got {:?}", other),
                }
            }
            other => panic!("expected Main, got {:?}", other),
        }
    }

    // === v0.9 tests ===

    #[test]
    fn parse_comprehension_source_only() {
        // Simplest comprehension — just source, no output, no guard
        let src = "Main [ [| @AllSigns |] ]";
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::Main(m) => match &m.body {
                Body::Block(stmts) => {
                    assert!(matches!(&stmts[0].node, Expr::Comprehension { .. }));
                }
                other => panic!("expected Block, got {:?}", other),
            },
            other => panic!("expected Main, got {:?}", other),
        }
    }

    #[test]
    fn parse_comprehension_filter() {
        let src = "Main [ [| @AllSigns {@Sign.element == Fire} |] ]";
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::Main(m) => match &m.body {
                Body::Block(stmts) => {
                    assert!(matches!(&stmts[0].node, Expr::Comprehension { .. }));
                }
                other => panic!("expected Block, got {:?}", other),
            },
            other => panic!("expected Main, got {:?}", other),
        }
    }

    #[test]
    fn parse_comprehension_map() {
        let src = "Main [ [| @AllSigns @Sign.element |] ]";
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::Main(m) => match &m.body {
                Body::Block(stmts) => {
                    match &stmts[0].node {
                        Expr::Comprehension { source, output, guard } => {
                            assert!(output.is_some());
                            assert!(guard.is_none());
                        }
                        other => panic!("expected Comprehension, got {:?}", other),
                    }
                }
                other => panic!("expected Block, got {:?}", other),
            },
            other => panic!("expected Main, got {:?}", other),
        }
    }

    #[test]
    fn parse_comprehension_filter_map() {
        let src = "Main [ [| @AllSigns @Sign.element {@Sign.modality == Cardinal} |] ]";
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::Main(m) => match &m.body {
                Body::Block(stmts) => {
                    match &stmts[0].node {
                        Expr::Comprehension { source, output, guard } => {
                            assert!(output.is_some());
                            assert!(guard.is_some());
                        }
                        other => panic!("expected Comprehension, got {:?}", other),
                    }
                }
                other => panic!("expected Block, got {:?}", other),
            },
            other => panic!("expected Main, got {:?}", other),
        }
    }

    #[test]
    fn parse_parameterized_struct_field() {
        let src = "ParseState { Tokens Vec{Token} Position U32 }";
        let items = parse_source(src).unwrap();
        match &items[0].node {
            Item::Struct(s) => {
                assert_eq!(s.name, "ParseState");
                assert_eq!(s.fields.len(), 2);
                assert_eq!(s.fields[0].name, "Tokens");
                assert!(matches!(&s.fields[0].type_ref, TypeRef::Parameterized(n, _) if n == "Vec"));
                assert_eq!(s.fields[1].name, "Position");
            }
            other => panic!("expected Struct, got {:?}", other),
        }
    }
}
