//! Icône et version inscrites dans l'exécutable Windows. Sans effet ailleurs.
use std::{env, fs, path::PathBuf};

fn main() {
    let folder = env::var("CARGO_MANIFEST_DIR").expect("fourni par cargo");
    let icon = format!("{folder}/../packaging/icons/memora.ico").replace('\\', "/");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={icon}");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").expect("fourni par cargo");
    let numbers = format!(
        "{},0",
        version.replace('.', ",").split('-').next().unwrap_or("0")
    );
    // GPUI prend l'icône de la fenêtre dans la ressource numéro 1.
    let resources = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040C04B0"
    BEGIN
      VALUE "ProductName", "Memora"
      VALUE "FileDescription", "Memora"
      VALUE "CompanyName", "Projet Memora"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x040C, 1200
  END
END
"#
    );
    let out = PathBuf::from(env::var("OUT_DIR").expect("fourni par cargo"));
    let script = out.join("memora.rc");
    // La page de code 65001 garde les accents éventuels.
    fs::write(&script, format!("#pragma code_page(65001)\n{resources}"))
        .expect("écrire les ressources");
    embed_resource::compile(&script, embed_resource::NONE)
        .manifest_required()
        .expect("compiler les ressources Windows");
}
