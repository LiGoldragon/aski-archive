//! Render aski values to human-readable strings via CozoDB lookup.
//!
//! Every domain variant has an ordinal in the DB. Rendering walks the type
//! tree and composes a string by looking up each ordinal's name.
//! No strings in the type system — the DB is the string table.

use cozo::DbInstance;

/// Look up a domain variant name by ordinal.
pub fn query_variant_by_ordinal(
    db: &DbInstance,
    domain_name: &str,
    ordinal: i32,
) -> Result<String, String> {
    let script = format!(
        "?[name] := *node{{id, kind: 'domain', name: '{}'}}, *variant{{domain_id: id, ordinal: {}, name}}",
        domain_name.replace('\'', "\\'"),
        ordinal
    );
    let result = db
        .run_script(&script, Default::default(), cozo::ScriptMutability::Immutable)
        .map_err(|e| format!("render lookup: {e}"))?;

    result
        .rows
        .first()
        .and_then(|row| row[0].get_str().map(|s| s.to_string()))
        .ok_or_else(|| format!("no variant at ordinal {ordinal} in domain {domain_name}"))
}

/// Query the kind of a type (domain, struct, or unknown).
fn query_type_kind(db: &DbInstance, type_name: &str) -> Result<Option<String>, String> {
    let script = format!(
        "?[kind] := *node{{kind, name: '{}'}}, kind in ['domain', 'struct']",
        type_name.replace('\'', "\\'")
    );
    let result = db
        .run_script(&script, Default::default(), cozo::ScriptMutability::Immutable)
        .map_err(|e| format!("type kind query: {e}"))?;
    Ok(result.rows.first().and_then(|r| r[0].get_str().map(|s| s.to_string())))
}

/// Query struct fields in declaration order.
fn query_struct_fields_ordered(db: &DbInstance, type_name: &str) -> Result<Vec<(String, String)>, String> {
    let script = format!(
        "?[ordinal, field_name, type_ref] := *node{{id, kind: 'struct', name: '{}'}}, *field{{struct_id: id, ordinal, name: field_name, type_ref}} :order ordinal",
        type_name.replace('\'', "\\'")
    );
    let result = db
        .run_script(&script, Default::default(), cozo::ScriptMutability::Immutable)
        .map_err(|e| format!("struct fields query: {e}"))?;
    Ok(result.rows.iter().map(|row| {
        (row[1].get_str().unwrap_or("").to_string(), row[2].get_str().unwrap_or("").to_string())
    }).collect())
}

/// Render a struct from a flat list of ordinals, using CozoDB schema.
/// Recurses into nested structs and domains.
/// Input: type name + ordinals for each leaf domain field (depth-first order).
/// Output: "FieldName: VariantName, FieldName: VariantName, ..."
pub fn render_struct_from_ordinals(
    db: &DbInstance,
    type_name: &str,
    ordinals: &[i32],
) -> Result<String, String> {
    let mut cursor = 0;
    render_struct_recursive(db, type_name, ordinals, &mut cursor)
}

fn render_struct_recursive(
    db: &DbInstance,
    type_name: &str,
    ordinals: &[i32],
    cursor: &mut usize,
) -> Result<String, String> {
    let fields = query_struct_fields_ordered(db, type_name)?;
    let mut parts = Vec::new();

    for (field_name, field_type) in &fields {
        let rendered = render_value_recursive(db, field_type, ordinals, cursor)?;
        parts.push(format!("{field_name}: {rendered}"));
    }

    Ok(parts.join(", "))
}

fn render_value_recursive(
    db: &DbInstance,
    type_name: &str,
    ordinals: &[i32],
    cursor: &mut usize,
) -> Result<String, String> {
    match query_type_kind(db, type_name)?.as_deref() {
        Some("domain") => {
            if *cursor >= ordinals.len() {
                return Err(format!("not enough ordinals for domain {type_name}"));
            }
            let ordinal = ordinals[*cursor];
            *cursor += 1;
            query_variant_by_ordinal(db, type_name, ordinal)
        }
        Some("struct") => {
            let rendered = render_struct_recursive(db, type_name, ordinals, cursor)?;
            Ok(format!("({rendered})"))
        }
        _ => {
            // Primitive or unknown — consume one ordinal as raw value
            if *cursor >= ordinals.len() {
                return Err(format!("not enough ordinals for {type_name}"));
            }
            let val = ordinals[*cursor];
            *cursor += 1;
            Ok(val.to_string())
        }
    }
}

