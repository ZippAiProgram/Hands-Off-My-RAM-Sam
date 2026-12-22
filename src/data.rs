// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

#![deny(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::System::{Diagnostics::ToolHelp::*,ProcessStatus::*,Registry::*,Threading::*};
pub fn wide(a:&[u16])->String{String::from_utf16_lossy(&a[..a.iter().position(|&x|x==0).unwrap_or(a.len())])}
struct Handle(HANDLE);
impl Drop for Handle{fn drop(&mut self){
    if !self.0.is_null()&&self.0!=INVALID_HANDLE_VALUE{
        // SAFETY: this guard uniquely owns a successfully opened handle.
        unsafe{CloseHandle(self.0);}
    }
}}
#[link(name="kernel32")] extern "system" {fn ProcessIdToSessionId(pid:u32,id:*mut u32)->i32;}
// SystemProcessInformation includes session IDs even for processes that
// cannot be opened for PROCESS_QUERY_INFORMATION. Validate variable strides.
use std::collections::HashMap;
use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION as ProcessInfo;

fn decode_sessions(buf:&[u8])->Option<HashMap<u32,u32>>{
    let mut result=HashMap::new();
    let mut rest=buf;
    loop{
        if rest.len()<size_of::<ProcessInfo>(){return None}
        // SAFETY: size was checked on this iteration. Only scalar fields are
        // inspected. No embedded pointer is followed.
        let entry=unsafe{std::ptr::read_unaligned(rest.as_ptr().cast::<ProcessInfo>())};
        let pid=u32::try_from(entry.UniqueProcessId as usize).ok()?;
        if pid!=0{result.insert(pid,entry.SessionId);}
        let next=entry.NextEntryOffset as usize;
        if next==0{break}
        if next<size_of::<ProcessInfo>()||next%8!=0{return None}
        rest=rest.get(next..)?;
    }
    Some(result)
}

fn system_sessions()->Option<HashMap<u32,u32>>{
    if access::win32_only(){return None}
    let mut buf=vec![0u64;131072];
    for _ in 0..6{
        let mut used=0;
        let rc=native::query_words(5,&mut buf,&mut used);
        if rc==0{
            if used as usize>buf.len()*8{return None}
            // SAFETY: used bytes are initialized and their length was checked above.
            return decode_sessions(unsafe{std::slice::from_raw_parts(buf.as_ptr().cast(),used as usize)})
        }
        if !matches!(rc as u32,0xc0000004|0xc0000023){return None}
        let n=(buf.len()*2).max(used as usize/8+8192);
        if n>8_388_608{return None}
        buf.resize(n,0);
    }
    None
}

pub fn session_text(sid:Option<u32>)->String{
    match sid{Some(u32::MAX)=>"-1".into(),Some(id)=>id.to_string(),None=>"–".into()}
}

