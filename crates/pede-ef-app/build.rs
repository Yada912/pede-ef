use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=../../vendor/pdfium/pdfium.dll");
    println!("cargo:rerun-if-changed=../../assets/pede-ef.ico");
    println!("cargo:rerun-if-changed=app.rc");

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dll_src = manifest_dir.join("../../vendor/pdfium/pdfium.dll");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());

    if dll_src.is_file() {
        for ancestor in out_dir.ancestors() {
            if ancestor.file_name().is_some_and(|n| n == "build") {
                if let Some(profile_dir) = ancestor.parent() {
                    let _ = fs::copy(&dll_src, profile_dir.join("pdfium.dll"));
                }
                break;
            }
        }
    }

    // Embed Windows application icon into pede-ef.exe (supports MSVC rc.exe and GNU windres)
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && manifest_dir.join("../../assets/pede-ef.ico").is_file()
    {
        let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
        let mut embedded = false;

        if target_env == "msvc" {
            let res_path = out_dir.join("app_icon.res");
            let rc_candidates = find_msvc_rc_candidates();
            for rc in rc_candidates {
                let status = Command::new(&rc)
                    .arg("/nologo")
                    .arg("/fo")
                    .arg(&res_path)
                    .arg(manifest_dir.join("app.rc"))
                    .status();
                if status.is_ok_and(|s| s.success()) && res_path.is_file() {
                    println!("cargo:rustc-link-arg-bin=pede-ef={}", res_path.display());
                    embedded = true;
                    break;
                }
            }
        }

        if !embedded {
            let windres_candidates = [
                "C:\\msys64\\ucrt64\\bin\\windres.exe",
                "windres",
                "x86_64-w64-mingw32-windres",
            ];
            let obj_path = out_dir.join("app_icon.o");
            for bin in windres_candidates {
                let status = Command::new(bin)
                    .arg("-i")
                    .arg(manifest_dir.join("app.rc"))
                    .arg("-o")
                    .arg(&obj_path)
                    .arg("-O")
                    .arg("coff")
                    .arg("--target=pe-x86-64")
                    .status();
                if status.is_ok_and(|s| s.success()) && obj_path.is_file() {
                    println!(
                        "cargo:rustc-link-arg-bin=pede-ef={}",
                        obj_path.display()
                    );
                    break;
                }
            }
        }
    }
}

fn find_msvc_rc_candidates() -> Vec<PathBuf> {
    let mut out = vec![PathBuf::from("rc.exe")];
    let kits_bin = PathBuf::from("C:\\Program Files (x86)\\Windows Kits\\10\\bin");
    if let Ok(entries) = fs::read_dir(&kits_bin) {
        let mut dirs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        dirs.reverse();
        for d in dirs {
            let cand = d.join("x64").join("rc.exe");
            if cand.is_file() {
                out.push(cand);
            }
        }
    }
    out
}
