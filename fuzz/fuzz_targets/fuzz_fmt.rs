#![no_main]

// Property: the formatter is panic-clean and idempotent over arbitrary
// bytes. Anything that parses formats; the formatted output itself must
// parse; and formatting the re-parse is a fixed point —
// format(format(x)) == format(x). The fixed point is the cheap
// AST-preservation stand-in (format is a pure function of the AST, so
// equality pins the re-parsed tree to the original modulo the
// formatter's own canonical spellings); the nextest-runnable mirror in
// crates/ds-fmt/tests/fuzz_fmt.rs additionally probes the AST shape and
// the comment and blank-line budgets through the ds-fmt suite's shared
// gates. A panic, debug-assert trip, hang, or unparseable output is a
// formatter bug.
use ds_diag::Files;
use ds_fmt::format_source;
use ds_parse::parse;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let source = String::from_utf8_lossy(data);
    let mut files = Files::new();
    let file = files.add_source("fuzz.ds", &source);
    let ast = match parse(&files, file) {
        Ok(ast) => ast,
        Err(diags) => {
            for diag in &diags {
                std::hint::black_box(diag.labels.len());
            }
            return;
        },
    };
    let once = format_source(&files, file, &ast);
    let mut re_files = Files::new();
    let re_file = re_files.add_source("fuzz.ds", &once);
    let re_ast = parse(&re_files, re_file).unwrap_or_else(|diags| {
        let message = diags
            .first()
            .map_or(String::new(), |diag| diag.message.clone());
        panic!("formatted output does not parse: {message}\n--- output:\n{once}")
    });
    let twice = format_source(&re_files, re_file, &re_ast);
    assert_eq!(
        once, twice,
        "not idempotent\n--- once:\n{once}\n--- twice:\n{twice}"
    );
    std::hint::black_box((once.len(), twice.len()));
});
