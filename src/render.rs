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

/// Render a struct from a flat list of ordinals, using CozoDB schema.
/// Input: type name + ordinals for each field (in declaration order).
/// Output: "FieldName: VariantName, FieldName: VariantName, ..."
pub fn render_struct_from_ordinals(
    db: &DbInstance,
    type_name: &str,
    ordinals: &[i32],
) -> Result<String, String> {
    // Query the struct's fields in declaration order
    let script = format!(
        "?[ordinal, field_name, type_ref] := *node{{id, kind: 'struct', name: '{}'}}, *field{{struct_id: id, ordinal, name: field_name, type_ref}} :order ordinal",
        type_name.replace('\'', "\\'")
    );
    let result = db
        .run_script(&script, Default::default(), cozo::ScriptMutability::Immutable)
        .map_err(|e| format!("render struct query: {e}"))?;

    let mut parts = Vec::new();
    for (i, row) in result.rows.iter().enumerate() {
        let field_name = row[1].get_str().unwrap_or("");
        let field_type = row[2].get_str().unwrap_or("");

        if let Some(&ordinal) = ordinals.get(i) {
            // Try to look up as a domain variant
            match query_variant_by_ordinal(db, field_type, ordinal) {
                Ok(variant_name) => {
                    parts.push(format!("{field_name}: {variant_name}"));
                }
                Err(_) => {
                    // Not a domain — render as raw value
                    parts.push(format!("{field_name}: {ordinal}"));
                }
            }
        }
    }

    Ok(parts.join(", "))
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
}
