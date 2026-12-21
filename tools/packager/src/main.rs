use std::{env::args_os, process::exit};

mod deb;

fn main() {
    let args = args_os();

    if args.len() == 2
        && args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--prepare-deb-dependencies"))
    {
        if let Err(error) = deb::prepare() {
            eprintln!("Could not determine Debian dependencies: {error}");
            exit(1);
        }
        return;
    }

    if args.len() != 1 {
        eprintln!("This command must be run as `cargo run --bin packager`");
        exit(1);
    }
    let desktop: toml::Table = toml::from_str(include_str!("../../../crates/desktop/Cargo.toml"))
        .expect("parse desktop manifest");
    let mut config: toml::Table = toml::from_str(include_str!("../../../Packager.toml"))
        .expect("parse package configuration");
    config.insert("version".into(), desktop["package"]["version"].clone());
    let json = serde_json::to_string(&config).expect("serialize package configuration");
    cargo_packager::cli::run(["--config", &json], None)
}
