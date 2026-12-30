//! Gives the program on Windows its icon, and what Windows says of it.

fn main() {
    println!("cargo:rerun-if-changed=iceoff.rc");
    println!("cargo:rerun-if-changed=../../assets/logo/iceoff.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.split(['.', '-', '+']).filter_map(|p| p.parse::<u16>().ok()).chain(std::iter::repeat(0)).take(4);
    let numbers = numbers.map(|n| n.to_string()).collect::<Vec<_>>().join(",");
    let given = [format!("ICEOFF_NUMBERS={numbers}"), format!("ICEOFF_VERSION=\"{version}\"")];
    embed_resource::compile("iceoff.rc", given).manifest_optional().expect("the icon could not be put into the program");
}