/// Resolve a variant name to its ordinal (reverse of render).
pub fn resolve_variant_ordinal(
    db: &DbInstance,
    domain_name: &str,
    variant_name: &str,
) -> Result<i32, String> {
    let script = format!(
        "?[ordinal] := *node{{id, kind: 'domain', name: '{}'}}, *variant{{domain_id: id, ordinal, name: '{}'}}",
        domain_name.replace('\'', "\\'"),
        variant_name.replace('\'', "\\'"),
    );
    let result = db
        .run_script(&script, Default::default(), cozo::ScriptMutability::Immutable)
        .map_err(|e| format!("resolve variant: {e}"))?;
    result
        .rows
        .first()
        .and_then(|row| row[0].get_int().map(|i| i as i32))
        .ok_or_else(|| format!("variant {variant_name} not found in domain {domain_name}"))
}

/// Resolve a struct's field values (variant names) to ordinals, depth-first.
pub fn resolve_struct_to_ordinals(
    db: &DbInstance,
    type_name: &str,
    field_values: &[(&str, &str)],  // (field_name, variant_name) pairs
) -> Result<Vec<i32>, String> {
    let fields = query_struct_fields_ordered(db, type_name)?;
    let mut ordinals = Vec::new();

    for (field_name, field_type) in &fields {
        let value = field_values.iter()
            .find(|(name, _)| *name == field_name.as_str())
            .map(|(_, v)| *v)
            .ok_or_else(|| format!("no value for field {field_name}"))?;

        match query_type_kind(db, field_type)?.as_deref() {
            Some("domain") => {
                ordinals.push(resolve_variant_ordinal(db, field_type, value)?);
            }
            _ => {
                return Err(format!("field {field_name} type {field_type} is not a domain — nested structs need resolve_struct_to_ordinals recursively"));
            }
        }
    }

    Ok(ordinals)
}

/// Render a domain variant from its ordinal.
pub fn render_domain_from_ordinal(
    db: &DbInstance,
    domain_name: &str,
    ordinal: i32,
) -> Result<String, String> {
    query_variant_by_ordinal(db, domain_name, ordinal)
}

