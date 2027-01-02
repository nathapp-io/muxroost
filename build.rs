use std::env;

fn main() {
    println!("cargo:rerun-if-changed=native");
    let mut build = cc::Build::new();
    build.flag_if_supported("-Wno-unused-parameter");
    match env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "linux" => {
            let libs = ["gtk+-3.0", "x11"];
            for lib in libs {
                build.includes(
                    pkg_config::Config::new()
                        .cargo_metadata(false)
                        .probe(lib)
                        .expect("Install libgtk-3-dev and libx11-dev")
                        .include_paths,
                );
            }
            // Link consumers before their providers for linkers using --as-needed.
            build.file("native/linux.c").compile("muxdesktop");
            for lib in libs {
                pkg_config::probe_library(lib).unwrap();
            }
            println!("cargo:rustc-link-lib=dl");
        }
        "macos" => {
            for framework in ["AppKit", "Carbon", "UserNotifications"] {
                println!("cargo:rustc-link-lib=framework={framework}");
            }
            build
                .flag("-fblocks")
                .flag("-fobjc-arc")
                .file("native/macos.m")
                .compile("muxdesktop");
        }
        _ => panic!("MuxRoost supports Linux and macOS"),
    }
}
