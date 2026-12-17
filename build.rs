use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    println!("cargo:rerun-if-changed=assets/logo.ico");
    println!("cargo:rerun-if-changed=assets/burst.rc");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let resource = out.join(if msvc { "burst.res" } else { "burst.o" });
    let status = if msvc {
        Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&resource)
            .arg("assets/burst.rc")
            .status()
    } else {
        Command::new("windres")
            .args(["-i", "assets/burst.rc", "-O", "coff", "-o"])
            .arg(&resource)
            .status()
    };
    assert!(
        status
            .expect("Windows resource compiler required")
            .success()
    );
    println!(
        "cargo:rustc-link-arg-bin=burst-desktop={}",
        resource.display()
    );
}
