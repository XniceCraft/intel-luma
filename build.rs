use std::env;
use std::error::Error;
use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").ok_or("OUT_DIR is not set")?);
    let object = out_dir.join("app_resources.o");

    for path in [
        "assets/app.rc",
        "assets/app.manifest",
        "assets/icons/app.ico",
        "assets/fonts/Geist-Regular.ttf",
        "assets/fonts/Geist-Medium.ttf",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }

    let status = Command::new("i686-w64-mingw32-windres")
        .current_dir("assets")
        .args(["app.rc", "-O", "coff", "-o"])
        .arg(&object)
        .status()?;

    if !status.success() {
        return Err(format!("windres failed with status {status}").into());
    }

    println!("cargo:rustc-link-arg-bins={}", object.display());
    Ok(())
}
