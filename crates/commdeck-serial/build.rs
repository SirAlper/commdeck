//! Compiles the committed ferrobridge shim, the facade and the vendored wjwwood/serial sources
//! (feature `fb`). Needs a C++17 compiler; libclang is not needed (the bridge is committed, ADR-0003).

fn main() {
    #[cfg(feature = "fb")]
    fb::build();
}

#[cfg(feature = "fb")]
mod fb {
    use std::env;

    pub fn build() {
        let serial = "vendor/serial";
        let mut build = ferrobridge_build::Build::new();
        build
            .committed("src/generated")
            // `committed` does not add its own directory to the include path (FB-021).
            .include_dir("src/generated")
            .include_dir(format!("{serial}/include"))
            .include_dir("cpp")
            .file(format!("{serial}/src/serial.cc"))
            .file(format!("{serial}/src/impl/unix.cc"))
            .file("cpp/serial_ext.cc");

        // The build script runs on the host: ask Cargo for the target OS.
        match env::var("CARGO_CFG_TARGET_OS").as_deref() {
            Ok("macos") => {
                build.file(format!("{serial}/src/impl/list_ports/list_ports_osx.cc"));
                // Vendored code is never edited (ADR-0005): `list_ports_osx.cc:220` calls `IOMasterPort`,
                // deprecated since macOS 12 (M0 T0.4). Silence it instead of warning on every build.
                build.flag("-Wno-deprecated-declarations");
                // FB-014: ferrobridge-build has no way to link a system library or framework.
                println!("cargo:rustc-link-lib=framework=IOKit");
                println!("cargo:rustc-link-lib=framework=CoreFoundation");
            }
            Ok("linux") => {
                build.file(format!("{serial}/src/impl/list_ports/list_ports_linux.cc"));
            }
            other => {
                panic!("commdeck-serial: the `fb` backend supports macOS and Linux, not {other:?}")
            }
        }

        for dir in ["cpp", "src/generated", serial] {
            println!("cargo:rerun-if-changed={dir}");
        }
        if let Err(error) = build.compile("commdeck_serial") {
            panic!("commdeck-serial: building the C++ side failed: {error}");
        }
    }
}
