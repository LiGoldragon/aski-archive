use aski::ast::*;
use aski::parser::parse_source;

#[test]
fn parse_generator_domains() {
    let src = r#"Polarity (Solar Lunar)
Modality (Cardinal Fixed Mutable)
Element (Fire Earth Air Water)"#;
    let items = parse_source(src).unwrap();
    assert_eq!(items.len(), 3);

    // Verify first domain
    match &items[0].node {
        Item::Domain(d) => {
            assert_eq!(d.name, "Polarity");
            assert_eq!(d.variants.len(), 2);
        }
        other => panic!("expected Domain, got {:?}", other),
    }

    // Verify last domain
    match &items[2].node {
        Item::Domain(d) => {
            assert_eq!(d.name, "Element");
            assert_eq!(d.variants.len(), 4);
        }
        other => panic!("expected Domain, got {:?}", other),
    }
}

#[test]
fn parse_12_variant_domain() {
    let src = "Sign (Aries Taurus Gemini Cancer Leo Virgo\n      Libra Scorpio Sagittarius Capricorn Aquarius Pisces)";
    let items = parse_source(src).unwrap();
    assert_eq!(items.len(), 1);
    match &items[0].node {
        Item::Domain(d) => {
            assert_eq!(d.name, "Sign");
            assert_eq!(d.variants.len(), 12);
            assert_eq!(d.variants[0].name, "Aries");
            assert_eq!(d.variants[11].name, "Pisces");
        }
        _ => panic!("expected Domain"),
    }
}

#[test]
fn parse_struct_point() {
    let items = parse_source("Point { X F64 Y F64 }").unwrap();
    match &items[0].node {
        Item::Struct(s) => {
            assert_eq!(s.name, "Point");
            assert_eq!(s.fields.len(), 2);
            assert_eq!(s.fields[0].name, "X");
            assert_eq!(s.fields[0].type_ref, TypeRef::Named("F64".into()));
            assert_eq!(s.fields[1].name, "Y");
        }
        _ => panic!("expected Struct"),
    }
}

#[test]
fn parse_struct_multifield() {
    let src = "Color { R U8\n        G U8\n        B U8\n        A U8 }";
    let items = parse_source(src).unwrap();
    match &items[0].node {
        Item::Struct(s) => {
            assert_eq!(s.name, "Color");
            assert_eq!(s.fields.len(), 4);
        }
        _ => panic!("expected Struct"),
    }
}

#[test]
fn parse_trait_sortable() {
    let items = parse_source("Sortable ([compare(Self Self) Ordering])").unwrap();
    match &items[0].node {
        Item::Trait(t) => {
            assert_eq!(t.name, "Sortable");
            assert!(t.supertraits.is_empty());
            assert_eq!(t.methods.len(), 1);
            let m = &t.methods[0];
            assert_eq!(m.name, "compare");
            assert_eq!(m.inputs.len(), 2);
            assert_eq!(m.output.as_ref().unwrap(), &TypeRef::Named("Ordering".into()));
        }
        _ => panic!("expected Trait"),
    }
}

#[test]
fn parse_trait_multiple_methods() {
    let src = "Serializable ([serialize(Self) Bytes\n               deserialize(Bytes) Self])";
    let items = parse_source(src).unwrap();
    match &items[0].node {
        Item::Trait(t) => {
            assert_eq!(t.name, "Serializable");
            assert_eq!(t.methods.len(), 2);
            assert_eq!(t.methods[0].name, "serialize");
            assert_eq!(t.methods[1].name, "deserialize");
        }
        _ => panic!("expected Trait"),
    }
}

#[test]
fn parse_trait_with_supertraits() {
    let items = parse_source("Printable (Display [print(&Self)])").unwrap();
    match &items[0].node {
        Item::Trait(t) => {
            assert_eq!(t.name, "Printable");
            assert_eq!(t.supertraits, vec!["Display"]);
            assert_eq!(t.methods.len(), 1);
        }
        _ => panic!("expected Trait"),
    }
}

