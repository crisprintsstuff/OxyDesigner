// Report the editor's version, including any prerelease suffix.
fn main() {
    println!("cargo:rerun-if-changed=../../Cargo.toml");
    let version = include_str!("../../Cargo.toml")
        .lines()
        .find_map(|line| line.strip_prefix("version = \""))
        .and_then(|value| value.strip_suffix('"'))
        .expect("workspace package version");
    println!("cargo:rustc-env=OXYDESIGNER_VERSION={version}");
}