/// SAFETY: FFI inputs and outputs are local, initialized structures. The
/// snapshot and process handles stay owned until the last synchronous call.
pub fn processes()->Result<Table,String>{unsafe{
 let sessions=system_sessions().unwrap_or_default();
 let h=CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS,0);
 if h==INVALID_HANDLE_VALUE{return Err(err())}let _guard=Handle(h);
 let mut e=PROCESSENTRY32W::default();e.dwSize=size_of_val(&e) as _;
 let mut t=Table::new("Process|Session|PID|Private|Standby|Modified|Working Set|Private Commit|Page Faults|Threads");
 let mut ok=Process32FirstW(h,&mut e);let mut missed=0;
 while ok!=0{
 let pid=e.th32ProcessID;
 if pid==0{ok=Process32NextW(_guard.0,&mut e);continue}
 let h=Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION,0,pid));
 let mut c=PROCESS_MEMORY_COUNTERS_EX2::default();
 let ptr=(&mut c as *mut PROCESS_MEMORY_COUNTERS_EX2).cast();
 let full=!h.0.is_null() && GetProcessMemoryInfo(h.0,ptr,size_of_val(&c) as _)!=0;
 let valid=full||(!h.0.is_null()&&GetProcessMemoryInfo(h.0,ptr,size_of::<PROCESS_MEMORY_COUNTERS_EX>() as _)!=0);
 let val=|n|if valid{kb(n as u64/1024)}else{"–".into()};
 if !valid{missed+=1}
 let sid=session_text(sessions.get(&pid).copied().or_else(||{
     let mut id=0;
     (ProcessIdToSessionId(pid,&mut id)!=0).then_some(id)
 }));
 t.push([wide(&e.szExeFile),sid,pid.to_string(),if full{val(c.PrivateWorkingSetSize)}else{"-".into()},"-".into(),"-".into(),val(c.WorkingSetSize),val(c.PrivateUsage),if valid{c.PageFaultCount.to_string()}else{"-".into()},e.cntThreads.to_string()]);
 ok=Process32NextW(_guard.0,&mut e);
 }
 if t.rows.is_empty(){return Err(err())}
  t.note=format!("{missed} processes without memory counters. Session: -1 = no session, – = unknown.");Ok(t)
}}
pub fn parse_ranges(b:&[u8])->Result<Table,String>{
 let mut t=Table::new("Start|End|Size");let mut total=0u64;
 let read=|i:usize|b.get(i..i+4).map(|s|u32::from_le_bytes(s.try_into().unwrap())).ok_or("Ofullständig resurslista");
 let mut pos=4;
 for _ in 0..read(0)?{
 let count=read(pos+12)?;pos+=16;
 for _ in 0..count{
 let r=b.get(pos..pos+20).ok_or("Okänt resursformat")?;pos+=20;
 if r[0]!=3&&r[0]!=7{continue}
 let start=u64::from_le_bytes(r[4..12].try_into().unwrap());
 let scale=if r[0]==3{0}else{match r[3]&14{2=>8,4=>16,8=>32,_=>return Err("Okänd intervallstorlek".into())}};
 let n=(u32::from_le_bytes(r[12..16].try_into().unwrap()) as u64)<<scale;
 if n==0{continue}
 // Physical Ranges uses a half-open interval [start, end).
 let end=start.checked_add(n).ok_or("Ogiltigt intervall")?;
 total=total.checked_add(n/1024).ok_or("Physical range total overflow")?;t.push([format!("0x{start:X}"),format!("0x{end:X}"),kb(n/1024)]);
 }}
 if t.rows.is_empty(){return Err("Inga fysiska intervall tillgängliga".into())}
 t.push(["Total".into(),"".into(),kb(total)]);Ok(t)
}
/// SAFETY: query this single read-only key into a fixed-capacity byte vector.
pub fn ranges()->Result<Table,String>{unsafe{
 if access::win32_only(){return Err("Live address ranges are disabled in Win32-only mode.".into())}
 let mut key=null_mut();
 let rc=RegOpenKeyExW(HKEY_LOCAL_MACHINE,w(r"HARDWARE\RESOURCEMAP\System Resources\Physical Memory").as_ptr(),0,KEY_QUERY_VALUE,&mut key);
 if rc!=0{return Err(format!("Registerfel {rc}"))}
 let mut b=vec![0u8;1048576];let mut len=b.len() as u32;
 let rc=RegQueryValueExW(key,w(".Translated").as_ptr(),null(),null_mut(),b.as_mut_ptr(),&mut len);
 RegCloseKey(key);if rc!=0{return Err(format!("Registerfel {rc}"))}
 parse_ranges(b.get(..len as usize).ok_or("Invalid registry value length")?)
}}
#[link(name="kernel32")] extern "system" {fn SetSystemFileCacheSize(min:usize,max:usize,flags:u32)->i32;}
/// One explicit Empty menu choice. Each command still requires elevation.
pub fn empty(cmd:u32)->Result<(),String>{
    if !(2..=6).contains(&cmd){return Err("Unknown memory command".into())}
    access::require_elevated()?;
    let _privilege=system::enable(if cmd==6{"SeIncreaseQuotaPrivilege"}else{"SeProfileSingleProcessPrivilege"})?;
    if cmd==6{
        // SAFETY: documented sentinel values. No pointer arguments or retries.
        if unsafe{SetSystemFileCacheSize(usize::MAX,usize::MAX,0)}==0{return Err(err())}
        Ok(())
    }else{
        native::set_memory_command(cmd)
    }
}




