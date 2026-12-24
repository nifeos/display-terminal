//! Links the libghostty-vt that `script/build-library` built.

fn main() {
    println!("cargo::rerun-if-env-changed=LIBGHOSTTY_VT_DIR");
    let prefix = std::env::var("LIBGHOSTTY_VT_DIR")
        .expect("set LIBGHOSTTY_VT_DIR to a prefix written by script/build-library");
    println!("cargo::rerun-if-changed={prefix}/lib/libghostty-vt.a");
    println!("cargo::rustc-link-search=native={prefix}/lib");
    println!("cargo::rustc-link-lib=static:-bundle=ghostty-vt");
}
