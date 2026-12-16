use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Edit only the byte ranges covered by actual braced ui! invocations.
///
/// Line and block comments keep their position between neighboring tokens.
/// The rest of the file is preserved. Invalid token streams are returned
/// unchanged. Invocations with multiline literals or unrecognized
/// syntax are left intact, but complete invocations inside them can be formatted.
pub fn format_ui_macros(source: &str) -> String {
    let Ok(tokens) = source.parse() else {
        return source.to_owned();
    };
    let mut edits = Source {
        text: source,
        output: String::with_capacity(source.len()),
        cursor: 0,
        crlf: source
            .split_once('\n')
            .is_some_and(|(line, _)| line.ends_with('\r')),
    };
    edits.visit(tokens);
    edits.output.push_str(&source[edits.cursor..]);
    edits.output
}

struct Source<'a> {
    text: &'a str,
    output: String,
    cursor: usize,
    crlf: bool,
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
        let input = &self.text[inner];
        if input.contains('\n') && has_multiline_literal(self.text, group.stream()) {
            return false;
        }
        let line = self.text[..start].rsplit('\n').next().unwrap_or_default();
        let indent = &line[..line.len() - line.trim_start().len()];
        let Some(body) = crate::formatter::format_dsl(input, indent) else {
            return false;
        };
        // A nested invocation now belongs to the formatted body. Its old
        // offsets must never be applied to the surrounding source again.
        let body = if body.contains('!') {
            format_ui_macros(&body)
        } else {
            body
        };
        let header = &self.text[start..group.span_open().byte_range().start];
        let mark = self.output.len();
        self.output.push_str(&self.text[self.cursor..start]);
        self.output
            .push_str(if header.contains('/') { header } else { "ui! " });
        if input.contains("//") || input.contains("/*") {
            let formatted = format!("{{\n{body}{indent}}}");
            let Some(group) = crate::comments::restore(self.text, group, &formatted, indent) else {
                self.output.truncate(mark);
                return false;
            };
            if self.crlf {
                self.output
                    .push_str(&group.replace("\r\n", "\n").replace('\n', "\r\n"));
            } else {
                self.output.push_str(&group);
            }
        } else {
            if self.crlf {
                self.output.push_str("{\r\n");
                self.output.push_str(&body.replace('\n', "\r\n"));
            } else {
                self.output.push_str("{\n");
                self.output.push_str(&body);
            }
            self.output.push_str(indent);
            self.output.push('}');
        }
        self.cursor = end;
        true
    }
}

fn has_multiline_literal(text: &str, tokens: TokenStream) -> bool {
    tokens.into_iter().any(|token| match token {
        TokenTree::Literal(lit) => text[lit.span().byte_range()].contains('\n'),
        TokenTree::Group(group) => has_multiline_literal(text, group.stream()),
        _ => false,
    })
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
    fn unfinished_input_and_doc_comments_survive() {
        for src in ["fn main(){ui!{View()", "ui!{View(){/// docs\nText(\"x\")}}"] {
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

    #[test]
    fn typed_patterns_read_like_rust() {
        let src = "ui!{match page { Page::Session(row) => {Text(row)} Page::Run | Page::Tune => { View() } }}";
        let out = format_ui_macros(src);
        assert!(out.contains("Page::Session(row) =>"), "{out}");
        assert!(out.contains("Page::Run | Page::Tune =>"), "{out}");
        assert_eq!(out, format_ui_macros(&out));
    }

    #[test]
    fn file_conventions_and_literal_contents_survive() {
        let src = "\u{feff}fn pane() {\r\n    ui!{Text(\"🦀\")}\r\n}\r\n";
        let out = format_ui_macros(src);
        assert_eq!(
            out,
            src.replace(
                "ui!{Text(\"🦀\")}",
                "ui! {\r\n        Text (\"🦀\")\r\n    }"
            )
        );
        let src = "ui!{Column(){ Text(r#\"line one\n  line two\"#) }}";
        assert!(format_ui_macros(src).contains("line one\n  line two"));
    }
}
