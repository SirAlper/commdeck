//! Compiles the vendored Eclipse Paho MQTT C library (its asynchronous client, without TLS) with
//! `cc`, then Paho MQTT C++, the facade and the committed ferrobridge shim with ferrobridge-build.
//! Needs C and C++17 compilers; no CMake and no libclang (the bridge is committed, ADR-0003).

use std::path::{Path, PathBuf};
use std::{env, fs};

const PAHO_CPP: &str = "vendor/paho.mqtt.cpp";
const PAHO_C: &str = "vendor/paho.mqtt.cpp/externals/paho.mqtt.c";

/// Paho C's `common_src` (src/CMakeLists.txt:26-57, without `PAHO_HIGH_PERFORMANCE`) and the two
/// files of the asynchronous library (`paho-mqtt3a`, src/CMakeLists.txt:166-175).
const PAHO_C_SOURCES: &[&str] = &[
    "MQTTTime.c",
    "MQTTProtocolClient.c",
    "Clients.c",
    "utf-8.c",
    "MQTTPacket.c",
    "MQTTPacketOut.c",
    "Messages.c",
    "Tree.c",
    "Socket.c",
    "Log.c",
    "MQTTPersistence.c",
    "Thread.c",
    "MQTTProtocolOut.c",
    "MQTTPersistenceDefault.c",
    "SocketBuffer.c",
    "LinkedList.c",
    "MQTTProperties.c",
    "MQTTReasonCodes.c",
    "Base64.c",
    "SHA1.c",
    "WebSocket.c",
    "Proxy.c",
    "StackTrace.c",
    "Heap.c",
    "MQTTAsync.c",
    "MQTTAsyncUtils.c",
];

/// Paho C++'s library sources (src/CMakeLists.txt:35-52).
const PAHO_CPP_SOURCES: &[&str] = &[
    "async_client.cpp",
    "client.cpp",
    "connect_options.cpp",
    "create_options.cpp",
    "disconnect_options.cpp",
    "iclient_persistence.cpp",
    "message.cpp",
    "properties.cpp",
    "reason_code.cpp",
    "response_options.cpp",
    "server_response.cpp",
    "ssl_options.cpp",
    "string_collection.cpp",
    "token.cpp",
    "topic.cpp",
    "will_options.cpp",
];

fn main() {
    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "macos" && target_os != "linux" {
        panic!("commdeck-mqtt supports macOS and Linux, not {target_os:?}");
    }
    let out_dir = match env::var_os("OUT_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => panic!("commdeck-mqtt: Cargo did not set OUT_DIR"),
    };
    let generated_include = out_dir.join("paho-include");
    write_version_info(&generated_include);

    build_paho_c(&generated_include, &target_os);
    build_paho_cpp_and_facade(&generated_include);

    for path in ["cpp", "src/generated", PAHO_CPP] {
        println!("cargo:rerun-if-changed={path}");
    }
}

/// CMake writes `VersionInfo.h` from `VersionInfo.h.in` (src/CMakeLists.txt:20-23); the version is
/// in the files `version.major`, `version.minor` and `version.patch` at the library's root.
fn write_version_info(dir: &Path) {
    let part = |name: &str| -> String {
        match fs::read_to_string(format!("{PAHO_C}/version.{name}")) {
            Ok(text) => text.trim().to_owned(),
            Err(error) => panic!(
                "commdeck-mqtt: cannot read {PAHO_C}/version.{name} ({error}); \
                 run `git submodule update --init --recursive`"
            ),
        }
    };
    let (major, minor, patch) = (part("major"), part("minor"), part("patch"));
    let version = format!("{major}.{minor}.{patch}");
    let template = match fs::read_to_string(format!("{PAHO_C}/src/VersionInfo.h.in")) {
        Ok(text) => text,
        Err(error) => panic!("commdeck-mqtt: cannot read VersionInfo.h.in: {error}"),
    };
    let header = template
        .replace("@BUILD_TIMESTAMP@", "commdeck")
        .replace("@PROJECT_VERSION@", &version)
        .replace("@PROJECT_VERSION_MAJOR@", &major)
        .replace("@PROJECT_VERSION_MINOR@", &minor)
        .replace("@PROJECT_VERSION_PATCH@", &patch);
    if let Err(error) =
        fs::create_dir_all(dir).and_then(|()| fs::write(dir.join("VersionInfo.h"), header))
    {
        panic!("commdeck-mqtt: cannot write VersionInfo.h: {error}");
    }
}

/// FB-023: ferrobridge-build compiles every file as C++ (through `cxx_build`), so the C library
/// gets its own `cc` build.
fn build_paho_c(generated_include: &Path, target_os: &str) {
    let mut build = cc::Build::new();
    build
        .include(format!("{PAHO_C}/src"))
        .include(generated_include)
        .define("PAHO_MQTT_STATIC", "1")
        // Vendored code is never edited (ADR-0005), and its warnings are not CommDeck's to fix.
        .warnings(false);
    if target_os == "linux" {
        // As Paho's CMake build does on Linux (src/CMakeLists.txt:76).
        build.define("_GNU_SOURCE", None);
    }
    for file in PAHO_C_SOURCES {
        build.file(format!("{PAHO_C}/src/{file}"));
    }
    build.compile("paho_mqtt3a");
    if target_os == "linux" {
        // Paho C uses POSIX threads (src/CMakeLists.txt:66).
        println!("cargo:rustc-link-lib=pthread");
    }
}

fn build_paho_cpp_and_facade(generated_include: &Path) {
    let mut build = ferrobridge_build::Build::new();
    build
        .committed("src/generated")
        // `committed` does not add its own directory to the include path (FB-021).
        .include_dir("src/generated")
        .include_dir("cpp")
        .include_dir(format!("{PAHO_CPP}/include"))
        .include_dir(format!("{PAHO_C}/src"))
        .include_dir(generated_include)
        .define("PAHO_MQTT_STATIC", Some("1"))
        .file("cpp/mqtt_session.cc");
    for file in PAHO_CPP_SOURCES {
        build.file(format!("{PAHO_CPP}/src/{file}"));
    }
    if let Err(error) = build.compile("commdeck_mqtt") {
        panic!("commdeck-mqtt: building the C++ side failed: {error}");
    }
}