// SYSTEM_MEMORY_LIST_INFORMATION on x64. Entries 5..13 are PageCountByPriority.
// RepurposedPagesByPriority follows them and is not part of the Standby total.
fn memory_list()->Option<[u64;22]>{
 if access::win32_only(){return None}
 let mut list=[0u64;22];let mut len=0;
 let status=native::query_words(80,&mut list,&mut len);
 (status>=0 && len>=168).then_some(list)
}
fn standby_counts(list:&[u64;22])->[u64;8]{std::array::from_fn(|i|list[5+i] as u64)}
pub fn standby_now()->Option<u64>{
 let list=memory_list()?;
 Some(standby_counts(&list).iter().sum())
}
pub fn basic()->Result<(Table,Table,[u64;8]),String>{unsafe{
 let mut p=PERFORMANCE_INFORMATION::default();
 if GetPerformanceInfo(&mut p,size_of_val(&p) as _)==0{return Err(err())}
 let info=memory_list();let ok=info.is_some();
 let mut priorities=Table::new("Priority|Standby|Repurposed");
 let mut counts=Table::new("Usage (limited)|Total");
 let mut bars=[0u64;8];
 let mut total=[0;2];
 if let Some(list)=info{
    for (i,a) in standby_counts(&list).into_iter().enumerate(){
        let b=list[13+i] as u64;
        total[0]+=a;total[1]+=b;
        priorities.push([i.to_string(),kb(a*4),kb(b*4)]);
    }
    priorities.push(["Total".into(),kb(total[0]*4),kb(total[1]*4)]);
    bars=[0,total[0],list[2] as u64,list[3] as u64,0,list[0] as u64,list[1] as u64,list[4] as u64];
    bars[0]=(p.PhysicalTotal as u64).saturating_sub(bars.iter().sum());
 }else{priorities.note=if access::win32_only(){"Live priorities are disabled in Win32-only mode."}else{"Windows did not return priority counters."}.into()}
 for (name,n) in [("Physical",p.PhysicalTotal),("In use",p.PhysicalTotal.saturating_sub(p.PhysicalAvailable)),("Available",p.PhysicalAvailable),("System cache",p.SystemCache),("Paged pool",p.KernelPaged),("Nonpaged pool",p.KernelNonpaged),("Commit",p.CommitTotal),("Commit limit",p.CommitLimit)]{
 counts.push([name.into(),kb(n as u64*4)]);
 }
 if ok{for (i,label) in ["Other in use","Standby","Modified","Modified no write","Transition","Zeroed","Free","Bad"].iter().enumerate(){if i!=4{counts.push([label.to_string(),kb(bars[i]*4)])}}}
 Ok((counts,priorities,bars))
}}




#[cfg(test)]
mod session_tests{
    use super::*;
    #[test]fn live_pid_sessions(){
        let ids=system_sessions().expect("Windows system process list unavailable");
        let pid=std::process::id();
        let mut own=0;
        assert_ne!(unsafe{ProcessIdToSessionId(pid,&mut own)},0);
        assert_eq!(ids.get(&pid),Some(&own));
        let table=processes().unwrap();
        assert!(table.rows.iter().all(|r|r[2]!="0"));
        let mut compared=0;
        for r in &table.rows{
            let p=r[2].parse::<u32>().unwrap();
            let mut session=0;
            if unsafe{ProcessIdToSessionId(p,&mut session)}!=0&&ids.get(&p)==Some(&session){
                assert_eq!(r[1],session_text(Some(session)));compared+=1;
            }
        }
        assert!(compared>0);
        eprintln!("{} live process rows, {} independent session matches, test PID session {}",table.rows.len(),compared,own);
    }
    #[test]fn no_fake_minus_one(){
        assert_eq!(session_text(None),"–");
        assert_eq!(session_text(Some(0)),"0");
        assert_eq!(session_text(Some(u32::MAX)),"-1");
        assert_eq!(session_text(Some(12)),"12");
    }
    #[test]fn invalid_process_chain(){
        let mut b=vec![0u8;size_of::<ProcessInfo>()];
        b[0]=1;assert!(decode_sessions(&b).is_none());
        b[..4].copy_from_slice(&0xfffffff8u32.to_le_bytes());assert!(decode_sessions(&b).is_none());
    }
}
#[cfg(test)]
mod range_tests{
    use super::*;
    fn resource_list(entries:&[(u64,u64)])->Vec<u8>{
        let mut bytes=vec![0;20];
        bytes[0]=1;
        bytes[16..20].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        for &(start,size) in entries{
            let mut item=[0u8;20];
            let large=size>u32::MAX as u64;
            item[0]=if large{7}else{3};
            item[3]=if large{2}else{0};
            item[4..12].copy_from_slice(&start.to_le_bytes());
            let length=u32::try_from(if large{size>>8}else{size}).unwrap();
            item[12..16].copy_from_slice(&length.to_le_bytes());
            bytes.extend_from_slice(&item);
        }
        bytes
    }
    #[test]fn physical_ranges_match_rammap(){
        let input=resource_list(&[
            (0x1000,628*1024),(0x9F000,4*1024),(0x100000,797_260*1024),
            (0x30B94000,10_684*1024),(0x35BFF000,4*1024),(0x100000000,32_501_760*1024)
        ]);
        let table=parse_ranges(&input).unwrap();
        assert_eq!(table.rows,[
            ["0x1000","0x9E000","628 K"],
            ["0x9F000","0xA0000","4 K"],
            ["0x100000","0x30B93000","797 260 K"],
            ["0x30B94000","0x31603000","10 684 K"],
            ["0x35BFF000","0x35C00000","4 K"],
            ["0x100000000","0x8BFC00000","32 501 760 K"],
            ["Total","","33 310 340 K"]
        ]);
    }
    #[test]fn physical_range_limit_overflow(){
        assert!(parse_ranges(&resource_list(&[(u64::MAX-4095,4096)])).is_err());
    }
    #[test]fn live_physical_ranges(){
        let table=ranges().unwrap();
        let (total,rows)=table.rows.split_last().unwrap();
        assert!(!rows.is_empty());
        let mut sum=0;
        for r in rows{
            eprintln!("{}  {}  {}",r[0],r[1],r[2]);
            let addr=|s:&str|u64::from_str_radix(s.strip_prefix("0x").unwrap(),16).unwrap();
            let size=addr(&r[1]).checked_sub(addr(&r[0])).unwrap();
            assert!(size>0 && size%1024==0);
            assert_eq!(r[2],kb(size/1024));
            sum+=size/1024;
        }
        assert_eq!(total[2],kb(sum));
        eprintln!("{} live physical ranges, total {}",rows.len(),total[2]);
    }
}

