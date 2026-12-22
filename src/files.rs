// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Single path for local files and durable output. Snapshots contain private metadata.
#![deny(unsafe_op_in_unsafe_fn)]
use std::io::{self,Write,BufWriter};
use std::fs::{File,OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Component,Path,PathBuf,Prefix};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

fn reject() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput,
        "Choose a regular file on a local drive, in a folder you trust.")
}

fn normal_name(s:&std::ffi::OsStr) -> bool {
    let name=s.to_string_lossy();
    let base=name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let device=matches!(base.as_str(),"CON"|"PRN"|"NUL"|"AUX"|"CONIN$"|"CONOUT$") ||
        ["COM","LPT"].iter().any(|prefix|base.strip_prefix(prefix)
            .is_some_and(|tail|tail.chars().count()==1 && tail.contains(['0','1','2','3','4','5','6','7','8','9','¹','²','³'])));
    !device && !name.ends_with([' ','.']) && !name.contains([':', '\0'])
}

fn local_path(path:&Path) -> io::Result<PathBuf> {
    if path.file_name().is_none() {return Err(reject())}
    for c in path.components(){
        match c{
            Component::Prefix(prefix) if !matches!(prefix.kind(), Prefix::Disk(_)) => return Err(reject()),
            Component::Normal(name) if !normal_name(name) => return Err(reject()),
            _=>{}
        }
    }
    let full=std::path::absolute(path)?;
    let Some(Component::Prefix(prefix))=full.components().next() else{return Err(reject())};
    let Prefix::Disk(letter)=prefix.kind() else{return Err(reject())};
    let root=[letter as u16,58,92,0];
    // SAFETY: null-terminated X:\ root on the stack, borrowed for this call only.
    let drive=unsafe{GetDriveTypeW(root.as_ptr())};
    // Removable, fixed, optical (reading) and RAM drives. Reject remote/unknown drives.
    if !matches!(drive,2|3|5|6){return Err(reject())}
    Ok(full)
}

pub fn open(path:&Path)->io::Result<File>{
    // Deny simultaneous modification and replacement during decoding.
    let file=OpenOptions::new().read(true).share_mode(1).open(local_path(path)?)?;
    if !file.metadata()?.is_file(){return Err(reject())}
    Ok(file)
}

#[derive(Copy,Clone)]
pub enum Mode { New, ConfirmedSave }

pub fn write(path:&Path, mode:Mode, encode:impl FnOnce(&mut BufWriter<File>)->io::Result<()>) -> io::Result<()> {
    let path=local_path(path)?;
    let temp=match mode{
        Mode::New=>path.clone(),
        Mode::ConfirmedSave=>path.with_extension(format!("{}.partial",std::process::id())),
    };
    // Creation succeeds only for a new file. Never clean up a pre-existing path.
    let f=OpenOptions::new().write(true).create_new(true).share_mode(0).open(&temp)?;
    let result=(||{
        let mut writer=BufWriter::with_capacity(256*1024,f);
        encode(&mut writer)?;
        writer.flush()?;
        writer.get_ref().sync_all()?;
        drop(writer);
        if matches!(mode,Mode::ConfirmedSave){std::fs::rename(&temp,&path)?}
        Ok(())
    })();
    if result.is_err(){let _=std::fs::remove_file(temp);}
    result
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn local_names_only(){
        for name in [r"\\example\share\example.rvy",r"\\?\C:\file.rvy",r"\\.\NUL",
                     "file.rvy:other", "con.csv","LPT1.txt","COM².csv","file.rvy."]{
            assert!(local_path(Path::new(name)).is_err(),"{name}");
        }
        assert!(local_path(Path::new("Översikt 1.rvy")).is_ok());
    }
    #[test]fn temporary_name_collision_is_non_destructive(){
        let path=std::env::temp_dir().join(format!("homrs-collision-{}.csv",std::process::id()));
        let tmp=path.with_extension(format!("{}.partial",std::process::id()));
        write(&tmp,Mode::New,|w|w.write_all(b"owned")).unwrap();
        assert!(write(&path,Mode::ConfirmedSave,|_|panic!()).is_err());
        assert_eq!(std::fs::read(&tmp).unwrap(),b"owned");
        assert!(!path.exists());
        std::fs::remove_file(tmp).unwrap();
    }
    #[test]fn failed_save_preserves_the_previous_copy(){
        let path=std::env::temp_dir().join(format!("homrs-save-{}.txt",std::process::id()));
        write(&path, Mode::New, |f|f.write_all(b"first")).unwrap();
        let err=write(&path, Mode::ConfirmedSave, |f|{
            f.write_all(b"second")?;
            Err(io::Error::other("simulated write failure"))
        });
        assert!(err.is_err());
        assert_eq!(std::fs::read(&path).unwrap(),b"first");
        assert!(!path.with_extension(format!("{}.partial",std::process::id())).exists());
        write(&path, Mode::ConfirmedSave, |f|f.write_all(b"final")).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(),b"final");
        std::fs::remove_file(path).unwrap();
    }
}
