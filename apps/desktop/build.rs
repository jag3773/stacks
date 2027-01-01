fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=packaging/windows");
    #[cfg(windows)]
    embed_resource::compile("packaging/windows/stacks.rc", embed_resource::NONE).manifest_optional().unwrap();
}