#[cfg(test)]
#[test]
fn own_page_fault_count_between_system_samples(){
    // On x64 the field following VirtualSize is PageFaultCount. It is
    // called Reserved4 by the bindings; use only for this cross-check.
    fn own_faults()->u32{
        let mut buf=vec![0u64;1<<20];
        let mut used=0;
        // SAFETY: backed by initialized, aligned storage of the passed size.
        assert_eq!(native::query_words(5,&mut buf,&mut used),0);
        let mut pos=0;
        loop {
            assert!(pos+size_of::<ProcessInfo>()<=used as usize && used as usize<=buf.len()*8);
            let e=unsafe{std::ptr::read_unaligned(buf.as_ptr().cast::<u8>().add(pos).cast::<ProcessInfo>())};
            if e.UniqueProcessId as usize==std::process::id() as usize{return e.Reserved4}
            assert!(e.NextEntryOffset as usize>=size_of::<ProcessInfo>());
            pos+=e.NextEntryOffset as usize;
        }
    }
    let pid=std::process::id().to_string();
    for _ in 0..2{
        let a=own_faults();
        let table=processes().unwrap();
        let b=own_faults();
        let value=table.rows.iter().find(|r|r[2]==pid).unwrap()[8].parse::<u32>().unwrap();
        assert!(value.wrapping_sub(a)<=b.wrapping_sub(a));
    }
}
#[cfg(test)]
#[test]
fn windows_list_counter_excludes_repurposed_and_modified(){
    let mut list=[9_999_999;22];
    list[5..13].copy_from_slice(&[21,0,42,99,77,66,8,7]);
    assert_eq!(standby_counts(&list),[21,0,42,99,77,66,8,7]);
    assert_eq!(standby_counts(&list).iter().sum::<u64>(),320);
}

pub fn timestamp()->String{
    let mut clock=SYSTEMTIME::default();
    // SAFETY: initialized writable SYSTEMTIME, used only during this call.
    unsafe{windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut clock)};
    format!("{:02}:{:02}:{:02}.{:03}",clock.wHour,clock.wMinute,clock.wSecond,clock.wMilliseconds)
}

/// Return the available process commit and physical memory in bytes.
pub fn available_memory()->std::io::Result<(u64,u64)>{
    use windows_sys::Win32::System::SystemInformation::{MEMORYSTATUSEX,GlobalMemoryStatusEx};
    let mut s=MEMORYSTATUSEX{dwLength:size_of::<MEMORYSTATUSEX>() as u32,..Default::default()};
    // SAFETY: the fixed-size output structure has the required length field.
    if unsafe{GlobalMemoryStatusEx(&mut s)}==0{return Err(std::io::Error::last_os_error())}
    Ok((s.ullAvailPageFile,s.ullAvailPhys))
}
