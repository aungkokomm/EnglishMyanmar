use std::{env, fs, path::Path};

fn main() {
    // The same data and the same compression as the Windows build: src/words.rs
    // reads OUT_DIR/dictionary.bin, so both apps parse one dictionary.
    let data = "../../data/dictionary.txt";
    println!("cargo:rerun-if-changed={data}");

    let text = fs::read(data).expect("data/dictionary.txt: run python tools/build_data.py");
    let out = Path::new(&env::var("OUT_DIR").unwrap()).join("dictionary.bin");
    fs::write(out, miniz_oxide::deflate::compress_to_vec(&text, 10)).unwrap();
}
