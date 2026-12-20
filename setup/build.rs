use flate2::Compression;
use flate2::write::ZlibEncoder;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;

fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");

    let payload_src = Path::new(&manifest_dir).join("../target/release/dc-rust.exe");
    let loader_src = Path::new(&manifest_dir).join("../assets/WebView2Loader.dll");
    println!("cargo:rerun-if-changed={}", payload_src.display());
    println!("cargo:rerun-if-changed={}", loader_src.display());
    println!("cargo:rerun-if-changed=../assets/dc-rust.ico");
    println!("cargo:rerun-if-changed=../assets/app.manifest");

    let raw_exe = fs::read(&payload_src).unwrap_or_else(|e| {
        panic!(
            "Failed to read {}. Build dc-rust in release mode first (`cargo build --release`): {e}",
            payload_src.display()
        )
    });
    let raw_loader = fs::read(&loader_src)
        .unwrap_or_else(|e| panic!("Failed to read {}: {e}", loader_src.display()));

    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(&raw_exe)
        .expect("failed to compress dc-rust.exe");
    let compressed = encoder.finish().expect("failed to finalize zlib stream");

    let payload_out = Path::new(&out_dir).join("dc-rust.exe.zlib");
    fs::write(&payload_out, &compressed).expect("failed to write compressed payload");

    let mut loader_encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    loader_encoder
        .write_all(&raw_loader)
        .expect("failed to compress WebView2Loader.dll");
    let loader_compressed = loader_encoder
        .finish()
        .expect("failed to finalize WebView2Loader.dll zlib stream");

    let loader_out = Path::new(&out_dir).join("WebView2Loader.dll.zlib");
    fs::write(&loader_out, &loader_compressed).expect("failed to write compressed loader");

    let raw_kb = (raw_exe.len() + raw_loader.len()).div_ceil(1024);
    println!("cargo:rustc-env=DC_RUST_RAW_KB={raw_kb}");

    // Compile Windows icon, manifest, and VERSIONINFO into COFF resource
    let ico_path = Path::new(&manifest_dir)
        .join("../assets/dc-rust.ico")
        .canonicalize()
        .expect("assets/dc-rust.ico missing");
    let manifest_path = Path::new(&manifest_dir)
        .join("../assets/app.manifest")
        .canonicalize()
        .expect("assets/app.manifest missing");

    let ico_str = ico_path
        .to_string_lossy()
        .replace("\\\\?\\", "")
        .replace('\\', "/");
    let manifest_str = manifest_path
        .to_string_lossy()
        .replace("\\\\?\\", "")
        .replace('\\', "/");

    let rc_path = Path::new(&out_dir).join("setup.rc");
    let res_path = Path::new(&out_dir).join("setup.res");

    let rc_content = format!(
        r#"1 ICON "{ico_str}"
1 24 "{manifest_str}"
1 VERSIONINFO
FILEVERSION 1,0,0,0
PRODUCTVERSION 1,0,0,0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "DC Rust"
      VALUE "FileDescription", "DC Rust Setup Installer"
      VALUE "FileVersion", "1.0.0.0"
      VALUE "InternalName", "DCRustSetup"
      VALUE "OriginalFilename", "DCRustSetup.exe"
      VALUE "ProductName", "DC Rust"
      VALUE "ProductVersion", "1.0.0.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0409, 1200
  END
END
"#
    );

    fs::write(&rc_path, rc_content).expect("failed to write setup.rc");
    let status = Command::new("windres")
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&res_path)
        .status()
        .expect("failed to run windres");
    assert!(status.success(), "windres failed for setup");
    println!("cargo:rustc-link-arg={}", res_path.display());
}
