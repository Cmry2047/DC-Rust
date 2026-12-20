use std::path::Path;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/dc-rust.ico");
    println!("cargo:rerun-if-changed=assets/app.manifest");

    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set");

    let ico_path = Path::new(&manifest_dir)
        .join("assets/dc-rust.ico")
        .canonicalize()
        .expect("assets/dc-rust.ico missing");
    let manifest_path = Path::new(&manifest_dir)
        .join("assets/app.manifest")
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

    let rc_path = Path::new(&out_dir).join("dc_rust.rc");
    let res_path = Path::new(&out_dir).join("dc_rust.res");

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
      VALUE "FileDescription", "DC Rust - Ultra-lightweight Discord Desktop Client"
      VALUE "FileVersion", "1.0.0.0"
      VALUE "InternalName", "dc-rust"
      VALUE "OriginalFilename", "dc-rust.exe"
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

    std::fs::write(&rc_path, rc_content).expect("failed to write resource script");

    let status = Command::new("windres")
        .arg(&rc_path)
        .arg("-O")
        .arg("coff")
        .arg("-o")
        .arg(&res_path)
        .status()
        .expect("failed to invoke windres");

    assert!(status.success(), "windres exited with error");
    println!("cargo:rustc-link-arg={}", res_path.display());
}
