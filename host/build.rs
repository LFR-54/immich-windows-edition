//! Compile les ressources Windows : icônes, manifeste et informations de version.

use std::path::Path;
use std::process::Command;
use std::{env, fs};

fn main() {
  println!("cargo:rerun-if-changed=assets");
  let version = env::var("CARGO_PKG_VERSION").unwrap();
  let numbers = version.replace('.', ",");
  let assets = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets").to_string_lossy().replace('\\', "/");
  let output = env::var("OUT_DIR").unwrap();
  let script = format!(
    r#"#pragma code_page(65001)
1 ICON "{assets}/app.ico"
2 ICON "{assets}/running.ico"
3 ICON "{assets}/stopped.ico"
4 ICON "{assets}/paused.ico"
5 ICON "{assets}/failed.ico"
1 24 "{assets}/app.manifest"
1 VERSIONINFO
FILEVERSION {numbers},0
PRODUCTVERSION {numbers},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040C04B0"
    BEGIN
      VALUE "FileDescription", "Immich Windows Edition"
      VALUE "ProductName", "Immich Windows Edition"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "AGPL-3.0"
      VALUE "OriginalFilename", "ImmichWindowsEdition.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x040C, 0x04B0
  END
END
"#
  );
  let source = Path::new(&output).join("app.rc");
  let object = Path::new(&output).join("app-rc.o");
  fs::write(&source, script).unwrap();
  let tool = env::var("WINDRES").unwrap_or_else(|_| "windres".into());
  let status = Command::new(&tool).arg(&source).arg("-o").arg(&object).status();
  assert!(status.is_ok_and(|status| status.success()), "échec de {tool}");
  println!("cargo:rustc-link-arg-bins={}", object.display());
}