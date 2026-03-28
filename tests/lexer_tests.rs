use aski::lexer::{lex, Token};

#[test]
fn lex_full_domain_file() {
    let source = r#"
;; Generator domains
Polarity (Solar Lunar)
Modality (Cardinal Fixed Mutable)
Element (Fire Earth Air Water)
"#;
    let tokens = lex(source).unwrap();
    // Count PascalCase identifiers
    let pascal_count = tokens
        .iter()
        .filter(|t| matches!(&t.token, Token::PascalIdent(_)))
        .count();
    // Polarity, Solar, Lunar, Modality, Cardinal, Fixed, Mutable,
    // Element, Fire, Earth, Air, Water = 12
    assert_eq!(pascal_count, 12);
}

#[test]
fn lex_struct_with_nested() {
    let source = r#"World {
  Agent {
    Role (Reader Writer Admin)
    Capability { Query Bool
                 Mutate Bool
                 Commit Bool }
  }
}"#;
    let tokens = lex(source).unwrap();
    // Should have braces at correct depths
    let brace_open = tokens
        .iter()
        .filter(|t| t.token == Token::LBrace)
        .count();
    let brace_close = tokens
        .iter()
        .filter(|t| t.token == Token::RBrace)
        .count();
    assert_eq!(brace_open, brace_close);
    assert!(brace_open >= 3); // World, Agent, Capability
}

#[test]
fn lex_function_with_return_and_binding() {
    let source = r#"process_chart(NatalChart) Report {
  Element  {@NatalChart.element_balance}
  Modality {@NatalChart.dominant_modality}
  ^(build @Element @Modality)
}"#;
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::At));
    assert!(tokens.iter().any(|t| t.token == Token::Caret));
    assert!(tokens.iter().any(|t| t.token == Token::Dot));
}

#[test]
fn lex_trait_impl() {
    let source = "Sortable [U32 [compare(Self Self) Ordering { ___ }]]";
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::LBracket));
    assert!(tokens.iter().any(|t| t.token == Token::Stub));
}

#[test]
fn lex_composition_matrix() {
    let source = r#"Element (| (Polarity {@Solar @Lunar}
            Polarity {@Solar @Lunar})
  {[Fire  Air]
   [Earth Water]}
|)"#;
    let tokens = lex(source).unwrap();
    assert_eq!(
        tokens.iter().filter(|t| t.token == Token::CompositionOpen).count(),
        1
    );
    assert_eq!(
        tokens.iter().filter(|t| t.token == Token::CompositionClose).count(),
        1
    );
}

#[test]
fn lex_closure_syntax() {
    let source = "[Sign Sign | Ordering {@Sign_0.compare @Sign_1} ^@Ordering]";
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::Pipe));
    assert!(tokens
        .iter()
        .any(|t| t.token == Token::PascalIdent("Sign".into())));
}

#[test]
fn lex_const_and_contract() {
    let source = r#"!MaxSigns U32 {12}
!DegreesPerSign F64 {30.0}

divide(F64 F64) F64
  #(@F64_1 != 0.0)
  { ^(@F64_0 / @F64_1) }"#;
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::Bang));
    assert!(tokens.iter().any(|t| t.token == Token::Hash));
    assert!(tokens.iter().any(|t| t.token == Token::Neq));
}

#[test]
fn lex_lifetime_and_borrow() {
    let source = "longest{'a} (&'a String &'a String) &'a String { ___ }";
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::Tick));
    assert!(tokens.iter().any(|t| t.token == Token::Ampersand));
}

#[test]
fn lex_mutable_borrow() {
    let source = "push(~Self Sign) { ___ }";
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::Tilde));
}

#[test]
fn lex_error_propagation() {
    let source = "Sign {@String.parse_sign?}";
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::Question));
}

#[test]
fn lex_yield_expression() {
    let source = ">@U64_0";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].token, Token::Yield);
    assert_eq!(tokens[1].token, Token::At);
}

#[test]
fn lex_range_in_context() {
    let source = "0..12 [U32 | >@U32.to_sign]";
    let tokens = lex(source).unwrap();
    assert!(tokens.iter().any(|t| t.token == Token::RangeExclusive));
}

#[test]
fn lex_string_interpolation() {
    let source = r#""Dominant element: $Element""#;
    let tokens = lex(source).unwrap();
    assert_eq!(tokens.len(), 1);
    match &tokens[0].token {
        Token::StringLit(s) => assert!(s.contains("$Element")),
        _ => panic!("expected string literal"),
    }
}

#[test]
fn lex_wildcard_underscore() {
    let source = "(_)";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].token, Token::LParen);
    assert_eq!(tokens[1].token, Token::Underscore);
    assert_eq!(tokens[2].token, Token::RParen);
}

#[test]
fn lex_wildcard_vs_ordinal() {
    // _ alone is wildcard, _0 is ordinal
    let source = "_ _0 _1";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].token, Token::Underscore);
    assert_eq!(tokens[1].token, Token::OrdinalSuffix(0));
    assert_eq!(tokens[2].token, Token::OrdinalSuffix(1));
}

#[test]
fn lex_match_delimiters() {
    let source = "(| @Element (Fire) \"hot\" (Water) \"cold\" |)";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].token, Token::CompositionOpen);
    assert!(tokens.last().unwrap().token == Token::CompositionClose);
    assert!(tokens.iter().any(|t| t.token == Token::At));
}

#[test]
fn lex_new_binding() {
    let source = "Bool.new(True)";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].token, Token::PascalIdent("Bool".into()));
    assert_eq!(tokens[1].token, Token::Dot);
    assert_eq!(tokens[2].token, Token::CamelIdent("new".into()));
    assert_eq!(tokens[3].token, Token::LParen);
    assert_eq!(tokens[4].token, Token::PascalIdent("True".into()));
    assert_eq!(tokens[5].token, Token::RParen);
}

#[test]
fn lex_positional_ref() {
    let source = "@0.value @1.name";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].token, Token::At);
    assert_eq!(tokens[1].token, Token::Integer(0));
    assert_eq!(tokens[2].token, Token::Dot);
}

#[test]
fn lex_or_pattern() {
    let source = "(Fire | Air)";
    let tokens = lex(source).unwrap();
    assert_eq!(tokens[0].token, Token::LParen);
    assert_eq!(tokens[1].token, Token::PascalIdent("Fire".into()));
    assert_eq!(tokens[2].token, Token::Pipe);
    assert_eq!(tokens[3].token, Token::PascalIdent("Air".into()));
    assert_eq!(tokens[4].token, Token::RParen);
}
