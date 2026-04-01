pub mod tokens;
pub mod patterns;
pub mod expressions;
pub mod statements;
pub mod items;
#[cfg(test)]
mod tests;

use chumsky::prelude::*;

use crate::ast::*;
use crate::lexer::Token;
use tokens::skip_newlines;
use items::item;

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
