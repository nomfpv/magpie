//! Just enough HTML reading for two known pages. No tree is built: that keeps a scan under a millisecond.

/// The text after `start` up to `end`.
pub fn between<'a>(s: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let a = s.find(start)? + start.len();
    let b = s[a..].find(end)? + a;
    Some(&s[a..b])
}

/// The inside of the tag that carries `id="..."`, up to `end`.
pub fn by_id<'a>(s: &'a str, id: &str, end: &str) -> Option<&'a str> {
    let at = s.find(&format!("id=\"{id}\""))?;
    let open = s[at..].find('>')? + at + 1;
    let close = s[open..].find(end)? + open;
    Some(&s[open..close])
}

pub fn attr<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    between(s, &format!("{name}=\""), "\"")
}

/// Visible text: tags away, entities decoded, white space folded. `<br>` counts as a space.
pub fn text(s: &str) -> String {
    let mut out = String::with_capacity(s.len() / 2);
    let mut rest = s;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        out.push(' ');
        let tail = &rest[i..];
        let skip = ["script", "style", "svg"].iter().find(|t| tail[1..].starts_with(**t));
        let end = match skip {
            Some(t) => tail.find(&format!("</{t}>")).map(|e| e + t.len() + 3),
            None => tail.find('>').map(|e| e + 1),
        };
        match end {
            Some(e) => rest = &tail[e..],
            None => return fold(&decode(&out)),
        }
    }
    out.push_str(rest);
    fold(&decode(&out))
}

fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

pub fn decode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.bytes().take(10).position(|b| b == b';') else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "euro" => Some('€'),
            _ => name.strip_prefix('#').and_then(|n| {
                let v = match n.strip_prefix(['x', 'X']) {
                    Some(h) => u32::from_str_radix(h, 16).ok(),
                    None => n.parse().ok(),
                };
                v.and_then(char::from_u32)
            }),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_text() {
        assert_eq!(text("<p>32&quot; <b>QLED</b><svg><path d='a>b'/></svg>&#x2F;12 &amp; mehr</p>"), "32\" QLED /12 & mehr");
        assert_eq!(decode("a & b &bogus; ä&"), "a & b &bogus; ä&");
        assert_eq!(by_id("<h2 class=\"x\" id=\"p\"> 5 €</h2>", "p", "</h2>"), Some(" 5 €"));
    }
}
