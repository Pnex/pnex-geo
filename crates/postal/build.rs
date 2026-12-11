//! Static link of `libpostal.a`. `LIBPOSTAL_DIR` holds `lib/libpostal.a` (default: `/usr/local`).
fn main() {
    println!("cargo:rerun-if-env-changed=LIBPOSTAL_DIR");
    let dir = std::env::var("LIBPOSTAL_DIR").unwrap_or_else(|_| "/usr/local".into());
    println!("cargo:rustc-link-search=native={dir}/lib");
    println!("cargo:rustc-link-lib=static=postal");
    println!("cargo:rustc-link-lib=m");
}