#[test]
fn parse_function_stub() {
    let items = parse_source("now() Timestamp { ___ }").unwrap();
    match &items[0].node {
        Item::Function(f) => {
            assert_eq!(f.name, "now");
            assert!(f.inputs.is_empty());
            assert!(matches!(f.body, Body::Stub));
        }
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_function_with_inputs() {
    let items = parse_source("add(U32 U32) U32 { ___ }").unwrap();
    match &items[0].node {
        Item::Function(f) => {
            assert_eq!(f.name, "add");
            assert_eq!(f.inputs.len(), 2);
            assert_eq!(
                f.output.as_ref().unwrap(),
                &TypeRef::Named("U32".into())
            );
        }
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_const_declaration() {
    let items = parse_source("!MaxSigns U32 {12}").unwrap();
    match &items[0].node {
        Item::Const(c) => {
            assert_eq!(c.name, "MaxSigns");
            assert_eq!(c.type_ref, TypeRef::Named("U32".into()));
        }
        _ => panic!("expected Const"),
    }
}

#[test]
fn parse_multiple_consts() {
    let src = "!MaxSigns U32 {12}\n!Pi F64 {3.14}";
    let items = parse_source(src).unwrap();
    assert_eq!(items.len(), 2);
    assert!(matches!(&items[0].node, Item::Const(_)));
    assert!(matches!(&items[1].node, Item::Const(_)));
}

// === v0.5 syntax tests ===

#[test]
fn parse_new_binding() {
    let src = r#"test() Bool {
  Bool.new(True)
  ^@Bool
}"#;
    let items = parse_source(src).unwrap();
    assert_eq!(items.len(), 1);
    match &items[0].node {
        Item::Function(f) => {
            assert_eq!(f.name, "test");
            match &f.body {
                Body::Block(stmts) => {
                    assert_eq!(stmts.len(), 2);
                    match &stmts[0].node {
                        Expr::Binding(name, ord, _) => {
                            assert_eq!(name, "Bool");
                            assert_eq!(*ord, None);
                        }
                        other => panic!("expected Binding, got {:?}", other),
                    }
                }
                _ => panic!("expected Block body"),
            }
        }
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_new_binding_with_ordinal() {
    let src = r#"test() U32 {
  U32_0.new(0)
  U32_1.new(1)
  ^@U32_0
}"#;
    let items = parse_source(src).unwrap();
    match &items[0].node {
        Item::Function(f) => match &f.body {
            Body::Block(stmts) => {
                assert_eq!(stmts.len(), 3);
                match &stmts[0].node {
                    Expr::Binding(name, ord, _) => {
                        assert_eq!(name, "U32");
                        assert_eq!(*ord, Some(0));
                    }
                    other => panic!("expected Binding, got {:?}", other),
                }
                match &stmts[1].node {
                    Expr::Binding(name, ord, _) => {
                        assert_eq!(name, "U32");
                        assert_eq!(*ord, Some(1));
                    }
                    other => panic!("expected Binding, got {:?}", other),
                }
            }
            _ => panic!("expected Block body"),
        },
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_match_single_value() {
    let src = r#"test(Element) String {
  ^(| @Element
    (Fire) "passionate"
    (Water) "intuitive"
  |)
}"#;
    let items = parse_source(src).unwrap();
    assert_eq!(items.len(), 1);
    match &items[0].node {
        Item::Function(f) => match &f.body {
            Body::Block(stmts) => {
                assert_eq!(stmts.len(), 1);
                // The return wraps a match expr
                match &stmts[0].node {
                    Expr::Return(inner) => match &inner.node {
                        Expr::MatchExpr(data) => {
                            assert_eq!(data.targets.len(), 1);
                            assert_eq!(data.arms.len(), 2);
                            // First arm: (Fire) "passionate"
                            assert_eq!(data.arms[0].patterns.len(), 1);
                            assert_eq!(
                                data.arms[0].patterns[0],
                                Pattern::Variant("Fire".into(), None)
                            );
                        }
                        other => panic!("expected MatchExpr, got {:?}", other),
                    },
                    other => panic!("expected Return, got {:?}", other),
                }
            }
            _ => panic!("expected Block body"),
        },
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_match_with_wildcard() {
    let src = r#"test(Element) Bool {
  ^(| @Element
    (Fire) True
    (_) False
  |)
}"#;
    let items = parse_source(src).unwrap();
    match &items[0].node {
        Item::Function(f) => match &f.body {
            Body::Block(stmts) => match &stmts[0].node {
                Expr::Return(inner) => match &inner.node {
                    Expr::MatchExpr(data) => {
                        assert_eq!(data.arms.len(), 2);
                        assert_eq!(data.arms[1].patterns[0], Pattern::Wildcard);
                    }
                    other => panic!("expected MatchExpr, got {:?}", other),
                },
                other => panic!("expected Return, got {:?}", other),
            },
            _ => panic!("expected Block body"),
        },
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_match_or_pattern() {
    let src = r#"test(Element) String {
  ^(| @Element
    (Fire | Air) "active"
    (Earth | Water) "receptive"
  |)
}"#;
    let items = parse_source(src).unwrap();
    match &items[0].node {
        Item::Function(f) => match &f.body {
            Body::Block(stmts) => match &stmts[0].node {
                Expr::Return(inner) => match &inner.node {
                    Expr::MatchExpr(data) => {
                        assert_eq!(data.arms.len(), 2);
                        match &data.arms[0].patterns[0] {
                            Pattern::Or(pats) => {
                                assert_eq!(pats.len(), 2);
                                assert_eq!(pats[0], Pattern::Variant("Fire".into(), None));
                                assert_eq!(pats[1], Pattern::Variant("Air".into(), None));
                            }
                            other => panic!("expected Or pattern, got {:?}", other),
                        }
                    }
                    other => panic!("expected MatchExpr, got {:?}", other),
                },
                other => panic!("expected Return, got {:?}", other),
            },
            _ => panic!("expected Block body"),
        },
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_new_binding_with_inline_eval() {
    // Type.new([expr]) — inline computation in .new()
    let src = r#"test(U32 U32) U32 {
  U32.new([@U32_0 + @U32_1])
  ^@U32
}"#;
    let items = parse_source(src).unwrap();
    match &items[0].node {
        Item::Function(f) => match &f.body {
            Body::Block(stmts) => {
                assert_eq!(stmts.len(), 2);
                match &stmts[0].node {
                    Expr::Binding(name, _, value) => {
                        assert_eq!(name, "U32");
                        // The value should be an InlineEval
                        match &value.node {
                            Expr::InlineEval(_) => {}
                            other => panic!("expected InlineEval, got {:?}", other),
                        }
                    }
                    other => panic!("expected Binding, got {:?}", other),
                }
            }
            _ => panic!("expected Block body"),
        },
        _ => panic!("expected Function"),
    }
}

#[test]
fn parse_match_multi_value() {
    let src = r#"test(Element Modality) String {
  ^(| @Element @Modality
    (Fire Cardinal) "initiator"
    (Fire _) "burns"
    (_ _) "other"
  |)
}"#;
    let items = parse_source(src).unwrap();
    match &items[0].node {
        Item::Function(f) => match &f.body {
            Body::Block(stmts) => match &stmts[0].node {
                Expr::Return(inner) => match &inner.node {
                    Expr::MatchExpr(data) => {
                        assert_eq!(data.targets.len(), 2);
                        assert_eq!(data.arms.len(), 3);
                        // First arm has two patterns: Fire, Cardinal
                        assert_eq!(data.arms[0].patterns.len(), 2);
                        assert_eq!(
                            data.arms[0].patterns[0],
                            Pattern::Variant("Fire".into(), None)
                        );
                        assert_eq!(
                            data.arms[0].patterns[1],
                            Pattern::Variant("Cardinal".into(), None)
                        );
                        // Second arm: Fire, _
                        assert_eq!(data.arms[1].patterns[1], Pattern::Wildcard);
                        // Third arm: _, _
                        assert_eq!(data.arms[2].patterns[0], Pattern::Wildcard);
                        assert_eq!(data.arms[2].patterns[1], Pattern::Wildcard);
                    }
                    other => panic!("expected MatchExpr, got {:?}", other),
                },
                other => panic!("expected Return, got {:?}", other),
            },
            _ => panic!("expected Block body"),
        },
        _ => panic!("expected Function"),
    }
}
