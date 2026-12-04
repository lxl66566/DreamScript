//! The compile-facing verbs' shared reporting surface: one
//! `--error-format` flag, one diagnostic writer over the two renderers,
//! and the refusal envelope every non-diagnostic failure prints. `ds
//! test` and `ds repl` own their rendering and flatten no flag.

use std::fmt::{self, Write as _};

use anyhow::Error;
use clap::{Args, ValueEnum};
use ds_diag::{Diagnostic, Files, render};

/// The reporting flags the compile-facing verbs share
/// (`#[command(flatten)]`).
#[derive(Debug, Args)]
pub(crate) struct CompileArgs {
    /// How diagnostics and refusals render
    #[arg(long, value_enum, default_value = "human")]
    pub(crate) error_format: ErrorFormat,
}

/// The rendering both sinks honour.
#[derive(Clone, Copy, Debug, ValueEnum)]
pub(crate) enum ErrorFormat {
    /// Plain text with source excerpts (the ds-diag human renderer)
    Human,
    /// One JSON object per line (the ds-diag json renderer)
    Json,
}

/// One diagnostic in the selected rendering: the human rendering already
/// ends with a newline, the JSON object gets one so a stream stays one
/// object per line.
pub(crate) fn diagnostic_string(
    format: ErrorFormat,
    diagnostic: &Diagnostic,
    files: &Files,
) -> String {
    match format {
        ErrorFormat::Human => render::human(diagnostic, files),
        ErrorFormat::Json => format!("{}\n", render::to_json(diagnostic, files)),
    }
}

/// Prints one diagnostic to stderr.
pub(crate) fn emit_diagnostic(format: ErrorFormat, diagnostic: &Diagnostic, files: &Files) {
    eprint!("{}", diagnostic_string(format, diagnostic, files));
}

/// Prints every diagnostic to stderr in report order.
pub(crate) fn emit_diagnostics(format: ErrorFormat, diagnostics: &[Diagnostic], files: &Files) {
    for diagnostic in diagnostics {
        emit_diagnostic(format, diagnostic, files);
    }
}

/// Prints one non-diagnostic refusal. Human mode prints the error chain
/// as one line; JSON mode prints one `{"kind":"refusal","message":...}`
/// object. An error already carrying rendered diagnostics prints that
/// text alone.
pub(crate) fn refusal(format: Option<ErrorFormat>, error: &Error) {
    if let Some(rendered) = error.downcast_ref::<RenderedRefusal>() {
        eprint!("{}", rendered.text());
        return;
    }
    match format {
        Some(ErrorFormat::Json) => eprintln!("{}", refusal_envelope(&format!("{error:#}"))),
        _ => eprintln!("{error:#}"),
    }
}

/// A refusal whose diagnostics are already rendered for the selected
/// format: the caller prints its text verbatim, never through another
/// envelope.
#[derive(Debug)]
pub(crate) struct RenderedRefusal {
    text: String,
}

impl RenderedRefusal {
    pub(crate) fn new(text: String) -> Self {
        Self { text }
    }

    fn text(&self) -> &str {
        &self.text
    }
}

impl fmt::Display for RenderedRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for RenderedRefusal {}

/// The one JSON refusal object: `kind` names the event family and
/// `message` carries the error chain.
fn refusal_envelope(message: &str) -> String {
    format!(r#"{{"kind":"refusal","message":{}}}"#, json_string(message))
}

/// One JSON string literal: quotes, backslashes, and the control
/// characters an OS error message may carry escaped, everything else
/// verbatim.
fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch < ' ' => {
                write!(out, "\\u{:04x}", u32::from(ch))
                    .expect("formatting into a String cannot fail");
            },
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}
