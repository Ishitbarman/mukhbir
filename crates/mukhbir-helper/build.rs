//! Windows must load this program's libraries from its own System32 folder only. It would
//! otherwise also look in folders that any program can write to, and run what it finds as admin.

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo::rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    }
}
