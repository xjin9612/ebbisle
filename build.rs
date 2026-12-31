//! 把圖示、版本、manifest 和收集器放進執行檔。

use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=res");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    embed_collector();
    let version = env::var("CARGO_PKG_VERSION").unwrap();
    let root = env::var("CARGO_MANIFEST_DIR").unwrap().replace('\\', "/");
    let numbers = format!("{},0", version.replace('.', ","));
    let script = format!(
        r#"1 ICON "{root}/assets/icon.ico"
1 24 "{root}/res/ebbisle.manifest"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040404B0"
    BEGIN
      VALUE "FileDescription", "ebbisle"
      VALUE "ProductName", "ebbisle"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "ebbisle.exe"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0404, 1200
  END
END
"#
    );
    let file = Path::new(&env::var("OUT_DIR").unwrap()).join("ebbisle.rc");
    fs::write(&file, script).unwrap();
    embed_resource::compile(&file, embed_resource::NONE).manifest_required().unwrap();
}

/// 列出收集器的檔案，讓小島能把它裝進 WSL。
fn embed_collector() {
    println!("cargo:rerun-if-changed=collector/ebbisle");
    let root = env::var("CARGO_MANIFEST_DIR").unwrap().replace('\\', "/");
    let mut found = Vec::new();
    list(Path::new("collector/ebbisle"), &mut found);
    found.sort();
    let rows: String = found.iter().map(|name| format!("(\"{name}\", include_bytes!(\"{root}/collector/{name}\")),\n")).collect();
    let file = Path::new(&env::var("OUT_DIR").unwrap()).join("collector.rs");
    fs::write(file, format!("&[\n{rows}]")).unwrap();
}

fn list(folder: &Path, found: &mut Vec<String>) {
    for path in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
        if path.is_dir() {
            list(&path, found);
        } else if path.extension().is_some_and(|kind| kind == "py" || kind == "json") {
            found.push(path.strip_prefix("collector").unwrap().to_str().unwrap().replace('\\', "/"));
        }
    }
}
