//! Static link of `libpostal.a`. `LIBPOSTAL_DIR` holds `lib/libpostal.a` (default: `/usr/local`).
//! Without the file, the crate builds with stubs and `setup` gives an error.
fn main() {
    println!("cargo:rerun-if-env-changed=LIBPOSTAL_DIR");
    println!("cargo::rustc-check-cfg=cfg(postal_absent)");
    let dir = std::env::var("LIBPOSTAL_DIR").unwrap_or_else(|_| "/usr/local".into());
    if !std::path::Path::new(&format!("{dir}/lib/libpostal.a")).exists() {
        println!("cargo:warning=no {dir}/lib/libpostal.a: libpostal is absent from this build");
        println!("cargo:rustc-cfg=postal_absent");
        return;
    }
    println!("cargo:rustc-link-search=native={dir}/lib");
    println!("cargo:rustc-link-lib=static=postal");
    println!("cargo:rustc-link-lib=m");
}
