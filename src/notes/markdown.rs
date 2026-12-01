use std::collections::BTreeSet;
#[derive(Clone, Debug)]
pub enum Block {
    Heading(usize, String),
    Text(String),
    Code(String),
    Quote(String),
    Bullet(String),
    Task {
        line: usize,
        done: bool,
        text: String,
    },
    Rule,
    Partial,
}
fn source_lines(text: &str) -> Vec<(usize, &str)> {
    let mut fence = None;
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trim = line.trim_start();
        if trim.starts_with("```") || trim.starts_with("~~~") {
            let kind = &trim[..3];
            if fence == Some(kind) {
                fence = None;
            } else if fence.is_none() {
                fence = Some(kind);
            }
            continue;
        }
        if fence.is_none() {
            out.push((index, line));
        }
    }
    out
}
pub fn task_marker(line: &str) -> Option<usize> {
    let trim = line.trim_start();
    let rest = trim
        .strip_prefix("- ")
        .or_else(|| trim.strip_prefix("* "))?;
    if ["[ ]", "[x]", "[X]"].iter().any(|m| rest.starts_with(m))
        && rest
            .as_bytes()
            .get(3)
            .is_none_or(|b| b.is_ascii_whitespace())
    {
        Some(line.len() - trim.len() + 2)
    } else {
        None
    }
}
pub fn tasks(text: &str) -> (usize, usize) {
    let mut open = 0;
    let mut done = 0;
    for (_, line) in source_lines(text) {
        if let Some(i) = task_marker(line) {
            if &line[i..i + 3] == "[ ]" {
                open += 1;
            } else {
                done += 1;
            }
        }
    }
    (open, done)
}
fn without_code(line: &str) -> String {
    let mut code = false;
    line.split('`')
        .filter_map(|s| {
            let keep = !code;
            code = !code;
            keep.then_some(s)
        })
        .collect::<Vec<_>>()
        .join(" ")
}
pub fn links(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for (_, line) in source_lines(text) {
        let line = without_code(line);
        let mut rest = line.as_str();
        while let Some(i) = rest.find("[[") {
            rest = &rest[i + 2..];
            let Some(end) = rest.find("]]") else {
                break;
            };
            let raw = &rest[..end];
            let (target, label) = raw.split_once('|').unwrap_or((raw, raw));
            let target = target.split('#').next().unwrap_or(target).trim();
            let label = label.trim();
            if !target.is_empty()
                && target.chars().count() <= 100
                && !target.chars().any(char::is_control)
                && seen.insert(target.to_lowercase())
            {
                out.push((target.into(), label.chars().take(120).collect()));
                if out.len() == 64 {
                    return out;
                }
            }
            rest = &rest[end + 2..];
        }
    }
    out
}
pub fn tags(text: &str) -> Vec<String> {
    let mut set = BTreeSet::new();
    for (_, line) in source_lines(text) {
        let line = without_code(line);
        for word in line.split_whitespace() {
            if let Some(tag) = word.strip_prefix('#') {
                let tag: String = tag
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/'))
                    .take(40)
                    .collect();
                if !tag.is_empty() {
                    set.insert(tag.to_lowercase());
                    if set.len() == 32 {
                        return set.into_iter().collect();
                    }
                }
            }
        }
    }
    set.into_iter().collect()
}
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut fence = None;
    let mut code = String::new();
    let mut code_truncated = false;
    for (index, line) in text.lines().enumerate() {
        if out.len() >= 256 {
            out.push(Block::Partial);
            break;
        }
        let trim = line.trim();
        if trim.starts_with("```") || trim.starts_with("~~~") {
            let kind = &trim[..3];
            if fence == Some(kind) {
                out.push(Block::Code(std::mem::take(&mut code)));
                if code_truncated {
                    out.push(Block::Partial);
                }
                fence = None;
                code_truncated = false;
            } else if fence.is_none() {
                fence = Some(kind);
            } else if code.len() < 8192 {
                code.push_str(line);
                code.push('\n');
            }
            continue;
        }
        if fence.is_some() {
            if code.len() + line.len() < 8192 {
                code.push_str(line);
                code.push('\n');
            } else {
                code_truncated = true;
            }
            continue;
        }
        if trim.is_empty() {
            continue;
        }
        let clipped: String = trim.chars().take(2048).collect();
        let trim = clipped.as_str();
        if let Some(at) = task_marker(line) {
            out.push(Block::Task {
                line: index,
                done: &line[at..at + 3] != "[ ]",
                text: line[at + 3..].trim().chars().take(2048).collect(),
            });
        } else if matches!(trim, "---" | "***" | "___") {
            out.push(Block::Rule);
        } else if let Some(t) = trim.strip_prefix('>') {
            out.push(Block::Quote(t.trim().into()));
        } else {
            let depth = trim.bytes().take_while(|b| *b == b'#').count();
            if (1..=6).contains(&depth) && trim.as_bytes().get(depth) == Some(&b' ') {
                out.push(Block::Heading(depth, trim[depth + 1..].into()));
            } else if let Some(t) = trim.strip_prefix("- ").or_else(|| trim.strip_prefix("* ")) {
                out.push(Block::Bullet(t.into()));
            } else {
                out.push(Block::Text(trim.into()));
            }
        }
        if line.chars().count() > 2048 {
            out.push(Block::Partial);
        }
    }
    if fence.is_some() {
        out.push(Block::Code(code));
        if code_truncated {
            out.push(Block::Partial);
        }
    }
    out
}
pub fn inline(source: &str) -> (String, Vec<rune::Span>) {
    let mut display = String::new();
    let mut spans = Vec::new();
    let mut rest = source;
    while !rest.is_empty() {
        let marker = if rest.starts_with("**") {
            Some(("**", 2))
        } else if rest.starts_with('`') {
            Some(("`", 1))
        } else if rest.starts_with('*') {
            Some(("*", 1))
        } else {
            None
        };
        if let Some((marker, len)) = marker {
            if let Some(end) = rest[len..].find(marker) {
                let content = &rest[len..len + end];
                let start = display.len();
                display.push_str(content);
                let span = rune::Span::new(start, display.len());
                spans.push(if marker == "**" {
                    span.bold()
                } else if marker == "*" {
                    span.italic()
                } else {
                    span.mono()
                });
                rest = &rest[len + end + len..];
                continue;
            }
        }
        let c = rest.chars().next().unwrap();
        display.push(c);
        rest = &rest[c.len_utf8()..];
    }
    (display, spans)
}