/// Render a full type from a byte slice using CozoDB schema.
/// For domains: reads one byte as ordinal, looks up variant name.
/// For structs: reads sequential bytes as field ordinals, renders each.
pub fn render_from_bytes(
    db: &DbInstance,
    type_name: &str,
    bytes: &[u8],
) -> Result<String, String> {
    // Check if it's a domain or struct
    let script = format!(
        "?[kind] := *node{{kind, name: '{}'}}",
        type_name.replace('\'', "\\'")
    );
    let result = db
        .run_script(&script, Default::default(), cozo::ScriptMutability::Immutable)
        .map_err(|e| format!("render type lookup: {e}"))?;

    let kind = result
        .rows
        .first()
        .and_then(|row| row[0].get_str().map(|s| s.to_string()))
        .ok_or_else(|| format!("type {type_name} not found in DB"))?;

    match kind.as_str() {
        "domain" => {
            if bytes.is_empty() {
                return Err("empty bytes for domain".to_string());
            }
            let ordinal = bytes[0] as i32;
            render_domain_from_ordinal(db, type_name, ordinal)
        }
        "struct" => {
            let ordinals: Vec<i32> = bytes.iter().map(|b| *b as i32).collect();
            render_struct_from_ordinals(db, type_name, &ordinals)
        }
        other => Err(format!("unknown type kind: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{create_db, insert_ast};
    use crate::parser::parse_source;

    #[test]
    fn render_domain_variant() {
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        assert_eq!(render_domain_from_ordinal(&db, "Element", 0).unwrap(), "Fire");
        assert_eq!(render_domain_from_ordinal(&db, "Element", 1).unwrap(), "Earth");
        assert_eq!(render_domain_from_ordinal(&db, "Element", 2).unwrap(), "Air");
        assert_eq!(render_domain_from_ordinal(&db, "Element", 3).unwrap(), "Water");
    }

    #[test]
    fn render_domain_from_byte() {
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        // Byte 0x02 = ordinal 2 = Air
        assert_eq!(render_from_bytes(&db, "Element", &[0x02]).unwrap(), "Air");
    }

    #[test]
    fn render_struct_from_ordinal_list() {
        let db = create_db().unwrap();
        let src = "Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)\nNatalChart { SunSign Sign MoonSign Sign Rising Sign }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // SunSign=Aries(0), MoonSign=Cancer(3), Rising=Libra(6)
        let rendered = render_struct_from_ordinals(&db, "NatalChart", &[0, 3, 6]).unwrap();
        assert_eq!(rendered, "SunSign: Aries, MoonSign: Cancer, Rising: Libra");
    }

    #[test]
    fn render_struct_from_raw_bytes() {
        let db = create_db().unwrap();
        let src = "Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)\nNatalChart { SunSign Sign MoonSign Sign Rising Sign }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // bytes: [0, 3, 6] = Aries, Cancer, Libra
        let rendered = render_from_bytes(&db, "NatalChart", &[0, 3, 6]).unwrap();
        assert_eq!(rendered, "SunSign: Aries, MoonSign: Cancer, Rising: Libra");
    }

    #[test]
    fn render_unknown_ordinal_errors() {
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        assert!(render_domain_from_ordinal(&db, "Element", 99).is_err());
    }

    #[test]
    fn render_unknown_domain_errors() {
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        assert!(render_domain_from_ordinal(&db, "Nonexistent", 0).is_err());
    }

    #[test]
    fn render_unknown_type_errors() {
        let db = create_db().unwrap();
        assert!(render_from_bytes(&db, "Nonexistent", &[0]).is_err());
    }

    #[test]
    fn render_empty_bytes_domain_errors() {
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        assert!(render_from_bytes(&db, "Element", &[]).is_err());
    }

    #[test]
    fn render_multiple_domains() {
        let db = create_db().unwrap();
        let src = "Element (Fire Earth Air Water)\nModality (Cardinal Fixed Mutable)";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        assert_eq!(render_domain_from_ordinal(&db, "Element", 0).unwrap(), "Fire");
        assert_eq!(render_domain_from_ordinal(&db, "Element", 3).unwrap(), "Water");
        assert_eq!(render_domain_from_ordinal(&db, "Modality", 0).unwrap(), "Cardinal");
        assert_eq!(render_domain_from_ordinal(&db, "Modality", 2).unwrap(), "Mutable");
    }

    #[test]
    fn render_all_12_signs() {
        let db = create_db().unwrap();
        let src = "Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        let expected = [
            "Aries", "Taurus", "Gemini", "Cancer", "Leo", "Virgo",
            "Libra", "Scorpio", "Sagittarius", "Capricorn", "Aquarius", "Pisces",
        ];
        for (i, name) in expected.iter().enumerate() {
            assert_eq!(
                render_domain_from_ordinal(&db, "Sign", i as i32).unwrap(),
                *name,
                "Sign ordinal {i} should be {name}"
            );
        }
    }

    #[test]
    fn render_all_12_signs_from_bytes() {
        let db = create_db().unwrap();
        let src = "Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        for i in 0u8..12 {
            let rendered = render_from_bytes(&db, "Sign", &[i]).unwrap();
            assert!(!rendered.is_empty(), "byte {i} should render to a sign name");
        }
    }

    #[test]
    fn render_struct_with_mixed_domains() {
        let db = create_db().unwrap();
        let src = "\
Element (Fire Earth Air Water)
Modality (Cardinal Fixed Mutable)
SignInfo { Elem Element Mod Modality }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Fire=0, Cardinal=0
        let rendered = render_struct_from_ordinals(&db, "SignInfo", &[0, 0]).unwrap();
        assert_eq!(rendered, "Elem: Fire, Mod: Cardinal");

        // Water=3, Mutable=2
        let rendered = render_struct_from_ordinals(&db, "SignInfo", &[3, 2]).unwrap();
        assert_eq!(rendered, "Elem: Water, Mod: Mutable");
    }

    #[test]
    fn render_struct_too_few_ordinals_errors() {
        let db = create_db().unwrap();
        let src = "Sign (Aries Taurus)\nChart { First Sign Second Sign Third Sign }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Only 2 ordinals for 3 fields — error
        assert!(render_struct_from_ordinals(&db, "Chart", &[0, 1]).is_err());
    }

    #[test]
    fn render_full_chart_from_bytes() {
        let db = create_db().unwrap();
        let src = "\
Element (Fire Earth Air Water)
Modality (Cardinal Fixed Mutable)
Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)
Planet (Sun Moon Mercury Venus Mars Jupiter Saturn Uranus Neptune Pluto)
Placement { Body Planet Position Sign }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Sun=0 in Aries=0
        let rendered = render_from_bytes(&db, "Placement", &[0, 0]).unwrap();
        assert_eq!(rendered, "Body: Sun, Position: Aries");

        // Jupiter=5 in Sagittarius=8
        let rendered = render_from_bytes(&db, "Placement", &[5, 8]).unwrap();
        assert_eq!(rendered, "Body: Jupiter, Position: Sagittarius");

        // Pluto=9 in Pisces=11
        let rendered = render_from_bytes(&db, "Placement", &[9, 11]).unwrap();
        assert_eq!(rendered, "Body: Pluto, Position: Pisces");
    }

    #[test]
    fn render_complex_recursive_type() {
        let db = create_db().unwrap();
        let src = "\
Element (Fire Earth Air Water)
Modality (Cardinal Fixed Mutable)
Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)
Planet (Sun Moon Mercury Venus Mars Jupiter Saturn Uranus Neptune Pluto)
House (First Second Third Fourth Fifth Sixth Seventh Eighth Ninth Tenth Eleventh Twelfth)
Dignity (Ruler Exalted Detriment Fall Peregrine)
AspectKind (Conjunction Opposition Trine Square Sextile)
Placement { Body Planet Position Sign HouseNum House }
Aspect { Kind AspectKind First Planet Second Planet }
NatalChart { SunPlacement Placement MoonPlacement Placement Dominant Element }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Placement: Body=Sun(0), Position=Aries(0), HouseNum=First(0)
        let rendered = render_struct_from_ordinals(&db, "Placement", &[0, 0, 0]).unwrap();
        assert_eq!(rendered, "Body: Sun, Position: Aries, HouseNum: First");

        // Placement: Body=Jupiter(5), Position=Sagittarius(8), HouseNum=Ninth(8)
        let rendered = render_struct_from_ordinals(&db, "Placement", &[5, 8, 8]).unwrap();
        assert_eq!(rendered, "Body: Jupiter, Position: Sagittarius, HouseNum: Ninth");

        // Aspect: Kind=Trine(2), First=Sun(0), Second=Jupiter(5)
        let rendered = render_struct_from_ordinals(&db, "Aspect", &[2, 0, 5]).unwrap();
        assert_eq!(rendered, "Kind: Trine, First: Sun, Second: Jupiter");

        // NatalChart — nested structs!
        // SunPlacement: Body=Sun(0), Position=Aries(0), HouseNum=First(0)
        // MoonPlacement: Body=Moon(1), Position=Cancer(3), HouseNum=Fourth(3)
        // Dominant: Fire(0)
        let rendered = render_struct_from_ordinals(
            &db, "NatalChart",
            &[0, 0, 0,    // SunPlacement
              1, 3, 3,    // MoonPlacement
              0],          // Dominant = Fire
        ).unwrap();
        assert_eq!(
            rendered,
            "SunPlacement: (Body: Sun, Position: Aries, HouseNum: First), MoonPlacement: (Body: Moon, Position: Cancer, HouseNum: Fourth), Dominant: Fire"
        );
    }

    #[test]
    fn render_deeply_nested() {
        let db = create_db().unwrap();
        let src = "\
Color (Red Green Blue)
Shape (Circle Square Triangle)
Material (Wood Metal Glass)
Surface { Color Color Texture Material }
Object { Shape Shape Surface Surface }
Scene { Left Object Right Object }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Scene with two objects, each having shape + surface (color + material)
        // Left: Circle(0), Red(0) Wood(0)
        // Right: Square(1), Blue(2) Glass(2)
        let rendered = render_struct_from_ordinals(
            &db, "Scene",
            &[0, 0, 0,    // Left: Shape=Circle, Surface(Color=Red, Texture=Wood)
              1, 2, 2],   // Right: Shape=Square, Surface(Color=Blue, Texture=Glass)
        ).unwrap();
        assert_eq!(
            rendered,
            "Left: (Shape: Circle, Surface: (Color: Red, Texture: Wood)), Right: (Shape: Square, Surface: (Color: Blue, Texture: Glass))"
        );
    }

    #[test]
    fn full_roundtrip_aski_to_ordinals_to_string() {
        // FULL PIPELINE: aski source → parse → DB → resolve names to ordinals → render back
        let db = create_db().unwrap();
        let src = "\
Element (Fire Earth Air Water)
Modality (Cardinal Fixed Mutable)
Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)
Planet (Sun Moon Mercury Venus Mars Jupiter Saturn Uranus Neptune Pluto)
House (First Second Third Fourth Fifth Sixth Seventh Eighth Ninth Tenth Eleventh Twelfth)
Placement { Body Planet Position Sign HouseNum House }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Resolve aski-style field values to ordinals via DB
        // "Sun in Aries in the First house"
        let ordinals = resolve_struct_to_ordinals(&db, "Placement", &[
            ("Body", "Sun"),
            ("Position", "Aries"),
            ("HouseNum", "First"),
        ]).unwrap();

        assert_eq!(ordinals, vec![0, 0, 0]);

        // Render back from ordinals
        let rendered = render_struct_from_ordinals(&db, "Placement", &ordinals).unwrap();
        assert_eq!(rendered, "Body: Sun, Position: Aries, HouseNum: First");

        // Another placement: Jupiter in Sagittarius in the Ninth house
        let ordinals = resolve_struct_to_ordinals(&db, "Placement", &[
            ("Body", "Jupiter"),
            ("Position", "Sagittarius"),
            ("HouseNum", "Ninth"),
        ]).unwrap();

        assert_eq!(ordinals, vec![5, 8, 8]);

        let rendered = render_struct_from_ordinals(&db, "Placement", &ordinals).unwrap();
        assert_eq!(rendered, "Body: Jupiter, Position: Sagittarius, HouseNum: Ninth");
    }

    #[test]
    fn full_roundtrip_domain_resolve_and_render() {
        let db = create_db().unwrap();
        let src = "Element (Fire Earth Air Water)";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Resolve each name to ordinal, then render back
        for name in &["Fire", "Earth", "Air", "Water"] {
            let ordinal = resolve_variant_ordinal(&db, "Element", name).unwrap();
            let rendered = render_domain_from_ordinal(&db, "Element", ordinal).unwrap();
            assert_eq!(&rendered, name, "round-trip failed for {name}");
        }
    }

    #[test]
    fn full_roundtrip_bytes() {
        // The complete journey: aski source → DB → resolve to ordinals → to bytes → render from bytes
        let db = create_db().unwrap();
        let src = "\
Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)
NatalChart { SunSign Sign MoonSign Sign Rising Sign }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Resolve Aries, Cancer, Libra to ordinals
        let sun = resolve_variant_ordinal(&db, "Sign", "Aries").unwrap();
        let moon = resolve_variant_ordinal(&db, "Sign", "Cancer").unwrap();
        let rising = resolve_variant_ordinal(&db, "Sign", "Libra").unwrap();

        // Convert to bytes (what rkyv would produce for unit-variant domains)
        let bytes: Vec<u8> = vec![sun as u8, moon as u8, rising as u8];

        // Render from raw bytes
        let rendered = render_from_bytes(&db, "NatalChart", &bytes).unwrap();
        assert_eq!(rendered, "SunSign: Aries, MoonSign: Cancer, Rising: Libra");
    }

    #[test]
    fn render_from_rkyv_serialized_message() {
        // THE REAL USE CASE: a program serializes aski types with rkyv,
        // another program receives the bytes and renders to string using CozoDB.

        // Step 1: define types in aski source
        let db = create_db().unwrap();
        let src = "\
Element (Fire Earth Air Water)
Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)
Planet (Sun Moon Mercury Venus Mars Jupiter Saturn Uranus Neptune Pluto)
House (First Second Third Fourth Fifth Sixth Seventh Eighth Ninth Tenth Eleventh Twelfth)
Placement { Body Planet Position Sign HouseNum House }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // Step 2: simulate an rkyv message
        // In a real program, this would be:
        //   let placement = Placement { body: Planet::Sun, position: Sign::Aries, house_num: House::First };
        //   let bytes = rkyv::to_bytes::<rkyv::rancor::Error>(&placement).unwrap();
        //
        // For unit-variant domains, rkyv stores the discriminant as a byte.
        // A struct of domains becomes a sequence of discriminant bytes.
        // So the rkyv bytes for Placement { Sun, Aries, First } are [0, 0, 0].
        let rkyv_message: Vec<u8> = vec![
            0,  // Planet::Sun = ordinal 0
            0,  // Sign::Aries = ordinal 0
            0,  // House::First = ordinal 0
        ];

        // Step 3: the receiving program renders the message using the DB
        let rendered = render_from_bytes(&db, "Placement", &rkyv_message).unwrap();
        assert_eq!(rendered, "Body: Sun, Position: Aries, HouseNum: First");

        // Another message: Jupiter in Sagittarius, Ninth house
        let rkyv_message: Vec<u8> = vec![5, 8, 8];
        let rendered = render_from_bytes(&db, "Placement", &rkyv_message).unwrap();
        assert_eq!(rendered, "Body: Jupiter, Position: Sagittarius, HouseNum: Ninth");

        // The string never existed in the sending program.
        // It was composed on demand by the receiver from the ordinal bytes + DB.
    }

    #[test]
    fn render_nested_rkyv_message() {
        // Nested structs in an rkyv message — the bytes are depth-first ordinals
        let db = create_db().unwrap();
        let src = "\
Element (Fire Earth Air Water)
Sign (Aries Taurus Gemini Cancer Leo Virgo Libra Scorpio Sagittarius Capricorn Aquarius Pisces)
Planet (Sun Moon Mercury Venus Mars Jupiter Saturn Uranus Neptune Pluto)
House (First Second Third Fourth Fifth Sixth Seventh Eighth Ninth Tenth Eleventh Twelfth)
Placement { Body Planet Position Sign HouseNum House }
ChartReport { SunPlacement Placement MoonPlacement Placement DominantElement Element }";
        let items = parse_source(src).unwrap();
        insert_ast(&db, &items).unwrap();

        // rkyv message: two placements + dominant element, depth-first
        let rkyv_message: Vec<u8> = vec![
            0, 0, 0,    // SunPlacement: Sun, Aries, First
            1, 3, 3,    // MoonPlacement: Moon, Cancer, Fourth
            0,           // DominantElement: Fire
        ];

        let rendered = render_from_bytes(&db, "ChartReport", &rkyv_message).unwrap();
        assert_eq!(
            rendered,
            "SunPlacement: (Body: Sun, Position: Aries, HouseNum: First), MoonPlacement: (Body: Moon, Position: Cancer, HouseNum: Fourth), DominantElement: Fire"
        );
    }

    #[test]
    fn render_proves_string_from_db_not_hardcoded() {
        // The key test: rendering comes from the DB, not from code.
        // If we insert different names for the same ordinals, the render changes.
        let db = create_db().unwrap();
        let items = parse_source("Element (Fire Earth Air Water)").unwrap();
        insert_ast(&db, &items).unwrap();

        // Normal: ordinal 0 = Fire
        assert_eq!(render_domain_from_ordinal(&db, "Element", 0).unwrap(), "Fire");

        // Now manually overwrite the variant name in the DB
        db.run_script(
            "?[domain_id, ordinal, name, wraps] := *node{id: domain_id, kind: 'domain', name: 'Element'}, ordinal = 0, name = 'Fuego', wraps = null\n:put variant {domain_id, ordinal => name, wraps}",
            Default::default(),
            cozo::ScriptMutability::Mutable,
        ).unwrap();

        // Same ordinal, different string — proves it's from the DB
        assert_eq!(render_domain_from_ordinal(&db, "Element", 0).unwrap(), "Fuego");
    }
}
