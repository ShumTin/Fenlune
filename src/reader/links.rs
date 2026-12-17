use std::collections::HashMap;

use percent_encoding::percent_decode_str;

use super::Heading;

pub(crate) fn web_address(address: &str) -> bool {
    let Some((scheme, rest)) = address.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && !host.is_empty()
        && !host.contains('@')
        && !host.contains(char::is_whitespace)
        && !address.contains(['"', '\\', '<', '>'])
        && !address.contains(char::is_control)
}

pub(crate) fn external(address: &str) -> bool {
    if web_address(address) {
        return true;
    }
    let Some((scheme, rest)) = address.split_once(':') else {
        return false;
    };
    if address.contains(['"', '\\', '<', '>']) || address.contains(char::is_control) {
        return false;
    }
    match scheme.to_ascii_lowercase().as_str() {
        "mailto" => rest
            .split('?')
            .next()
            .is_some_and(|email| email.contains('@')),
        "tel" => {
            !rest.is_empty()
                && rest
                    .chars()
                    .all(|c| c.is_ascii_digit() || "+-(). ".contains(c))
        }
        _ => false,
    }
}

fn slug(title: &str) -> String {
    let mut result = String::new();
    for ch in title.trim().chars() {
        if ch.is_whitespace() {
            result.push('-');
        } else if ch.is_alphanumeric() || matches!(ch, '-' | '_') {
            result.extend(ch.to_lowercase());
        }
    }
    if result.is_empty() {
        "section".into()
    } else {
        result
    }
}

pub(crate) fn fragment(text: &str) -> Option<String> {
    let title = percent_decode_str(text).decode_utf8().ok()?;
    (!title.is_empty()).then(|| slug(&title))
}

// 文内跳转和导出共用一套标题编号，同名标题依次追加 -1、-2。
pub(crate) fn anchors(headings: &[Heading]) -> impl Iterator<Item = (usize, String)> {
    let mut used = HashMap::new();
    headings.iter().map(move |heading| {
        let base = slug(&heading.title);
        let mut id = base.clone();
        let mut index = *used.get(&base).unwrap_or(&0);
        while used.contains_key(&id) {
            index += 1;
            id = format!("{base}-{index}");
        }
        used.insert(base, index);
        if index != 0 {
            used.insert(id.clone(), 0);
        }
        (heading.offset, id)
    })
}
