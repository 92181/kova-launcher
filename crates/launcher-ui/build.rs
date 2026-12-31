use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=src/gog_login_helper.c");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_windows_resources();
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux") {
        return;
    }

    let probe = Command::new("pkg-config")
        .args(["--exists", "webkitgtk-6.0"])
        .status();
    if !matches!(probe, Ok(status) if status.success()) {
        println!(
            "cargo:warning=webkitgtk-6.0 not found; GOG login will fall back to the external browser"
        );
        return;
    }

    let cflags = flag_output(&["--cflags", "webkitgtk-6.0"]);
    let libs = flag_output(&["--libs", "webkitgtk-6.0"]);

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let bin_dir = out_dir
        .ancestors()
        .find(|p| {
            matches!(
                p.file_name().and_then(|n| n.to_str()),
                Some("debug") | Some("release")
            )
        })
        .expect("unexpected OUT_DIR layout");
    let helper = bin_dir.join("gog-login-helper");

    let mut cmd = Command::new("cc");
    cmd.arg("src/gog_login_helper.c")
        .arg("-o")
        .arg(&helper)
        .arg("-O2");
    cmd.args(cflags);
    cmd.args(libs);

    let status = cmd.status().expect("failed to run C compiler");
    if !status.success() {
        panic!("failed to build gog-login-helper");
    }
}


fn embed_windows_resources() {
    let manifest_dir =
        PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR not set"));
    let root = manifest_dir
        .ancestors()
        .nth(2)
        .expect("workspace root not found");
    let icon = root.join("packaging").join("kova-launcher.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    let rc_path =
        PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set")).join("kova-launcher.rc");
    let icon_path = icon.display().to_string().replace('\\', "/");
    std::fs::write(
        &rc_path,
        format!(
            r#"1 ICON "{icon_path}"
1 VERSIONINFO
FILEVERSION 0,1,0,0
PRODUCTVERSION 0,1,0,0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904b0"
    BEGIN
      VALUE "CompanyName", "Kova Launcher"
      VALUE "FileDescription", "Kova Launcher"
      VALUE "FileVersion", "0.1.0"
      VALUE "ProductName", "Kova Launcher"
      VALUE "ProductVersion", "0.1.0"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        ),
    )
    .expect("failed to write Windows resource file");
    let compiled = std::panic::catch_unwind(|| {
        let _ = embed_resource::compile(&rc_path, embed_resource::NONE);
    });
    if compiled.is_err() {
        println!(
            "cargo:warning=Windows resource compiler not available; building without embedded icon/version info"
        );
    }
}

fn flag_output(args: &[&str]) -> Vec<String> {
    let out = Command::new("pkg-config")
        .args(args)
        .output()
        .expect("failed to run pkg-config");
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .map(str::to_string)
        .collect()
}
