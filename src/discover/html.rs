//! Narrow HTML extraction: remote markup is data, never rendered or executed.
use super::*;
struct Element<'a> {
    name: &'a str,
    attrs: &'a str,
    inner: &'a str,
}
fn tag_end(s: &str, start: usize) -> Option<usize> {
    let mut quote = 0;
    for (i, b) in s.as_bytes().iter().enumerate().skip(start) {
        if quote != 0 {
            if *b == quote {
                quote = 0;
            }
        } else if *b == b'\'' || *b == b'"' {
            quote = *b;
        } else if *b == b'>' {
            return Some(i);
        }
    }
    None
}
fn elements(html: &str) -> Vec<Element<'_>> {
    let mut out = Vec::new();
    let mut stack = Vec::new();
    let mut at = 0;
    while let Some(i) = html[at..].find('<') {
        let start = at + i;
        if html[start..].starts_with("<!--") {
            if let Some(end) = html[start + 4..].find("-->") {
                at = start + 4 + end + 3;
                continue;
            } else {
                break;
            }
        }
        let Some(end) = tag_end(html, start + 1) else {
            break;
        };
        at = end + 1;
        let body = html[start + 1..end].trim();
        let closing = body.starts_with('/');
        let body = body.trim_start_matches('/');
        let n = body
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(body.len());
        let name = &body[..n];
        if !matches!(name, "article" | "h2" | "p" | "span" | "a") {
            continue;
        }
        if closing {
            if let Some(index) = stack
                .iter()
                .rposition(|(kind, _, _): &(&str, &str, usize)| *kind == name)
            {
                let (kind, attrs, inner) = stack[index];
                stack.truncate(index);
                out.push(Element {
                    name: kind,
                    attrs,
                    inner: &html[inner..start],
                });
                if out.len() > 20000 {
                    break;
                }
            }
        } else if !body.ends_with('/') && stack.len() < 128 {
            stack.push((name, body[n..].trim(), at));
        }
    }
    out
}
fn attr<'a>(mut attrs: &'a str, key: &str) -> Option<&'a str> {
    while !attrs.is_empty() {
        attrs = attrs.trim_start();
        let n = attrs
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(attrs.len());
        if n == 0 {
            attrs = &attrs[1..];
            continue;
        }
        let name = &attrs[..n];
        attrs = attrs[n..].trim_start();
        if !attrs.starts_with('=') {
            continue;
        }
        attrs = attrs[1..].trim_start();
        let quote = attrs.as_bytes().first().copied()?;
        let value;
        if quote == b'\'' || quote == b'"' {
            attrs = &attrs[1..];
            let end = attrs.find(quote as char)?;
            value = &attrs[..end];
            attrs = &attrs[end + 1..];
        } else {
            let end = attrs.find(char::is_whitespace).unwrap_or(attrs.len());
            value = &attrs[..end];
            attrs = &attrs[end..];
        }
        if name == key {
            return Some(value);
        }
    }
    None
}
fn entities(value: &str) -> String {
    let mut out = String::new();
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|e| *e < 16) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some(' '),
            "ndash" => Some('–'),
            "mdash" => Some('—'),
            "hellip" => Some('…'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|s| s.parse().ok()))
                .and_then(char::from_u32),
        };
        if let Some(c) = decoded {
            out.push(c);
        } else {
            out.push_str(&rest[..=end]);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}
fn plain(html: &str, limit: usize) -> String {
    let mut text = String::new();
    let mut at = 0;
    while let Some(i) = html[at..].find('<') {
        let start = at + i;
        text.push_str(&html[at..start]);
        let Some(end) = tag_end(html, start + 1) else {
            break;
        };
        let body = html[start + 1..end].trim();
        at = end + 1;
        if let Some(kind) = ["script", "style", "svg"]
            .iter()
            .find(|kind| body.starts_with(**kind))
        {
            if let Some(stop) = html[at..].find(&format!("</{kind}>")) {
                at += stop + kind.len() + 3;
            }
        }
        text.push(' ');
    }
    text.push_str(&html[at..]);
    entities(&text)
        .chars()
        .filter(|c| !c.is_control() || c.is_whitespace())
        .filter(|c| !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(limit)
        .collect()
}
fn count(text: &str) -> Option<u64> {
    let text = text.trim();
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit() || b == b',') {
        return None;
    }
    text.replace(',', "").parse().ok()
}
pub(super) fn parse(html: &str, period: Period) -> Result<Vec<Project>, String> {
    if html.len() > MAX_PAGE {
        return Err("GitHub page exceeded the size limit.".into());
    }
    let mut projects = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for article in elements(html).into_iter().filter(|e| {
        e.name == "article"
            && attr(e.attrs, "class").is_some_and(|s| s.split_whitespace().any(|c| c == "Box-row"))
    }) {
        let children = elements(article.inner);
        let repo = children
            .iter()
            .find(|e| e.name == "h2")
            .and_then(|h| {
                elements(h.inner)
                    .into_iter()
                    .find(|e| e.name == "a")
                    .and_then(|e| attr(e.attrs, "href"))
            })
            .and_then(|href| href.strip_prefix('/'));
        let Some(repo) = repo.filter(|r| valid_repo(r)) else {
            continue;
        };
        if !seen.insert(repo.to_ascii_lowercase()) {
            continue;
        }
        let description = children
            .iter()
            .find(|e| e.name == "p")
            .map(|e| plain(e.inner, 640))
            .unwrap_or_default();
        let language = children
            .iter()
            .find(|e| attr(e.attrs, "itemprop") == Some("programmingLanguage"))
            .map(|e| plain(e.inner, 32))
            .unwrap_or_default();
        let stars = children
            .iter()
            .find(|e| {
                e.name == "a"
                    && attr(e.attrs, "href") == Some(format!("/{repo}/stargazers").as_str())
            })
            .and_then(|e| count(&plain(e.inner, 40)));
        let gained = children.iter().filter(|e| e.name == "span").find_map(|e| {
            let value = plain(e.inner, 100);
            let suffix = format!(" stars {}", period.unit());
            value.strip_suffix(&suffix).and_then(count)
        });
        projects.push(Project {
            repo: repo.into(),
            description,
            language,
            stars,
            gained,
        });
        if projects.len() == MAX_PROJECTS {
            break;
        }
    }
    if projects.is_empty() {
        Err(
            "GitHub returned no readable Trending projects. Try Refresh or open the source page."
                .into(),
        )
    } else {
        Ok(projects)
    }
}
