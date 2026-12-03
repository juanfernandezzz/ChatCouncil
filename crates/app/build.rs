//! PART-044 (C6): el ícono del .exe. link.exe toma el .res directo (marca\generar.ps1), sin dependencia nueva.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../marca/windows/chatcouncil.res");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let raiz = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
        println!("cargo:rustc-link-arg-bins={raiz}/../../marca/windows/chatcouncil.res");
    }
}
