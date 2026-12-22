use molecule_codegen::{Compiler, Language};
use std::{env, fs, path::PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let rust_dir = out_dir.join("rust");
    let lazy_dir = out_dir.join("lazy_reader");
    fs::create_dir_all(&rust_dir).unwrap();
    fs::create_dir_all(&lazy_dir).unwrap();

    let sample_schema = manifest_dir.join("schemas/ckb_sample.mol");
    let sample_v2_schema = manifest_dir.join("schemas/ckb_sample_v2.mol");

    for (schema, lang, dir) in [
        (&sample_schema, Language::Rust, &rust_dir),
        (&sample_schema, Language::RustLazyReader, &lazy_dir),
        (&sample_v2_schema, Language::Rust, &rust_dir),
    ] {
        Compiler::new()
            .input_schema_file(schema)
            .generate_code(lang)
            .output_dir(dir)
            .run()
            .unwrap_or_else(|err| {
                panic!(
                    "failed to compile schema {} for {lang:?}: {err}",
                    schema.display()
                )
            });
    }

    println!("cargo:rerun-if-changed={}", sample_schema.display());
    println!("cargo:rerun-if-changed={}", sample_v2_schema.display());
}
