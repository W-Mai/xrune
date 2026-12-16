//! Format braced `ui!` invocations in a Rust source file.
//!
//! ```
//! let code = "fn panel() { ui!{View(width:16)} }";
//! let formatted = xrune_fmt::format_ui_macros(code);
//! assert_eq!(formatted, "fn panel() { ui! {\n    View (width: 16)\n} }");
//! ```

mod comments;
mod formatter;
mod source;

pub use source::format_ui_macros;
