//! Expansion of `$NAME`, `${NAME}` and `${NAME:-default}` in a text.

use crate::error::Error;

/// Replaces each variable in `text` with what `value_of` gives for its name. A
/// default is used, and expanded in the same way, only when `value_of` gives
/// nothing. `$$` gives `$`, a `${` without a name or without its `}` is an
/// error, and any other `$` stays.
pub fn expand(text: &str, value_of: &impl Fn(&str) -> Option<String>) -> Result<String, Error> {
    let mut expanded = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('$') {
        expanded.push_str(before);
        rest = if let Some(after) = after.strip_prefix('$') {
            expanded.push('$');
            after
        } else if after.starts_with('{') {
            let (inside, after) = braced(after).ok_or_else(|| Error::VariableNotComplete {
                written: format!("${after}"),
            })?;
            expanded.push_str(&braced_value(inside, value_of)?);
            after
        } else {
            let end = after.find(|c| !is_in_a_name(c)).unwrap_or(after.len());
            let (name, after) = after.split_at(end);
            if name.is_empty() {
                expanded.push('$');
            } else {
                expanded.push_str(&value(name, value_of)?);
            }
            after
        };
    }
    expanded.push_str(rest);
    Ok(expanded)
}

fn value(name: &str, value_of: &impl Fn(&str) -> Option<String>) -> Result<String, Error> {
    value_of(name).ok_or_else(|| Error::VariableNotSet { name: name.into() })
}

fn braced_value(inside: &str, value_of: &impl Fn(&str) -> Option<String>) -> Result<String, Error> {
    match inside.split_once(":-") {
        Some((name, default)) => match value_of(name) {
            Some(value) => Ok(value),
            None => expand(default, value_of),
        },
        _ => value(inside, value_of),
    }
}

fn braced(after_dollar: &str) -> Option<(&str, &str)> {
    let text = after_dollar.strip_prefix('{')?;
    let mut still_open = 1;
    let mut after_a_dollar = false;
    for (at, c) in text.char_indices() {
        match c {
            '{' if after_a_dollar => still_open += 1,
            '}' => still_open -= 1,
            _ => {}
        }
        if still_open == 0 {
            let inside = &text[..at];
            let has_a_name = !inside.is_empty() && !inside.starts_with(":-");
            return has_a_name.then_some((inside, &text[at + 1..]));
        }
        after_a_dollar = c == '$' && !after_a_dollar;
    }
    None
}

fn is_in_a_name(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing_is_set(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn given_a_brace_without_its_own_dollar_when_expand_then_the_default_ends_at_the_first_close() {
        for (text, expanded) in [("${N:-a{b}c", "a{bc"), ("${N:-$${x}c", "${xc")] {
            assert_eq!(expand(text, &nothing_is_set).unwrap(), expanded, "{text}");
        }
    }
}
