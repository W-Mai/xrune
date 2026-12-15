use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Edit only the byte ranges covered by actual braced ui! invocations.
/// Rust token spans account for quoted braces, raw strings and UTF-8.
pub fn format_ui_macros(source: &str) -> String {
    let Ok(tokens) = source.parse() else {
        return source.to_owned();
    };
    let mut edits = Source {
        text: source,
        output: String::with_capacity(source.len()),
        cursor: 0,
    };
    edits.visit(tokens);
    edits.output.push_str(&source[edits.cursor..]);
    edits.output
}

struct Source<'a> {
    text: &'a str,
    output: String,
    cursor: usize,
}

impl Source<'_> {
    fn visit(&mut self, tokens: TokenStream) {
        let mut tokens = tokens.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                TokenTree::Ident(name)
                    if name == "ui"
                        && matches!(tokens.peek(), Some(TokenTree::Punct(p)) if p.as_char() == '!') =>
                {
                    tokens.next();
                    if let Some(TokenTree::Group(group)) = tokens.peek()
                        && group.delimiter() == Delimiter::Brace
                        && self.replace(name.span().byte_range().start, group)
                    {
                        tokens.next();
                    }
                }
                TokenTree::Group(group) => self.visit(group.stream()),
                _ => {}
            }
        }
    }

    fn replace(&mut self, start: usize, group: &proc_macro2::Group) -> bool {
        let inner = group.span_open().byte_range().end..group.span_close().byte_range().start;
        let end = group.span_close().byte_range().end;
        // The DSL AST does not own trivia. Preserve a commented invocation
        // verbatim while still visiting complete calls nested inside it.
        let call = &self.text[start..end];
        if (call.contains("//") || call.contains("/*"))
            && (self.text[start..inner.start].contains('/')
                || has_comments(self.text, group.stream(), inner.clone()))
        {
            return false;
        }
        let line = self.text[..start].rsplit('\n').next().unwrap_or_default();
        let indent = &line[..line.len() - line.trim_start().len()];
        let Some(body) = crate::formatter::format_dsl(&self.text[inner], indent) else {
            return false;
        };
        self.output.push_str(&self.text[self.cursor..start]);
        self.output.push_str("ui! {\n");
        // A nested invocation now belongs to the formatted body. Its old
        // offsets must never be applied to the surrounding source again.
        if body.contains('!') {
            self.output.push_str(&format_ui_macros(&body));
        } else {
            self.output.push_str(&body);
        }
        self.output.push_str(indent);
        self.output.push('}');
        self.cursor = end;
        true
    }
}

fn has_comments(text: &str, tokens: TokenStream, range: std::ops::Range<usize>) -> bool {
    let mut offset = range.start;
    for token in tokens {
        let span = token.span().byte_range();
        // Rust expands doc comments into several tokens with the same span.
        if span.start < offset || span.end > range.end || text[offset..span.start].contains('/') {
            return true;
        }
        if let TokenTree::Group(group) = token {
            let inner = group.span_open().byte_range().end..group.span_close().byte_range().start;
            if has_comments(text, group.stream(), inner) {
                return true;
            }
        }
        offset = span.end;
    }
    text[offset..range.end].contains('/')
}

#[cfg(test)]
mod tests {
    use super::format_ui_macros;

    #[test]
    fn nested_and_adjacent_calls_are_formatted_once() {
        let src = r#"fn page() {
    ui!{PageView(page:1) on CreatePage(|ev| {ui!{Column(){Text("Hello")}}})}
    ui! {Button("Next")}
}"#;
        let first = format_ui_macros(src);
        assert_eq!(first.matches("ui! {").count(), 3, "{first}");
        assert!(first.contains("Column () {\n"), "{first}");
        assert!(first.contains("Text (\"Hello\")"), "{first}");
        assert!(first.contains("Button (\"Next\")"), "{first}");
        assert_eq!(first, format_ui_macros(&first));
    }

    #[test]
    fn syntax_boundaries_and_utf8_are_preserved() {
        let src = r##"// ui!{Ignore()}
const TITLE: &str = r#"ui!{raw()}"#;
fn 旅程() { other_ui!{Ignore()} /* ui!{Ignore()} */ let _ = ui ! {Text("}🌙{")}; }"##;
        let output = format_ui_macros(src);
        assert_eq!(
            output,
            src.replace("ui ! {Text(\"}🌙{\")}", "ui! {\n    Text (\"}🌙{\")\n}")
        );
        assert_eq!(output, format_ui_macros(&output));
    }

    #[test]
    fn comments_and_unfinished_input_survive() {
        for src in [
            "ui!{Row(){/* keep */Text(\"ok\")}}",
            "fn main(){ui!{View()",
            "ui!{View(){/// docs\nText(\"x\")}}",
            "ui!{Text(\"x\") // a note\n}",
        ] {
            assert_eq!(format_ui_macros(src), src);
        }
        let src = r#"ui!{Text("https://example.com")}"#;
        assert!(format_ui_macros(src).contains("Text (\"https://example.com\")"));
    }

    #[test]
    fn layout_selectors_round_trip_without_touching_slots() {
        let src = r#"ui!{Column(direction:@width { if width<300 { Column }else { Row } },padding:@height as h{h/4},gap:@id("header").width as w{w/8},width:@(width,id(card).height as card_height){width+card_height}){ @body }}"#;
        let out = format_ui_macros(src);
        for expected in [
            "direction: @width {",
            "padding: @height as h { h / 4 }",
            "gap: @id(\"header\").width as w { w / 8 }",
            "width: @(width, id(card).height as card_height) { width + card_height }",
            "\n        @body\n",
        ] {
            assert!(out.contains(expected), "missing {expected:?} in {out}");
        }
        assert_eq!(out, format_ui_macros(&out));
    }

    #[test]
    fn positional_paths_and_chained_events_remain_readable() {
        let src = "ui!{Icon(icons::PLAY,color:$theme.ink()) on Pressed {start();} on Released {stop();} on PressCancelled {cancel();}}";
        let out = format_ui_macros(src);
        assert!(
            out.contains("Icon (icons::PLAY, color: $theme.ink())"),
            "{out}"
        );
        assert!(out.contains("\n        on Released { stop(); }"), "{out}");
        assert_eq!(out, format_ui_macros(&out));
    }
}
