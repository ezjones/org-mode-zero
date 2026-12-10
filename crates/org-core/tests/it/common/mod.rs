#![allow(dead_code)]
use org_core::*;

pub fn run(t: &str, f: impl Fn(&Document) -> Result<OpResult, OpError>) -> String {
    let d = Document::parse(t.to_string(), &Defaults::default());
    let r = f(&d).expect("op failed");
    apply_splices(t, &r.splices)
}

pub fn err(t: &str, f: impl Fn(&Document) -> Result<OpResult, OpError>) -> OpError {
    let d = Document::parse(t.to_string(), &Defaults::default());
    f(&d).expect_err("op unexpectedly succeeded")
}

pub fn run_caret(t: &str, f: impl Fn(&Document) -> Result<OpResult, OpError>) -> (String, usize) {
    let d = Document::parse(t.to_string(), &Defaults::default());
    let r = f(&d).expect("op failed");
    (apply_splices(t, &r.splices), r.caret)
}
