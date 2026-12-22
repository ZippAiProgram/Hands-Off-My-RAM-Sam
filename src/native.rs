// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Optional NT exports. Only use the OS module already loaded for this process.
#![deny(unsafe_op_in_unsafe_fn)]
use super::*;
use std::sync::OnceLock;
type Query=unsafe extern "system" fn(u32,*mut u8,u32,*mut u32)->i32;
type Set=unsafe extern "system" fn(u32,*const u32,u32)->i32;
const NOT_SUPPORTED:i32=0xc00000bbu32 as i32;
/// SAFETY: caller provides a writable buffer of len bytes and a return length.
/// The module is part of the Windows process lifetime. Missing exports fail closed.
unsafe fn query_info(class:u32,buf:*mut u8,len:u32,out:*mut u32)->i32{
    static EXPORTED:OnceLock<Option<Query>>=OnceLock::new();
    if access::win32_only() || buf.is_null() || out.is_null() || len==0 || !matches!(class,5|66|79|80){return NOT_SUPPORTED}
    // SAFETY: ntdll is a system module resident throughout process lifetime.
    let function=EXPORTED.get_or_init(||unsafe{
        let dll=GetModuleHandleW(w("ntdll.dll").as_ptr());
        if dll.is_null(){return None}
        let f=GetProcAddress(dll,c"NtQuerySystemInformation".as_ptr().cast())?;
        // SAFETY: named NT export with the documented x64 signature.
        Some(std::mem::transmute::<unsafe extern "system" fn()->isize,Query>(f))
    });
    match function {Some(f)=>unsafe{f(class,buf,len,out)},None=>NOT_SUPPORTED}
}
/// Only plain output buffers. Never use a class whose input contains pointers.
pub fn query_words(class:u32, words:&mut [u64], used:&mut u32)->i32{
    *used=0;
    if !matches!(class,5|66|80){return NOT_SUPPORTED}
    let Ok(bytes)=u32::try_from(size_of_val(words))else{return NOT_SUPPORTED};
    // SAFETY: initialized aligned slice. Its allocation and output length are
    // disjoint and live for the duration of this synchronous OS call.
    let status=unsafe{query_info(class,words.as_mut_ptr().cast(),bytes,used)};
    if status>=0 && *used>bytes{return NOT_SUPPORTED}
    status
}

#[repr(C)]
pub(super) struct Request {
    version: u32, magic: u32, class: u32, reserved: u32,
    data: *mut u64, length: u32, padding: u32,
}
const _:()=assert!(size_of::<Request>()==32);

/// Validate the complete nested buffer before constructing its transient pointer.
pub fn query_pages(class:u32,b:&mut [u64])->Result<(),String>{
    let supported=match class {
        6=>b.len()>=27 && b[0]==1 && b[1]>0 && b[1]<=65_536 && b.len()==24+3*b[1] as usize,
        8=>b.len()>=2 && b[0]==8,
        17=>b.len()>=2 && b[0]==2,
        _=>false,
    };
    if !supported || size_of_val(b)>u32::MAX as usize{
        return Err("Unsupported memory request.".into())
    }
    access::require_elevated()?;
    let mut req=Request{version:45,magic:0x6B756843,class,reserved:0,data:b.as_mut_ptr(),
        length:size_of_val(b) as u32,padding:0};
    let mut used=0;
    // SAFETY: the C request and its checked, exclusively borrowed slice both
    // outlive this synchronous call. The OS does not retain either pointer.
    let status=unsafe{query_info(79,(&mut req as *mut Request).cast(),size_of::<Request>() as u32,&mut used)};
    if status!=0{return Err(format!("Windows denied page query {class}, NTSTATUS {status:08X}"))}
    Ok(())
}

// No caller-supplied pointers or arbitrary information classes.
pub fn set_memory_command(command:u32)->Result<(),String>{
    if !(2..=5).contains(&command){return Err("Unsupported memory command".into())}
    access::require_elevated()?;
    // SAFETY: keep the DWORD alive until the synchronous OS call returns.
    let status=unsafe{
        let dll=GetModuleHandleW(w("ntdll.dll").as_ptr());
        if dll.is_null(){return Err("NT interface not available".into())}
        let f=GetProcAddress(dll,c"NtSetSystemInformation".as_ptr().cast())
            .ok_or("NT memory-list operation unavailable")?;
        let set=std::mem::transmute::<unsafe extern "system" fn()->isize,Set>(f);
        set(80,&command,4)
    };
    if status<0{Err(format!("NTSTATUS {status:08X}"))}else{Ok(())}
}

#[cfg(test)]
mod tests {
    #[test]fn reject_unknown_queries_and_null_buffers(){
        let mut out=0;let mut data=[0u8;32];
        unsafe{
            assert_eq!(super::query_info(99,data.as_mut_ptr(),32,&mut out),super::NOT_SUPPORTED);
            assert_eq!(super::query_info(80,std::ptr::null_mut(),32,&mut out),super::NOT_SUPPORTED);
            assert_eq!(super::query_info(80,data.as_mut_ptr(),0,&mut out),super::NOT_SUPPORTED);
        }
    }
    #[test]fn reject_unknown_commands_before_call(){
        for n in [0,1,6,7,u32::MAX]{assert!(super::set_memory_command(n).is_err())}
    }
}

#[test]
fn rejects_inconsistent_native_buffers_before_dispatch(){
    assert!(query_pages(6,&mut [1,65_536,0]).is_err());
    let mut scratch=[0u64;27];
    scratch[0]=1;scratch[1]=2;
    assert!(query_pages(6,&mut scratch).is_err());
    assert!(query_pages(17,&mut scratch).is_err());
    let mut used=88;
    assert_eq!(query_words(79,&mut scratch,&mut used),NOT_SUPPORTED);
    assert_eq!(used,0);
}
