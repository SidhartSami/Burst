use std::{env, path::PathBuf, process::Command};

fn resource_compiler() -> PathBuf {
    if let Some(path) = env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .map(|p| p.join("rc.exe"))
            .find(|p| p.is_file())
    }) {
        return path;
    }
    // Cargo can find MSVC without a Developer Shell, but rc.exe lives in the SDK.
    env::var_os("ProgramFiles(x86)")
        .and_then(|root| {
            PathBuf::from(root)
                .join("Windows Kits/10/bin")
                .read_dir()
                .ok()
        })
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|dir| dir.path().join("x64/rc.exe"))
        .filter(|file| file.is_file())
        .max()
        .unwrap_or_else(|| "rc.exe".into())
}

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
        Command::new(resource_compiler())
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
