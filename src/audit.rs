// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Independent recount on demand. No user-controlled text is copied to the report.
#![forbid(unsafe_code)]
use super::*;

pub struct Audit{
    pub state:&'static str,
    pub priority:&'static str,
    pub ranges:&'static str,
    pub unknown_sessions:usize,
    pub unknown_faults:usize,
    pub tagged:usize,
    pub pool:usize,
    pub unresolved:usize,
    pub modified:u64,
}
fn address(t:&str)->Option<u64>{u64::from_str_radix(t.strip_prefix("0x")?,16).ok()}
fn ranges_match(d:&Data)->bool{
    let mut pages=d.snap.pfns();
    for row in &d.tabs[4].rows{
        if row[0]=="Total"{if row[2]!=kb(d.snap.pages.len() as u64*4){return false} continue}
        let (Some(a),Some(b))=(address(&row[0]),address(&row[1])) else{return false};
        if a>=b||a%4096!=0||b%4096!=0||row[2]!=kb((b-a)/1024){return false}
        for n in a/4096..b/4096{
            if pages.next().map(u64::from)!=Some(n){return false}
        }
    }
    pages.next().is_none()
}
impl Audit{
    pub fn read(d:&Data)->Self{
        let s=&d.snap;
        let mut a=Self{
            state:"unavailable",priority:match (d.standby_pages(),d.priority_sum_kib()){
                (Some(n),Some(k)) if n*4==k&&d.tabs[2].rows.iter().any(|r|r[0]=="Total"&&r[1]==kb(k))=>"ok",
                (None,None) if d.tabs[2].rows.is_empty()=>"unavailable",
                _=>"mismatch"
            },ranges:"unavailable",
            unknown_sessions:d.tabs[1].rows.iter().filter(|r|r[1].parse::<i64>().is_err()).count(),
            unknown_faults:d.tabs[1].rows.iter().filter(|r|r[8].parse::<u32>().is_err()).count(),
            tagged:0,pool:0,unresolved:s.paths.iter().skip(1)
                .filter(|v|v.is_empty()||v.starts_with("Unresolved file #")).count(),
            modified:0,
        };
        if s.pages.is_empty(){return a}
        let mut matrix=[[0u64;8];16];
        let mut standby=[0u64;8];
        let mut owners=std::collections::HashMap::<u32,[u64;8]>::new();
        let mut groups=vec![[0u32;8];d.tabs[5].rows.len()];
        let mut good=true;
        for &p in &s.pages{
            matrix[p.kind()][p.list()]+=1;
            if p.list()==2{standby[p.priority() as usize]+=1}
            if matches!(p.kind(),4|5){a.pool+=1;a.tagged+=usize::from(p.tag()!=0)}
            if p.pid()!=0{owners.entry(p.pid()).or_default()[p.list()]+=1}
            if p.kind()==1{
                if let Some(g)=d.file_rows.get(p.file() as usize).and_then(|&id|groups.get_mut(id)){
                    g[p.list()]+=1;
                }else{good=false}
            }
        }
        for row in &d.tabs[1].rows{
            let private=row[2].parse::<u32>().ok().and_then(|id|owners.get(&id));
            for (field,j) in row[3..6].iter().zip([6,2,3]){
                good &= match private{Some(c)=>*field==kb(c[j]*4),None=>field=="–"};
            }
        }
        let total=d.tabs[0].rows.last();
        good &= total.is_some_and(|r|r[1]==kb(s.pages.len() as u64*4)
            && r[2..].iter().zip(d.bars).all(|(field,n)|*field==kb(n*4)));
        good &= a.priority=="ok";
        a.modified=matrix[1][3];
        good &= matrix==s.matrix && standby==s.standby_by_priority;
        for (i,&j) in system::ORDER.iter().enumerate(){
            good &= d.bars[i]==matrix.iter().map(|r|r[j]).sum::<u64>();
        }
        for (i,n) in standby.into_iter().chain([d.bars[1]]).enumerate(){
            good &= d.tabs[2].rows.get(i).is_some_and(|r|r[1]==kb(n*4));
        }
        for (c,row) in groups.iter().zip(&d.tabs[5].rows){
            good &= row[1]==kb(c.iter().map(|&n|n as u64).sum::<u64>()*4);
            for (field,j) in row[2..].iter().zip([2,3,4,6,7]){
                good &= *field==kb(c[j] as u64*4);
            }
        }
        a.state=if good{"ok"}else{"mismatch"};
        if !d.tabs[4].rows.is_empty(){a.ranges=if ranges_match(d){"ok"}else{"different"}}
        a
    }
    pub fn report(&self,d:&Data)->String{
        let pages=d.snap.pages.len();
        let coverage=if pages==0{
            "Physical pages, file counters and pool tags unavailable.".into()
        }else{
            format!("Physical pages: {pages}\r\nStandby: {}   Mapped modified: {}\r\nUnresolved file IDs: {} of {}\r\nTagged pool pages: {} of {}",
                kb(d.bars[1]*4),kb(self.modified*4),self.unresolved,d.snap.stats.len(),self.tagged,self.pool)
        };
        format!("HOMRS {}  |  Snapshot check\r\n\r\nStandby by priority: {}\r\nPage, process and file totals: {}\r\nPhysical ranges vs. page addresses: {}\r\n{}\r\nProcesses: {}   Unknown sessions: {}   Missing Page Faults: {}\r\n\r\nChecks internal consistency only. Separate Windows samples may differ.\r\n",
            env!("CARGO_PKG_VERSION"),self.priority,self.state,self.ranges,coverage,d.tabs[1].rows.len(),self.unknown_sessions,self.unknown_faults)
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn limited_never_claims_full_coverage(){
        let d=Data::default();
        let a=Audit::read(&d);
        assert_eq!(a.state,"unavailable");
        assert!(!a.report(&d).contains("Standby: 0 K"));
    }
    #[test]fn priority_totals_and_corrupt_file_rows(){
        let mut d=Data{snap:system::sample(),..Default::default()};
        d.tabs[2].push(["5".into(),"1 K".into(),"12 K".into()]);
        d.tabs[4].push(["0x0".into(),"0x404000".into(),"4 112 K".into()]);
        d.derive();
        assert_eq!(d.tabs[2].rows[5],["5","4 096 K","12 K"]);
        assert_eq!(d.tabs[2].rows[0][2],"–");
        assert_eq!(d.tabs[2].rows[8][1],d.tabs[0].rows.last().unwrap()[3]);
        let a=Audit::read(&d);
        assert_eq!((a.state,a.ranges,a.modified,a.tagged),("ok","ok",1,1));
        d.tabs[4].rows[0][0]="0x1000".into();
        assert_eq!(Audit::read(&d).ranges,"different");
        d.tabs[5].rows[1][3]="0 K".into();
        assert_eq!(Audit::read(&d).state,"mismatch");
        d.derive();
        d.tabs[2].rows[5][1]="1 K".into();
        assert_eq!(Audit::read(&d).state,"mismatch");
    }
    #[test]fn report_excludes_free_text(){
        let mut d=Data{snap:system::sample(),..Default::default()};
        d.snap.paths[1]="PRIVATE_PATH".into();
        d.status="PRIVATE_STATUS".into();
        d.tabs[1].push(["PRIVATE_USER".into(),"–".into(),"221".into(),"123 K".into(),"".into(),"".into(),"".into(),"".into(),"–".into(),"".into()]);
        d.derive();
        assert_eq!(d.tabs[1].rows[0][3],"–");
        let a=Audit::read(&d);
        assert_eq!((a.unknown_faults,a.unknown_sessions),(1,1));
        assert!(!a.report(&d).contains("PRIVATE"));
    }
}

#[cfg(test)]
#[test]fn detect_bad_process_and_overview_totals(){
    let mut d=storage::open(&PathBuf::from("DEMO.rvy")).unwrap();
    assert_eq!(Audit::read(&d).state,"ok");
    d.tabs[1].rows[0][3]=kb(100);
    assert_eq!(Audit::read(&d).state,"mismatch");
    d.derive();d.tabs[0].rows.last_mut().unwrap()[3]=kb(100);
    assert_eq!(Audit::read(&d).state,"mismatch");
}
#[cfg(test)]
#[test]fn check_priorities_even_without_page_access(){
    let mut d=Data::default();
    for i in 0..8{d.tabs[2].push([i.to_string(),kb(4),kb(0)])}
    d.tabs[2].push(["Total".into(),kb(32),kb(0)]);d.bars[1]=8;
    assert_eq!(Audit::read(&d).priority,"ok");
    d.tabs[2].rows[2][1]=kb(8);
    assert_eq!(Audit::read(&d).priority,"mismatch");
}
