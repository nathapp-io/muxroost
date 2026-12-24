use std::env;

fn main() {
    println!("cargo:rerun-if-changed=native");
    let mut build = cc::Build::new();
    build.flag_if_supported("-Wno-unused-parameter");
    match env::var("CARGO_CFG_TARGET_OS").unwrap().as_str() {
        "linux" => {
            for lib in ["gtk+-3.0", "x11"] {
                build.includes(
                    pkg_config::probe_library(lib)
                        .expect("Install libgtk-3-dev and libx11-dev")
                        .include_paths,
                );
            }
            build.file("native/linux.c");
            println!("cargo:rustc-link-lib=dl");
        }
        "macos" => {
            for framework in ["AppKit", "Carbon", "UserNotifications"] {
                println!("cargo:rustc-link-lib=framework={framework}");
            }
            build
                .flag("-fblocks")
                .flag("-fobjc-arc")
                .file("native/macos.m");
        }
        _ => panic!("MuxRoost supports Linux and macOS"),
    }
    build.compile("muxdesktop");
}
