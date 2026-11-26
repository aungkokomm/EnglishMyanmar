use std::{env, fs, path::Path};

fn main() {
    // tools/build_data.py writes this from MyOrdbok, AKK, Ornagai and WordNet.
    let data = "data/dictionary.txt";
    println!("cargo:rerun-if-changed={data}");
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.ico");
    println!("cargo:rerun-if-changed=app.manifest");

    let text = fs::read(data).expect("data/dictionary.txt: run python tools/build_data.py");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("dictionary.bin");
    fs::write(out, miniz_oxide::deflate::compress_to_vec(&text, 10)).unwrap();

    // The manifest goes into every binary, tests included, so test snapshots
    // draw with the same common controls and DPI awareness as the app.
    let manifest = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("app.manifest");
    println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());

    embed_resource::compile("app.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
