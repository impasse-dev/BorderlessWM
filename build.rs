fn main() {
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let numbers = version.replace('.', ",");
    let words = [format!("VERSION={version}"), format!("NUMBERS={numbers},0")];
    embed_resource::compile("resources.rc", words)
        .manifest_optional()
        .unwrap();
}
