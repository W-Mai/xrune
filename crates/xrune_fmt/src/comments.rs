//! Rust token spans leave ordinary comments in the gaps between tokens.
//! Combine those gaps with the layout chosen by the DSL and Rust printers.
//! Match siblings in order within their own delimiters, even for repeated names.
use proc_macro2::{Delimiter, Group, TokenTree};

pub(super) fn restore(
    source: &str,
    original: &Group,
    formatted: &str,
    indent: &str,
) -> Option<String> {
    let TokenTree::Group(layout) = syn::parse_str(formatted).ok()? else {
        return None;
    };
    let mut out = String::with_capacity(formatted.len());
    write_group(&mut out, source, original, formatted, &layout, indent)?;
    Some(out)
}

struct Part<'a> {
    gap: &'a str,
    text: &'a str,
    group: Option<Group>,
}

impl Part<'_> {
    fn matches(&self, other: &Self) -> bool {
        match (&self.group, &other.group) {
            (Some(a), Some(b)) => a.delimiter() == b.delimiter(),
            (None, None) => self.text == other.text,
            _ => false,
        }
    }

    // A bare widget gains (), an empty child list can disappear, and
    // list printers may add or remove a final comma.
    fn optional(&self) -> bool {
        matches!(self.text, "," | ";") || self.group.as_ref().is_some_and(|g| g.stream().is_empty())
    }
}

fn parts<'a>(text: &'a str, group: &Group) -> Option<Vec<Part<'a>>> {
    let mut cursor = group.span_open().byte_range().end;
    let mut items = Vec::new();
    for token in group.stream() {
        let span = token.span().byte_range();
        items.push(Part {
            gap: text.get(cursor..span.start)?,
            text: text.get(span.clone())?,
            group: match token {
                TokenTree::Group(g) => Some(g),
                _ => None,
            },
        });
        cursor = span.end;
    }
    items.push(Part {
        gap: text.get(cursor..group.span_close().byte_range().start)?,
        text: "",
        group: None,
    });
    Some(items)
}

fn write_group(
    out: &mut String,
    source: &str,
    original: &Group,
    formatted: &str,
    layout: &Group,
    indent: &str,
) -> Option<()> {
    let original = parts(source, original)?;
    let expand = original
        .iter()
        .any(|p| p.gap.contains('\n') && !p.gap.trim().is_empty());
    let mut before = original.iter().peekable();
    let printed = parts(formatted, layout)?;
    let mut after = printed.iter().peekable();
    let (open, close) = delimiters(layout)?;
    out.push(open);
    let margins = Margins::new(indent);
    let mut first = true;
    let mut separator = false;
    let mut pending = String::new();
    while let (Some(&old), Some(&new)) = (before.peek(), after.peek()) {
        if !old.matches(new) {
            if new.optional() {
                out.push_str(new.gap);
                out.push_str(new.text);
                after.next();
            } else if old.optional() {
                // When a trailing comma or {} disappears, the gap on its
                // left still belongs between the same two siblings.
                if !old.gap.trim().is_empty() {
                    pending.push_str(old.gap);
                }
                if let Some(group) = &old.group {
                    let content = &source
                        [group.span_open().byte_range().end..group.span_close().byte_range().start];
                    if !content.trim().is_empty() {
                        write_empty_group(out, old.text, &pending, content);
                        pending.clear();
                    }
                }
                before.next();
            } else {
                return None;
            }
            continue;
        }
        before.next();
        after.next();
        let gap = if pending.is_empty() {
            old.gap
        } else {
            pending.push_str(old.gap);
            &pending
        };
        let split = expand && (first || new.text.is_empty() || separator);
        margins.write_gap(out, gap, new.gap, new.text, first, split);
        pending.clear();
        if let (Some(a), Some(b)) = (&old.group, &new.group)
            && (old.text.contains("//") || old.text.contains("/*"))
        {
            let mark = out.len();
            let base = line_indent(out).to_owned();
            // A Rust printer can rewrite a subexpression. Keep that group
            // verbatim if its tokens cannot be paired unambiguously.
            if write_group(out, source, a, formatted, b, &base).is_none() {
                out.truncate(mark);
                out.push_str(old.text);
            }
        } else {
            out.push_str(new.text);
        }
        first = false;
        separator = matches!(new.text, "," | ";");
    }
    out.push(close);
    Some(())
}

fn delimiters(group: &Group) -> Option<(char, char)> {
    match group.delimiter() {
        Delimiter::Brace => Some(('{', '}')),
        Delimiter::Bracket => Some(('[', ']')),
        Delimiter::Parenthesis => Some(('(', ')')),
        Delimiter::None => None,
    }
}

// The parser sees an empty list when every child has been commented out.
fn write_empty_group(out: &mut String, token: &str, gap: &str, content: &str) {
    let base = line_indent(out).to_owned();
    let margins = Margins::new(&base);
    let open = &token[..1];
    margins.write_gap(out, gap, " ", open, false, false);
    out.push_str(open);
    margins.write_gap(out, content, "", "", true, true);
    out.push_str(&token[token.len() - 1..]);
}

fn line_indent(s: &str) -> &str {
    let line = s.rsplit('\n').next().unwrap_or_default();
    &line[..line.len() - line.trim_start().len()]
}

struct Margins<'a> {
    base: &'a str,
    inner: String,
}

impl<'a> Margins<'a> {
    fn new(base: &'a str) -> Self {
        Self {
            base,
            inner: format!("{base}    "),
        }
    }

    fn write_gap(
        &self,
        out: &mut String,
        gap: &str,
        space: &str,
        token: &str,
        first: bool,
        split: bool,
    ) {
        let last = token.is_empty();
        let base = self.base;
        let inner = self.inner.as_str();
        let newline = space.contains('\n') || split;
        let next = if last {
            base
        } else if let Some((_, tail)) = space.rsplit_once('\n') {
            tail
        } else {
            inner
        };
        if gap.trim().is_empty() {
            if split && !space.contains('\n') {
                out.push('\n');
                out.push_str(next);
            } else {
                out.push_str(space);
            }
            return;
        }

        let mut rest = gap;
        let mut leading = first && newline;
        loop {
            let comment = rest.trim_start();
            let whitespace = &rest[..rest.len() - comment.len()];
            let breaks = whitespace.contains('\n');
            if comment.is_empty() {
                if breaks || newline && (!leading || first || last) {
                    out.push('\n');
                    out.push_str(next);
                } else if !space.is_empty() || !matches!(token, "" | "," | ";" | ".") {
                    out.push(' ');
                }
                break;
            }
            leading |= breaks;
            if !first && whitespace.bytes().filter(|&b| b == b'\n').count() > 1 {
                out.push('\n');
            }
            if leading {
                out.push('\n');
                out.push_str(if last { inner } else { next });
            } else if !first || !space.is_empty() {
                out.push(' ');
            }
            let len = comment_len(comment);
            out.push_str(&comment[..len]);
            rest = &comment[len..];
        }
    }
}

// The input is a token gap, so only whitespace and comments can occur.
// Keep nested block comments intact, including their internal whitespace.
fn comment_len(text: &str) -> usize {
    if text.starts_with("//") {
        return text.find('\n').unwrap_or(text.len());
    }
    let mut level = 1;
    let mut offset = 2;
    while offset < text.len() {
        match text.as_bytes().get(offset..offset + 2) {
            Some(b"/*") => level += 1,
            Some(b"*/") => {
                level -= 1;
                if level == 0 {
                    return offset + 2;
                }
            }
            _ => {
                offset += 1;
                continue;
            }
        }
        offset += 2;
    }
    text.len()
}
