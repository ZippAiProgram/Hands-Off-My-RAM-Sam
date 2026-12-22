// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Repeat the ordinary refresh path in a hidden window. Never invoke Empty.
//! The CSV contains aggregate counts and timings only.
use super::*;
use windows_sys::Win32::System::{Threading::*,ProcessStatus::*};

pub unsafe fn run(h:HWND, rounds:u32, started:Instant)->Result<(),String>{
    let mut report=String::from("sample,elapsed_ms,working_set_bytes,private_commit_bytes,cpu_100ns,handles,gdi,user,processes,pages,files,unresolved,mode,standby_kib,windows_first_kib,windows_last_kib,priority_sum_kib,unknown_sessions,missing_page_faults\n");
    let mut message=MSG::default();
    for i in 0..=rounds{
        let timer=if i==0{started}else{Instant::now()};
        if i>0{command(h,104);}
        if !ui(|s|s.pending.is_some()){return Err("Refresh did not start".into())}
        // While the receiver exists, all UI operations remain on this thread.
        while ui(|s|s.pending.is_some()){
            if timer.elapsed().as_secs()>120{return Err("Refresh timeout".into())}
            if GetMessageW(&mut message,null_mut(),0,0)<=0{return Err("Message loop stopped".into())}
            DispatchMessageW(&message);
        }
        let elapsed=timer.elapsed().as_secs_f64()*1000.;
        let (processes,pages,files,unresolved)=view(|v|{
            let d=&v.data;
            (d.tabs[1].rows.len(),d.snap.pages.len(),d.snap.stats.len(),
             d.snap.paths.iter().filter(|s|s.starts_with("Unresolved file #")).count())
        });
        if processes==0||!ui(|s|s.last_ok){return Err("Missing fresh process statistics".into())}
        let mode=if access::win32_only(){"win32-only"}else if pages==0{"limited"}else{"pages"};
        // SAFETY: pseudo-handle for this process only. Fixed-size, initialized
        // output records remain live until each synchronous call completes.
        let proc=GetCurrentProcess();
        let mut counters=PROCESS_MEMORY_COUNTERS_EX::default();
        let mut times=[FILETIME::default();4];
        let mut handles=0;
        if GetProcessMemoryInfo(proc,(&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),size_of_val(&counters) as _)==0 ||
            GetProcessHandleCount(proc,&mut handles)==0 ||
            GetProcessTimes(proc,&mut times[0],&mut times[1],&mut times[2],&mut times[3])==0{return Err(err())}
        let ticks=|t:FILETIME|((t.dwHighDateTime as u64)<<32)|t.dwLowDateTime as u64;
        let cpu=ticks(times[2])+ticks(times[3]);
        let gdi=GetGuiResources(proc,0);
        let user=GetGuiResources(proc,1);
        let totals=view(|v|{
            let d=&v.data;
            let col=|n:Option<u64>|n.map(|p|(p*4).to_string()).unwrap_or_default();
            let (a,b)=d.counter_samples.as_ref().map(|t|(t.1,t.2)).unwrap_or_default();
            let inferred=d.priority_sum_kib().map(|n|n.to_string()).unwrap_or_default();
            let missing=d.tabs[1].rows.iter().filter(|r|r[8].parse::<u32>().is_err()).count();
            let unknown=d.tabs[1].rows.iter().filter(|r|r[1].parse::<i64>().is_err()).count();
            format!("{},{},{},{inferred},{unknown},{missing}",col(d.standby_pages()),col(a),col(b))
        });
        report.push_str(&format!("{i},{elapsed:.3},{},{},{cpu},{handles},{gdi},{user},{processes},{pages},{files},{unresolved},{mode},{totals}\n",counters.WorkingSetSize,counters.PrivateUsage));
    }
    write_report(std::path::Path::new("HOMRS-verify.csv"),report.as_bytes()).map_err(|e|e.to_string())
}
