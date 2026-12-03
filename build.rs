fn main() {
    println!("cargo:rerun-if-changed=snip.rc");
    println!("cargo:rerun-if-changed=snip.ico");
    embed_resource::compile("snip.rc", embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
