// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Access checks for this process only. No account or system policy changes.
use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::{Security::*,System::Threading::*};

static WIN32_ONLY:OnceLock<bool>=OnceLock::new();
pub fn win32_only()->bool{WIN32_ONLY.get().copied().unwrap_or(false)}
pub fn args()->Vec<std::ffi::OsString>{
    let mut args=std::env::args_os().skip(1).collect::<Vec<_>>();
    // Preserve literal capture paths, including a file named "--win32-only".
    let only=args.first().is_some_and(|s|s=="--win32-only");
    if only{args.remove(0);}
    let _=WIN32_ONLY.set(only);
    args
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Level{Normal,Elevated,Unknown}
pub fn level()->Level{
    static START:OnceLock<Level>=OnceLock::new();
    // SAFETY: request a read-only token and a fixed-size elevation result.
    // The only successfully opened token handle is closed before returning.
    *START.get_or_init(||unsafe{
        let mut token=null_mut();
        if OpenProcessToken(GetCurrentProcess(),TOKEN_QUERY,&mut token)==0{return Level::Unknown}
        let mut value=TOKEN_ELEVATION::default();
        let mut bytes=0;
        let size=size_of::<TOKEN_ELEVATION>() as u32;
        let ok=GetTokenInformation(token,TokenElevation,(&mut value as *mut TOKEN_ELEVATION).cast(),size,&mut bytes);
        CloseHandle(token);
        if ok==0 || bytes!=size {Level::Unknown}
        else if value.TokenIsElevated!=0{Level::Elevated}else{Level::Normal}
    })
}
fn allowed(only:bool,l:Level)->bool{!only && l==Level::Elevated}
pub fn can_elevate()->bool{!win32_only() && level()==Level::Normal}
pub fn can_manage()->bool{allowed(win32_only(),level())}
pub fn require_elevated()->Result<(),String>{
    if can_manage(){return Ok(())}
    Err(if win32_only(){"Win32-only mode. Advanced data and Empty are disabled."}
        else if level()==Level::Unknown{"Cannot verify process elevation. Advanced actions disabled."}
        else{"Administrator access required. Use File > Run as administrator."}.into())
}
pub fn report()->String{
    let l=match level(){Level::Normal=>"Standard",Level::Elevated=>"Elevated",Level::Unknown=>"Unknown"};
    let policy=if win32_only(){
        "Win32 only\nNo direct NT queries, FileInfo requests or privilege changes.\nLive Standby, physical pages, ranges, priorities and Empty are unavailable.\nSaved measurements can still be opened."
    }else{
        "Standard mode\nUses version-dependent Windows interfaces for memory details.\nOnly an elevated session can request page data and Empty.\nWindows may still deny access."
    };
    format!("Windows access  •  {l}\n\n{policy}\n\nF5 refreshes data. F8 shows this summary.\nFor Win32-only mode start HandsOffMyRAM.exe --win32-only.\nThis mode does not lower privileges inherited from the launcher.")
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn allow_sensitive_actions_only_after_positive_check(){
        for l in [Level::Normal,Level::Unknown,Level::Elevated]{
            assert!(!allowed(true,l));
            assert_eq!(allowed(false,l),l==Level::Elevated);
        }
    }
    #[test]fn manifest_inherits_caller_and_does_not_request_ui_access(){
        let m=include_str!("../windows.manifest");
        assert_eq!(m.matches("requestedExecutionLevel").count(),1);
        assert!(m.contains("level=\"asInvoker\" uiAccess=\"false\""));
    }
}
