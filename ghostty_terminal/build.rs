//! Links the libghostty-vt that `script/build-library` built.

fn main() {
    println!("cargo::rerun-if-env-changed=LIBGHOSTTY_VT_DIRECTORY");
    let prefix = std::env::var("LIBGHOSTTY_VT_DIRECTORY")
        .expect("set LIBGHOSTTY_VT_DIRECTORY to a prefix written by script/build-library");
    println!("cargo::rerun-if-changed={prefix}/lib/libghostty-vt.a");
    println!("cargo::rustc-link-search=native={prefix}/lib");
    println!("cargo::rustc-link-lib=static:-bundle=ghostty-vt");
}
