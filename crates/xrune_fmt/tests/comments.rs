use xrune_fmt::format_ui_macros;

fn check(input: &str, expected: &str) {
    let formatted = format_ui_macros(input);
    assert_eq!(formatted, expected);
    assert_eq!(format_ui_macros(&formatted), formatted, "second pass");
}

#[test]
fn keeps_leading_trailing_and_disabled_children_with_their_siblings() {
    check(
        r#"ui!{Column(){// 卡片标题
Text("A") // 第一项
// Text("disabled")
// 下一项
Text("B") /* 说明 */}}"#,
        r#"ui! {
    Column () {
        // 卡片标题
        Text ("A") // 第一项
        // Text("disabled")
        // 下一项
        Text ("B") /* 说明 */
    }
}"#,
    );
}

#[test]
fn keeps_comments_on_attributes_and_inside_bindings() {
    check(
        r#"ui!{Row(width:@width {width/2}, // 半宽
/* gutter */ gap:4, height: @height as h{// safe area
h-4})}"#,
        r#"ui! {
    Row (
        width: @width { width / 2 }, // 半宽
        /* gutter */ gap: 4,
        height: @height as h {
            // safe area
            h - 4
        }
    )
}"#,
    );
}

#[test]
fn keeps_empty_bodies_and_does_not_lose_the_next_call() {
    check(
        "ui!{Column{// Text(\"hidden\")\n}}\nui!{Row(){/* keep */Text(\"ok\")}}",
        "ui! {\n    Column () {\n        // Text(\"hidden\")\n    }\n}\nui! {\n    Row () {\n        /* keep */\n        Text (\"ok\")\n    }\n}",
    );
}

#[test]
fn handles_rust_blocks_nested_macros_and_comment_like_literals() {
    let input = r#"ui!{View() on Tap {// update
let n=1/* keep /* inside */ here */+2; // sum
ui!{Text("https://example.org") // label
};}}"#;
    let out = format_ui_macros(input);
    assert!(out.contains("View () on Tap {\n        // update\n        let n = 1 /* keep /* inside */ here */ + 2; // sum"), "{out}");
    assert!(
        out.contains("ui! {\n            Text (\"https://example.org\") // label\n        }"),
        "{out}"
    );
    assert_eq!(out, format_ui_macros(&out));
}

#[test]
fn preserves_file_and_line_boundaries() {
    check(
        "fn a() {\r\n    ui! /* here */ {Text(\"🌙\") // 行尾\r\n}\r\n}",
        "fn a() {\r\n    ui! /* here */ {\r\n        Text (\"🌙\") // 行尾\r\n    }\r\n}",
    );
}

#[test]
fn notes_on_elided_delimiters_and_identical_children_keep_their_order() {
    check(
        r#"ui!{Row{
Text("ok" /* value */,) // first
{}
Text("ok") // second
}}"#,
        r#"ui! {
    Row () {
        Text ("ok" /* value */) // first
        Text ("ok") // second
    }
}"#,
    );
}

#[test]
fn whitespace_changes_cannot_comment_out_a_token() {
    use proc_macro2::{TokenStream, TokenTree};

    fn boundaries(stream: TokenStream, offsets: &mut Vec<usize>) {
        for token in stream {
            offsets.push(token.span().byte_range().start);
            if let TokenTree::Group(group) = token {
                boundaries(group.stream(), offsets);
                offsets.push(group.span_close().byte_range().start);
            }
        }
    }

    let source =
        r#"ui!{Column(width:@width {width/2},gap:4){View() on Tap {refresh();} Text("🌙")}}"#;
    let canonical = format_ui_macros(source)
        .parse::<TokenStream>()
        .unwrap()
        .to_string();
    let mut offsets = vec![];
    boundaries(source.parse().unwrap(), &mut offsets);
    for offset in offsets {
        for note in [" // memo\n", "\n// memo\n", " /* memo */ "] {
            let mut src = source.to_owned();
            src.insert_str(offset, note);
            let result = format_ui_macros(&src);
            assert_ne!(result, src);
            assert_eq!(result.matches("memo").count(), 1, "{result}");
            assert_eq!(
                result.parse::<TokenStream>().unwrap().to_string(),
                canonical,
                "{result}"
            );
            assert_eq!(format_ui_macros(&result), result);
        }
    }
}
