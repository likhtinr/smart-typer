use super::*;
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn usable(text: &str) -> bool {
    !text.trim().is_empty() && !text.contains('\0')
}

// Only validate known directives. Preserve unknown literal tokens in code snippets.
// Called outside the keyboard hook, before the form, clipboard or counter reservation.
pub(super) fn valid_template(text: &str, vars: &HashMap<String, String>, allow_vars: bool) -> bool {
    if !usable(text) {
        return false;
    }
    let mut rest = text;
    while let Some((_, after)) = rest.split_once("{{") {
        let Some((raw, tail)) = after.split_once("}}") else {
            return ![
                "ask:",
                "env:",
                "random:",
                "date:",
                "time:",
                "counter:",
                "clipboard",
                "cursor",
            ]
            .iter()
            .any(|prefix| after.trim_start().starts_with(prefix));
        };
        let token = raw.trim();
        let valid = if let Some(n) = token.strip_prefix("random:") {
            n.trim()
                .parse::<usize>()
                .is_ok_and(|v| (1..=64).contains(&v))
        } else if token.starts_with("date+") || token.starts_with("date-") {
            expand_date_offset(&token[4..]).is_some()
        } else if let Some(fmt) = token
            .strip_prefix("date:")
            .or_else(|| token.strip_prefix("time:"))
        {
            use std::fmt::Write;
            !fmt.trim().is_empty()
                && write!(String::new(), "{}", Local::now().format(fmt.trim())).is_ok()
        } else if let Some(name) = token
            .strip_prefix("ask:")
            .or_else(|| token.strip_prefix("env:"))
        {
            !name.trim().is_empty()
        } else if allow_vars && vars.contains_key(token) {
            let v = &vars[token];
            v.trim().is_empty() || valid_template(v, vars, false)
        } else {
            true
        };
        if !valid {
            return false;
        }
        rest = tail;
    }
    true
}

// Freeze the choice in the transient rule. PendingAsk owns this copy until submit/cancel.
pub(super) fn choose_variant(
    mut rule: ShortcutRule,
    vars: &HashMap<String, String>,
) -> Option<ShortcutRule> {
    let chosen = rule
        .contents
        .iter()
        .filter(|v| valid_template(v, vars, true))
        .choose(&mut rand::rng())?
        .clone();
    rule.contents = vec![chosen];
    Some(rule)
}

fn trigger(r: &ShortcutRule) -> String {
    match r.activation.as_str() {
        ";" | "!" => format!("{}{}", r.activation, r.trigger),
        _ => r.trigger.clone(),
    }
}

// Slice the original input on a character boundary before comparing case.
// A lowercase conversion can expand one character into several. Never infer
// Backspace count from the transformed string or match inside one character.
fn matches(buffer: &str, key: &str, r: &ShortcutRule) -> bool {
    let Some((start, _)) = buffer
        .char_indices()
        .rev()
        .nth(key.chars().count().saturating_sub(1))
    else {
        return false;
    };
    let typed = &buffer[start..];
    if typed != key && (r.match_case || typed.to_lowercase() != key.to_lowercase()) {
        return false;
    }
    // A single Backspace may remove a whole grapheme in some editors.
    // Avoid deleting adjacent text for combining marks and joined emoji.
    if typed.graphemes(true).count() != typed.chars().count() {
        return false;
    }
    r.activation != "typo"
        || !buffer[..start]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

pub(super) fn find_match<'a>(
    rules: &'a [ShortcutRule],
    buffer: &str,
) -> Option<(&'a ShortcutRule, String)> {
    let mut longest = 0;
    let mut found = None;
    for r in rules {
        if !r.use_everywhere || r.is_deleted || !usable(&r.trigger) {
            continue;
        }
        let key = trigger(r);
        let len = key.chars().count();
        if len < longest || !matches(buffer, &key, r) || !r.contents.iter().any(|v| usable(v)) {
            continue;
        }
        if len == longest {
            found = None
        } else {
            longest = len;
            found = Some((r, key))
        }
    }
    found
}
