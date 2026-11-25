//! The real default model (if cached by `cargo xtask fetch-models`) parses,
//! and has what the engine needs.

use nexos_gguf::{Gguf, TensorType, Value};

fn model() -> Option<Vec<u8>> {
    let home = std::env::var("HOME").ok()?;
    let p = format!("{home}/.cache/nexos/models/SmolLM2-135M-Instruct-Q8_0.gguf");
    match std::fs::read(&p) {
        Ok(b) => Some(b),
        Err(_) => {
            eprintln!("skipped: {p} not cached (cargo xtask fetch-models)");
            None
        }
    }
}

#[test]
fn default_model_parses() {
    let Some(b) = model() else { return };
    let g = Gguf::parse(&b).unwrap();
    assert_eq!(g.str("general.architecture"), Some("llama"));
    for (k, v) in g.metadata() {
        match v {
            Value::Array(a) => eprintln!("{k}: array[{}]", a.len()),
            Value::Str(s) if s.len() > 200 => eprintln!("{k}: {} bytes of text", s.len()),
            v => eprintln!("{k}: {v:?}"),
        }
    }
    let mut kinds = std::collections::BTreeMap::new();
    for t in g.tensors() {
        *kinds.entry(t.ty.name()).or_insert(0) += 1;
    }
    eprintln!("tensors: {} {kinds:?}", g.tensors().len());
    for t in g.tensors().iter().take(12) {
        eprintln!("  {} {:?} {:?}", t.name, &t.dims[..t.n_dims], t.ty);
    }
    assert!(
        g.tensors()
            .iter()
            .all(|t| matches!(t.ty, TensorType::F32 | TensorType::Q8_0 | TensorType::F16))
    );
    assert_eq!(g.array("tokenizer.ggml.tokens").unwrap().len(), 49152);
}
