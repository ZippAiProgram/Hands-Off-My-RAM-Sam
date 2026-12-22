// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

fn main(){
    println!("cargo:rerun-if-changed=windows.manifest");
    println!("cargo:rerun-if-changed=theme.rc");
    println!("cargo:rerun-if-changed=homrs.ico");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref()==Ok("msvc"){
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:windows.manifest");
    }else{
        println!("cargo:rustc-link-arg=-Wl,--no-insert-timestamp");
        let obj=std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("theme.o");
        let status=std::process::Command::new("windres").args(["-i","theme.rc","-O","coff","-o"]).arg(&obj).status().expect("MinGW windres is required");
        assert!(status.success());
        // Some WinLibs versions add a second manifest via gcc's endfile spec.
        // Preserve the compiler's other endfile options for this link.
        if let Ok(result)=std::process::Command::new("gcc").arg("-dumpspecs").output(){
            let specs=String::from_utf8_lossy(&result.stdout);
            let default="%:if-exists(default-manifest.o%s)";
            if let Some(line)=specs.lines().skip_while(|l|*l!="*endfile:").nth(1).filter(|l|l.contains(default)){
                let file=obj.with_extension("specs");
                std::fs::write(&file,format!("*endfile:\n{}\n\n",line.replace(default,""))).unwrap();
                println!("cargo:rustc-link-arg=-specs={}",file.display());
            }
        }
        println!("cargo:rustc-link-arg={}",obj.display());
    }
}
