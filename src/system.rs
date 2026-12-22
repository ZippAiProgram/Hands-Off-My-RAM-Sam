// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Windows x64 only. These NT information classes are version dependent.
//! Layout references: phnt ntpfapi.h, ntexapi.h and WindowsInternals/MemInfo.h.
//! Only page metadata is requested. Never map physical memory or read its contents.
use super::*;
use std::collections::HashMap;
use windows_sys::Win32::{Security::*,System::Threading::*};

use native::query_pages as query;

#[link(name="kernel32")]
extern "system" {
    fn CreateFileW(path:*const u16,access:u32,share:u32,sa:*const u8,mode:u32,flags:u32,template:HANDLE)->HANDLE;
    fn DeviceIoControl(h:HANDLE,code:u32,input:*const u32,len:u32,out:*mut u8,cap:u32,used:*mut u32,overlap:*mut u8)->i32;
}

// Only the caller's existing privileges are temporarily enabled. A failed
// rollback must never leave the viewer running with a changed process token.
fn adjusted(ok:i32,error:u32)->bool{ok!=0 && error==ERROR_SUCCESS}
fn restore_ok(changed:bool,restore:impl FnOnce()->(i32,u32))->bool{
    if !changed{return true}
    let (ok,code)=restore();adjusted(ok,code)
}
// Owned kernel handles only. Null and INVALID_HANDLE_VALUE never enter this guard.
struct DeviceHandle(HANDLE);
impl Drop for DeviceHandle{fn drop(&mut self){unsafe{CloseHandle(self.0);}}}
pub(crate) struct Guard(HANDLE,TOKEN_PRIVILEGES);
impl Drop for Guard {
    fn drop(&mut self){unsafe{
        let restored=restore_ok(self.1.PrivilegeCount>0,||{
            let ok=AdjustTokenPrivileges(self.0,0,&self.1,0,null_mut(),null_mut());
            (ok,GetLastError())
        });
        CloseHandle(self.0);
        if !restored{std::process::exit(76)}
    }}
}
pub(crate) fn enable(name:&str)->Result<Guard,String>{unsafe{
    access::require_elevated()?;
    if !matches!(name,"SeProfileSingleProcessPrivilege"|"SeDebugPrivilege"|"SeIncreaseQuotaPrivilege"){
        return Err("Privilege not supported by this application.".into())
    }
    let mut handle=null_mut();
    if OpenProcessToken(GetCurrentProcess(),TOKEN_ADJUST_PRIVILEGES|TOKEN_QUERY,&mut handle)==0{return Err(err())}
    let mut g=Guard(handle,Default::default());
    let mut p=TOKEN_PRIVILEGES::default();
    p.PrivilegeCount=1;
    if LookupPrivilegeValueW(null(),w(name).as_ptr(),&mut p.Privileges[0].Luid)==0{return Err(err())}
    p.Privileges[0].Attributes=SE_PRIVILEGE_ENABLED;
    let mut used=0;
    let ok=AdjustTokenPrivileges(handle,0,&p,size_of_val(&g.1) as _,&mut g.1,&mut used);
    let code=GetLastError();
    if !adjusted(ok,code){
        // A failed call does not produce a valid PreviousState buffer.
        if ok==0{g.1.PrivilegeCount=0;}
        return Err(format!("Windows denied {name} (error {code})."))
    }
    Ok(g)
}}

/// Sort non-overlapping half-open ranges. Their union fits in the 32-bit PFN space.
fn ranges_from(buf:&[u64])->Result<Vec<(u64,u64)>,String>{
    let n=buf.get(1).copied().unwrap_or(0) as u32 as usize;
    if n==0||n>buf.len().saturating_sub(2)/2{return Err("Ogiltigt antal intervall".into())}
    let mut out=vec![];
    for pair in buf[2..2+n*2].chunks_exact(2){
        let (start,count)=(pair[0],pair[1]);
        if count==0||start.saturating_add(count)>1u64<<32{return Err("Fysiskt intervall utanför stödet".into())}
        out.push((start,count))
    }
    out.sort_unstable();
    if out.windows(2).any(|p|p[0].0+p[0].1>p[1].0){return Err("Överlappande minnesintervall".into())}
    Ok(out)
}

fn num(s:&[u8],i:usize)->u64{u64::from_le_bytes(s[i..i+8].try_into().unwrap())}
fn decode_names(b:&[u8])->Result<HashMap<u64,String>,String>{
    if b.len()<40{return Err("Kort FileInfo-svar".into())}
    let modern=u16::from_le_bytes([b[2],b[3]])>=13;
    let end=num(b,8) as u32 as usize;
    let expected=if modern{40}else{44};
    let mut pos=[expected,if modern{44}else{40}].into_iter().find(|&start|{
        if start>end||end>b.len(){return false}
        let mut p=start;
        while end-p>=12{
            let size=((num(b,p) as u32>>3)&0x0fff_ffff) as usize;
            if size<12||size>end-p{return false}
            p+=size;
        }
        p==end||b[p..end].iter().all(|&x|x==0)
    }).ok_or("Unsupported FileInfo log layout")?;
    if end> b.len()||end<pos||end<40{return Err("Ogiltig logglängd".into())}
    let mut names=HashMap::new();
    let mut volumes=HashMap::new();
    let mut files=vec![];
    let mut text_left=256usize<<20;
    while end-pos>=12{
        let tag=num(b,pos) as u32;
        let size=((tag>>3)&0x0fff_ffff) as usize;
        if size<12||size>end-pos{return Err("Ogiltig FileInfo-post".into())}
        let entry=&b[pos..pos+size];
        pos+=size;
        // On x64 the payload union is aligned to eight bytes.
        let kind=tag&7;
        let offset=match kind{0=>44,2=>56,_=>continue};
        if size<=offset{continue}
        let words:Vec<u16>=entry[offset..].chunks_exact(2)
            .map(|x|u16::from_le_bytes([x[0],x[1]])).take_while(|&x|x!=0).take(32768).collect();
        if words.is_empty(){continue}
        let name=String::from_utf16_lossy(&words);
        if files.len()+volumes.len()>=capacity::MAX_PATHS{
            return Err("FileInfo record limit reached.".into())
        }
        text_left=text_left.checked_sub(name.len()).ok_or("FileInfo text limit reached.")?;
        if kind==2{
            let key=num(entry,24);
            volumes.insert(if modern{key}else{key&0xffffffff},name);
        }else{files.push((num(entry,16),num(entry,24),name))}
    }
    for (key,vol,mut name) in files{
        if let Some(prefix)=volumes.get(&vol){
            if !name.starts_with(r"\Device\")&&!name.starts_with(prefix){
                text_left=text_left.checked_sub(prefix.len()+1).ok_or("FileInfo text limit reached.")?;
                name=format!("{}\\{}",prefix.trim_end_matches('\\'),name.trim_start_matches('\\'));
            }
        }
        names.insert(key,name);
    }
    Ok(names)
}
// Compare the accepted request versions separately from the returned log layout.
// A version mismatch (STATUS_REVISION_MISMATCH on some builds, 0xC0000355
// on others) is not evidence that the file list is empty.
const VERSIONS:[u32;6]=[16,15,14,13,12,17];
const MAX_LOG:usize=512*1024*1024;
fn request_log<F>(mut request:F)->Result<(Vec<u8>,u32),String>
where F:FnMut(u32,&mut[u8])->Result<usize,(u32,usize)>{
    let mut buffer=vec![0u8;4*1024*1024];
    let mut history=Vec::new();
    for version in VERSIONS{
        loop{
            match request(version,&mut buffer){
                Ok(n) if n>=40&&n<=buffer.len()=>{
                    buffer.truncate(n);
                    return Ok((buffer,version))
                }
                Ok(n)=>return Err(format!("FileInfo v{version}: invalid response length {n}")),
                Err((code,needed)) if matches!(code,ERROR_MORE_DATA|ERROR_INSUFFICIENT_BUFFER)=>{
                    let target=if needed>buffer.len(){needed.saturating_add(1024*1024).min(MAX_LOG)}else{(2*buffer.len()).min(MAX_LOG)};
                    if target<=buffer.len()||needed>MAX_LOG{return Err(format!("FileInfo v{version}: log > 512 MiB"))}
                    buffer.try_reserve_exact(target-buffer.len()).map_err(|_|"FileInfo: not enough memory")?;
                    buffer.resize(target,0);
                }
                Err((code,_))=>{
                    history.push(format!("v{version}={code}"));
                    // Only try another known format for layout/version mismatches.
                    if !matches!(code,ERROR_INVALID_PARAMETER|ERROR_REVISION_MISMATCH|643){
                        return Err(format!("FileInfo: {}",history.join(", ")))
                    }
                    break
                }
            }
        }
    }
    Err(format!("FileInfo: {}",history.join(", ")))
}

#[link(name="kernel32")]
extern "system" {fn QueryDosDeviceW(name:*const u16,out:*mut u16,len:u32)->u32;}
fn drive_map()->Vec<(String,String)>{
    let mut result=Vec::new();
    let mut buf=[0u16;4096];
    for drive in 'A'..='Z'{
        let name=format!("{drive}:");
        let n=unsafe{QueryDosDeviceW(w(&name).as_ptr(),buf.as_mut_ptr(),buf.len() as _)};
        if n>1&&n as usize<=buf.len(){
            let path=wide(&buf[..n as usize]);
            if !path.is_empty(){result.push((path,name))}
        }
    }
    result.sort_by_key(|(prefix,_)|std::cmp::Reverse(prefix.len()));
    result
}
fn dos_path(path:&str,drives:&[(String,String)])->Option<String>{
    if let Some(tail)=path.strip_prefix(r"\??\"){return Some(tail.into())}
    for (prefix,drive) in drives{
        if path.get(..prefix.len()).is_some_and(|p|p.eq_ignore_ascii_case(prefix)){
            let tail=&path[prefix.len()..];
            if tail.is_empty()||tail.starts_with('\\'){return Some(format!("{drive}{tail}"))}
        }
    }
    None
}
fn names()->Result<(HashMap<u64,String>,String),String>{unsafe{
    access::require_elevated()?;
    let h=CreateFileW(w(r"\\?\GLOBALROOT\Device\FileInfo").as_ptr(),0x120089,7,null(),3,0,null_mut());
    if h==INVALID_HANDLE_VALUE{return Err(format!("FileInfo: {}",err()))}
    let _guard=DeviceHandle(h);
    // SAFETY: FileInfo is opened synchronously. Each request owns both the
    // fixed input words and the initialized output slice until the call returns.
    let (out,version)=request_log(|version,buffer|{
        let input=[version,3,1];
        let mut used=0;
        if DeviceIoControl(h,0x22000f,input.as_ptr(),12,buffer.as_mut_ptr(),buffer.len() as _,&mut used,null_mut())!=0{
            Ok(used as usize)
        }else{Err((GetLastError(),used as usize))}
    })?;
    let layout=u16::from_le_bytes([out[2],out[3]]);
    let info=format!("FileInfo v{version}, log {layout}");
    let mut map=decode_names(&out).map_err(|e|format!("{info}: {e}"))?;
    drop(out);
    let drives=drive_map();
    for name in map.values_mut(){
        if let Some(p)=dos_path(name,&drives){*name=p}
    }
    Ok((map,info))
}}

pub const TYPES:[&str;16]=["Process Private","Mapped File","Shareable","Page Table","Paged Pool","Nonpaged Pool","System PTE","Session Private","Metafile","AWE","Driver Locked","Kernel Stack","Unused","Large Page","Type 14","Type 15"];
pub const LIST:[&str;8]=["Zeroed","Free","Standby","Modified","Modified No Write","Bad","Active","Transition"];
pub const ORDER:[usize;8]=[6,2,3,4,7,0,1,5];
// PFN auxiliary data is interpreted only for its own usage class.
// Store neither raw kernel pointers nor memory contents in the snapshot.
#[derive(Default)]
struct Metadata{
    process_keys:HashMap<u64,u32>,
    sessions:HashMap<u32,u32>,
    pools:Vec<Allocation>,
}
struct Allocation{base:u64,end:u64,prior_end:u64,nonpaged:bool,tag:u32}
/// Sort once and track preceding ends to avoid assigning an ambiguous tag.
fn allocations(raw:&[u64])->Vec<Allocation>{
    let mut out=Vec::new();
    if raw.is_empty(){return out}
    let count=raw[0] as u32 as usize;
    if count>(raw.len()-1)/3{return out}
    for v in raw[1..].chunks_exact(3).take(count){
        let base=v[0]&!1;
        if base==0||base&4095!=0||v[1]==0{continue}
        let Some(end)=base.checked_add(v[1]) else{continue};
        let tag=v[2] as u32;
        if !valid_tag(tag){continue}
        out.push(Allocation{base,end,prior_end:0,nonpaged:v[0]&1!=0,tag});
    }
    out.sort_unstable_by_key(|r|r.base);
    // A long earlier allocation may span several shorter, nested records.
    let mut limit=0;
    for a in &mut out{a.prior_end=limit;limit=limit.max(a.end)}
    out
}
fn valid_tag(tag:u32)->bool{
    let b=tag.to_le_bytes();
    b.iter().any(u8::is_ascii_graphic)&&b.iter().all(|v|*v==0||*v==32||v.is_ascii_graphic())
}
fn big_pool()->Vec<Allocation>{
    let mut buf=vec![0u64;131072];
    for _ in 0..5{
        let mut used=0;
        let rc=native::query_words(66,&mut buf,&mut used);
        if rc==0{
            if used as usize>buf.len()*8{return vec![]}
            return allocations(&buf[..used as usize/8])
        }
        if !matches!(rc as u32,0xc0000004|0xc0000023){break}
        let n=(buf.len()*2).max(used as usize/8+8192);
        if n>8388608{break}
        buf.resize(n,0);
    }
    Vec::new()
}
// The x64 version 8 private source record is 96 bytes. SessionID
// is the low DWORD at byte 48, distinct from DbInfo.ProcessId.
fn private_sources(raw:&[u64])->Metadata{
    let mut keys=Metadata::default();
    if raw.len()<2||raw[0] as u32!=8{return keys}
    let n=raw[1] as u32 as usize;
    if n>(raw.len()-2)/12{return keys}
    for e in raw[2..].chunks_exact(12).take(n){
        let pid=(e[0]>>32) as u32;
        let key=e[3]&0xffff_ffff_ffff;
        if e[0] as u32==2&&pid!=0&&pid!=u32::MAX{
            if key!=0{keys.process_keys.insert(key,pid);}
            keys.sessions.insert(pid,e[6] as u32);
        }
    }
    keys
}
impl Metadata{
    fn read()->Self{
        let mut sources=vec![0u64;131072];
        sources[0]=8;
        let mut meta=if query(8,&mut sources).is_ok(){private_sources(&sources)}else{Self::default()};
        meta.pools=big_pool();
        meta
    }
    fn tag(&self,address:u64,kind:usize)->u32{
        if !matches!(kind,4|5)||address==0{return 0}
        let page=address&!4095;
        let i=self.pools.partition_point(|a|a.base<=page);
        if i==0{return 0}
        let a=&self.pools[i-1];
        if page>=a.end||a.nonpaged!=(kind==5)||a.prior_end>page{return 0}
        a.tag
    }
}
// 14 bytes/page. aux is a file ID, a four-byte tag or the low 32 bits
// of a user virtual page number. Only private pages use bits 60..62 for its high bits.
// Copy packed fields by value. High PFN bits live in Snapshot::blocks.
#[repr(C, packed(2))]
#[derive(Copy,Clone,Default)]
pub struct Page{pub bits:u64,pub aux:u32,low:u16}
const _:()=assert!(size_of::<Page>()==14);
impl Page{
    pub fn from_fields(aux:u32,bits:u64)->Self{Self{bits,aux,low:0}}
    pub fn file(self)->u32{if self.kind()==1{self.aux}else{0}}
    pub fn pid(self)->u32{if self.kind()==0{self.offset() as u32}else{0}}
    pub fn va(self)->u64{if self.kind()==0{(((self.bits>>60)&7)<<44)|((self.aux as u64)<<12)}else{0}}
    pub fn tag(self)->u32{if matches!(self.kind(),4|5){self.aux}else{0}}
    pub fn tag_text(self)->String{
        let b=self.tag().to_le_bytes();
        String::from_utf8_lossy(&b).trim_end_matches('\0').to_string()
    }
    pub fn bytes(self)->u64{if self.kind()==1{self.offset()<<9}else{0}}
    pub fn valid(self)->bool{
        match self.kind(){
            0=>self.offset()<=u32::MAX as u64,
            1=>self.aux!=0,
            4|5=>self.aux==0||valid_tag(self.aux),
            _=>self.aux==0
        }
    }
    pub fn list(self)->usize{(self.bits as usize>>4)&7}
    pub fn kind(self)->usize{if matches!(self.list(),0|1|5){12}else{self.bits as usize&15}}
    pub fn priority(self)->u64{self.bits>>57&7}
    pub fn offset(self)->u64{self.bits>>9&0xffff_ffff_ffff}
    pub fn image(self)->bool{self.bits>>63!=0}
    pub fn key(self,col:usize)->u64{match col{0=>unreachable!("use Snapshot::pfn for addresses"),1=>self.list() as _,2=>self.kind() as _,3=>self.priority(),4=>self.image() as _,5=>self.bytes(),7=>self.pid() as u64,8=>self.va(),9=>self.tag().swap_bytes() as u64,_=>self.file() as _}}
}
// Sorted, non-overlapping PFNs are checked by ranges_from and storage::decode.
// Thus all pages in a 256 MiB physical block share a single index entry,
// including when addresses inside that block have gaps.
struct Block{first:u32,high:u16}
#[derive(Default)]
pub struct Snapshot{
    blocks:Vec<Block>,
    pub standby_by_priority:[u64;8],
    pub sessions:HashMap<u32,u32>,
    pub owners:HashMap<u32,String>,pub pages:Vec<Page>,pub paths:Vec<String>,by_key:HashMap<u64,u32>,
    pub stats:Vec<[u32;8]>,pub matrix:[[u64;8];16],pub private:HashMap<u32,[u32;8]>,pub warning:String,
}
impl Snapshot{
    pub fn pfn(&self,i:usize)->u32{
        let b=self.blocks.partition_point(|b|(b.first as usize)<=i)-1;
        ((self.blocks[b].high as u32)<<16)|self.pages[i].low as u32
    }
    pub fn find_pfn(&self,pfn:u32)->Option<usize>{
        let b=self.blocks.binary_search_by_key(&((pfn>>16) as u16),|b|b.high).ok()?;
        let start=self.blocks[b].first as usize;
        let end=self.blocks.get(b+1).map_or(self.pages.len(),|b|b.first as usize);
        self.pages[start..end].binary_search_by_key(&(pfn as u16),|p|p.low).ok().map(|n|start+n)
    }
    pub fn pfns(&self)->impl Iterator<Item=u32>+'_{
        self.blocks.iter().enumerate().flat_map(move |(i,b)|{
            let end=self.blocks.get(i+1).map_or(self.pages.len(),|next|next.first as usize);
            self.pages[b.first as usize..end].iter().map(move |p|((b.high as u32)<<16)|p.low as u32)
        })
    }
    #[cfg(test)]
    fn add(&mut self,pfn:u32,bits:u64,key:u64){self.add_with(pfn,bits,key,&Metadata::default())}
    fn add_with(&mut self,pfn:u32,bits:u64,key:u64,meta:&Metadata){
        let mut p=Page::from_fields(0,bits&0x0fff_ffff_ffff_ffff);
        if p.kind()==1{
            p.aux=*self.by_key.entry(key&!1).or_insert_with(||self.stats.len() as u32+1);
            p.bits|=(key&1)<<63;
         }else if p.kind()==0{
            let k=p.offset();
            let pid=meta.process_keys.get(&k).copied().unwrap_or_else(||u32::try_from(k).unwrap_or(0));
            p.bits=(p.bits&0x0e00_0000_0000_01ff)|((pid as u64)<<9);
            if key<1<<47&&key>=4096&&key&4095==0{
                p.aux=(key>>12) as u32;
                p.bits|=(key>>44)<<60;
            }
        }else{
            p.bits&=0x0e00_0000_0000_01ff;
            p.aux=meta.tag(key,p.kind());
        }
        self.record(pfn,p)
    }
    pub fn record(&mut self,pfn:u32,mut p:Page){
        let high=(pfn>>16) as u16;
        p.low=pfn as u16;
        if self.blocks.last().is_none_or(|b|b.high!=high){
            self.blocks.push(Block{first:self.pages.len() as u32,high});
        }
        self.matrix[p.kind()][p.list()]+=1;
        // Count during ingestion so RV03, RV04 and live scans use identical page states.
        if p.list()==2{self.standby_by_priority[p.priority() as usize]+=1;}
        if p.file()!=0{
            if p.file() as usize>self.stats.len(){self.stats.resize(p.file() as usize,[0;8])}
            self.stats[p.file() as usize-1][p.list()]+=1;
        }else if p.kind()==0&&p.offset()>0&&p.offset()<=u32::MAX as u64{
            self.private.entry(p.offset() as u32).or_default()[p.list()]+=1;
        }
        self.pages.push(p)
    }
    fn finish(&mut self,mut names:HashMap<u64,String>,warning:String){
        self.paths=vec![String::new();self.stats.len()+1];
        let mut found=0;
        for (key,id) in self.by_key.drain(){
            self.paths[id as usize]=match names.remove(&key){
                Some(name) if key!=0=>{found+=1;name}
                _=>format!("Unresolved file #{id}")
            };
        }
        self.warning=format!("{found} / {} file IDs resolved. {warning}",self.stats.len());
        self.by_key=HashMap::new();
    }
    pub fn cell(&self,i:usize,j:usize)->String{
        let p=self.pages[i];
        match j{0=>format!("0x{:X}",(self.pfn(i) as u64)<<12),1=>LIST[p.list()].into(),2=>TYPES[p.kind()].into(),
            3=>p.priority().to_string(),4 if p.file()!=0=>if p.image(){"Yes"}else{"No"}.into(),
            5 if p.file()!=0=>format!("0x{:X}",p.bytes()),6=>self.paths[p.file() as usize].clone(),
            7 if p.pid()!=0=>self.owners.get(&p.pid()).cloned().unwrap_or_else(||format!("PID {}",p.pid())),
            8 if p.va()!=0=>format!("0x{:X}",p.va()),9 if p.tag()!=0=>p.tag_text(),_=>String::new()}
    }
}
// PF_PFN_PRIO_REQUEST has a 16-byte header and 22 pointer-sized counters.
// Send bounded, consecutive batches. Reject a short or reordered reply so that
// the block index and address search never receive inconsistent PFNs.
const HEADER:usize=24;
const BATCH:usize=65_536;
fn scan_range(s:&mut Snapshot,meta:&Metadata,start:u64,count:u64,
              mut read:impl FnMut(&mut [u64])->Result<(),String>)->Result<(),String>{
    if count==0 || start.saturating_add(count)>1u64<<32{
        return Err("PFN range exceeds the address space.".into())
    }
    let mut data=vec![0u64;HEADER+BATCH.min(count as usize)*3];
    for offset in (0..count).step_by(BATCH){
        let n=(count-offset).min(BATCH as u64) as usize;
        let block=&mut data[..HEADER+n*3];
        block.fill(0);block[0]=1;block[1]=n as u64;
        for i in 0..n{block[HEADER+3*i+1]=start+offset+i as u64}
        read(block)?;
        if block[1]!=n as u64{return Err("Incomplete PFN reply.".into())}
        for (i,r) in block[HEADER..].chunks_exact(3).enumerate(){
            if r[1]!=start+offset+i as u64{return Err("Unexpected PFN order.".into())}
            s.add_with(r[1] as u32,r[0],r[2],meta);
        }
        if s.private.len()>capacity::MAX_OWNERS || s.stats.len()>=capacity::MAX_PATHS{
            return Err("Too many file or process IDs for one snapshot.".into())
        }
    }
    Ok(())
}

pub fn scan()->Result<Snapshot,String>{
    let _profile=enable("SeProfileSingleProcessPrivilege")?;
    let _debug=enable("SeDebugPrivilege")?;
    let mut buffer=vec![0u64;65536];
    buffer[0]=2;
    query(17,&mut buffer)?;
    let ranges=ranges_from(&buffer)?;
    let count=ranges.iter().map(|r|r.1).sum::<u64>();
    let mut s=Snapshot::default();
    capacity::reserve_pages(&mut s.pages,count).map_err(|e|e.to_string())?;
    let meta=Metadata::read();
    for (start,count) in ranges {
        scan_range(&mut s,&meta,start,count,|block|query(6,block))?;
    }
    let (map,warning)=match names(){Ok(m)=>m,Err(e)=>(HashMap::new(),e)};
    let pool_note=if meta.pools.is_empty(){"No pool ranges available"}else{"Large allocation tags only"};
    drop(_debug);
    drop(_profile);
    s.sessions=meta.sessions;
    s.finish(map,format!("{warning} | {pool_note}"));
    Ok(s)
}



#[cfg(test)]
pub fn sample()->Snapshot{
    let mut s=Snapshot::default();
    for i in 0..1024{s.add(i,1|(2<<4)|(5<<57)|(i as u64)<<9,17)}
    s.add(1024,1|(6<<4),16);
    s.add(1025,1|(3<<4),20);
    s.add_with(1026,5|(6<<4),0x20000,&Metadata{pools:allocations(&[1,0x20001,4096,u32::from_le_bytes(*b"Demo") as u64]),..Default::default()});
    s.add(1027,(6<<4)|(120<<9),0x4e02000000);
    s.finish(HashMap::from([(16,"X.dll".into()),(20,"Y.dll".into())]),String::new());
    s
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn request_negotiation(){
        for expected in [16,15,14,13,12,17]{
            let mut tried=vec![];
            let (reply,v)=request_log(|version,b|{
                tried.push(version);
                if version!=expected{return Err((643,0))}
                if b.len()<5*1024*1024{return Err((234,5*1024*1024))}
                b[2]=13;Ok(100)
            }).unwrap();
            assert_eq!(v,expected);
            assert_eq!(reply.len(),100);
            assert_eq!(reply[2],13);
            assert_eq!(tried.iter().rev().take(2).copied().collect::<Vec<_>>(),[v,v])
        }
    }
    #[test]fn no_retry_after_access_errors(){
        for code in [ERROR_ACCESS_DENIED,ERROR_PRIVILEGE_NOT_HELD,ERROR_NOT_ALL_ASSIGNED,ERROR_INVALID_HANDLE]{
            let mut n=0;
            let result=request_log(|_,_|{n+=1;Err((code,0))});
            assert!(result.is_err());assert_eq!(n,1);
        }
        let mut calls=0;
        assert!(request_log(|_,_|{calls+=1;Ok(1)}).is_err());
        assert_eq!(calls,1);
    }
    #[test]fn privilege_restore_checks_both_result_and_last_error(){
        assert!(restore_ok(false,||panic!("No change needs restoring")));
        assert!(restore_ok(true,||(1,ERROR_SUCCESS)));
        assert!(!restore_ok(true,||(1,ERROR_NOT_ALL_ASSIGNED)));
        assert!(!restore_ok(true,||(0,ERROR_ACCESS_DENIED)));
        assert!(!restore_ok(true,||(0,ERROR_SUCCESS)));
    }
    #[test]fn diagnostics(){
        let text=request_log(|v,_|Err((if v==16{87}else{643},0))).unwrap_err();
        assert!(text.contains("v16=87")&&text.contains("v12=643"));
        assert!(request_log(|_,_|Err((234,MAX_LOG+1))).is_err());
    }
    #[test]fn drive_boundaries(){
        let drives=vec![(r"\Device\HarddiskVolume1".into(),"C:".into())];
        assert_eq!(dos_path(r"\Device\HarddiskVolume1\Games\A.exe",&drives).unwrap(),r"C:\Games\A.exe");
        assert!(dos_path(r"\Device\HarddiskVolume10\A.exe",&drives).is_none());
    }
    #[test]fn ranges(){
        assert_eq!(size_of::<native::Request>(),32);
        assert_eq!(ranges_from(&[2,2,12,10,1,3]).unwrap(),[(1,3),(12,10)]);
        assert!(ranges_from(&[2,2,1,9,3,7]).is_err());
        assert!(ranges_from(&[2,1,u64::MAX,1]).is_err());
        assert!(ranges_from(&[2,2,1,5]).is_err());
    }
    #[test]fn name_log(){
        let mut b=[0u8;100];
        b[2]=13;b[8]=100;
        b[40..44].copy_from_slice(&(60u32<<3).to_le_bytes());
        b[56]=8;
        b[84]=65;b[86]=246;
        assert_eq!(decode_names(&b).unwrap()[&8],"Aö");
        for i in 0..100{assert!(decode_names(&b[..i]).is_err())}
        b[40..44].fill(0);
        assert!(decode_names(&b).is_err());
    }

    #[test]fn matrix(){
        let s=sample();
        assert_eq!(s.matrix.iter().flatten().sum::<u64>(),1028);
        assert_eq!(s.stats[0][2],1024);
        assert_eq!(s.stats[0][6],1);
        assert_eq!(s.stats[1][3],1);
        assert_eq!(s.private[&120][6],1);
        assert_eq!(s.paths[1],"X.dll");
        assert_eq!(s.cell(4,5),"0x800");
        assert_eq!(s.cell(4,3),"5");
        assert_eq!(s.cell(4,0),"0x4000");
    }
}








pub fn check(pfn:u32)->Result<String,String>{
    let _profile=enable("SeProfileSingleProcessPrivilege")?;
    let _debug=enable("SeDebugPrivilege")?;
    let mut ranges=vec![0u64;65536];
    ranges[0]=2;
    query(17,&mut ranges)?;
    if !ranges_from(&ranges)?.iter().any(|&(first,count)|(first..first+count).contains(&(pfn as u64))){
        return Err("Physical address outside the current RAM ranges.".into())
    }
    let mut data=[0u64;27];
    data[0]=1;data[1]=1;data[25]=pfn as u64;
    query(6,&mut data)?;
    if data[1]!=1||data[25]!=pfn as u64{return Err("Unexpected PFN reply".into())}
    let mut s=Snapshot::default();
    let m=Metadata::read();
    s.add_with(pfn,data[24],data[26],&m);
    if s.pages[0].pid()!=0{s.set_owners(&data::processes()?)}
    Ok(s.summary(0))
}
impl Snapshot{
    pub fn set_owners(&mut self,t:&Table){
        self.owners.clear();
        for r in &t.rows{
            if let Ok(pid)=r[2].parse::<u32>(){
                if pid!=0{self.owners.insert(pid,format!("{} ({pid})",r[0]));}
            }
        }
    }
    pub fn summary(&self,i:usize)->String{
        let mut lines=vec![format!("{} / {} / priority {}",self.cell(i,1),self.cell(i,2),self.cell(i,3))];
        for (j,name) in [(7,"Process"),(8,"Virtual address"),(9,"Pool tag"),(5,"Offset")]{
            let v=self.cell(i,j);
            if !v.is_empty(){lines.push(format!("{name}: {v}"))}
        }
        lines.join("\n")
    }
}


#[cfg(test)]
mod detail_tests{
    use super::*;
    #[test]fn same_physical_address_different_samples(){
        let mut a=Snapshot::default();
        let mut b=Snapshot::default();
        let pfn=0x8177ce;
        let mut processes=Table::new("Process|Session|PID");
        processes.push(["chrome.exe".into(),"1".into(),"7200".into()]);
        a.set_owners(&processes);
        a.add(pfn,6<<4|5<<57|7200<<9,0x4e02000000);
        b.add(pfn,1<<4,0);
        assert_eq!(a.cell(0,0),"0x8177CE000");assert_eq!(a.cell(0,0),b.cell(0,0));
        assert_eq!(a.cell(0,1),"Active");assert_eq!(a.cell(0,2),"Process Private");
        assert_eq!(a.cell(0,7),"chrome.exe (7200)");assert_eq!(a.cell(0,8),"0x4E02000000");
        assert_eq!(a.cell(0,9),"");assert_eq!(b.cell(0,1),"Free");assert_eq!(b.cell(0,2),"Unused");
        for j in 7..10{assert_eq!(b.cell(0,j),"")}
    }
    #[test]fn pool_boundaries(){
        let tag=u32::from_le_bytes(*b"Test");
        let m=Metadata{pools:allocations(&[1,0x8001,8192,tag as u64]),..Default::default()};
        assert_eq!(m.tag(0x8000,5),tag);assert_eq!(m.tag(0x9000,5),tag);
        assert_eq!(m.tag(0xa000,5),0);assert_eq!(m.tag(0x8000,4),0);
        assert_eq!(m.tag(0x8000,0),0);assert!(allocations(&[4,0,0,0]).is_empty());
    }
    #[test]fn legacy_owner_and_high_virtual_address(){
        let mut input=[0u64;14];input[0]=8;input[1]=1;input[2]=2|(1234<<32);input[5]=0xffff8888aa001000;
        let m=private_sources(&input);
        let mut s=Snapshot::default();
        let addr=0x7fff_ff12_3000;
        s.add_with(0x100,6<<4|0x8888aa001000<<9,addr,&m);
        assert_eq!(s.pages[0].pid(),1234);assert_eq!(s.pages[0].va(),addr);
        assert_eq!(s.pages[0].file(),0);assert_eq!(size_of::<Page>(),14);
        s.add(0x101,6<<4|222<<9,0xffff8888aa001000);
        assert_eq!(s.pages[1].va(),0);
    }
}



#[cfg(test)]
mod file_summary_tests{
    use super::*;
    #[test]fn screenshot_page_counts(){
        let mut d=Data::default();
        let s=&mut d.snap;
        let mut names=HashMap::new();
        for (i,(name,standby,dirty)) in [("idx",61,4),("32",44,4),("16",33,2)].into_iter().enumerate(){
            let key=16+i as u64*8;
            let path=format!(r"C:\Windows\Test\iconcache_{name}.db");
            names.insert(key,path.clone());
            names.insert(key+4,path);
            for _ in 0..standby{s.add(s.pages.len() as u32,1|(2<<4),key)}
            for _ in 0..dirty{s.add(s.pages.len() as u32,1|(3<<4),key+4)}
        }
        s.finish(names,String::new());
        d.derive();
        let mut v=View{data:d,tab:5,..Default::default()};
        v.rebuild();
        assert_eq!(v.len(),3);
        assert_eq!(v.table().cols,["Path","Total","Standby","Modified","Modified No-Write","Active"]);
        for (i,(total,standby,modified)) in [(260,244,16),(192,176,16),(140,132,8)].into_iter().enumerate(){
            assert_eq!(v.cell(i,1),kb(total));assert_eq!(v.cell(i,2),kb(standby));assert_eq!(v.cell(i,3),kb(modified));
            assert_eq!(v.cell(i,4),"");assert_eq!(v.cell(i,5),"");
        }
        assert_eq!(v.data.tabs[0].rows[1][4],"40 K");
        v.tab=6;v.rebuild();v.expand(0);v.modified_first();
        assert_eq!(v.children.len(),65);
        for i in 1..=4{assert_eq!(v.cell(i,3),"Modified")}
        assert_eq!(v.cell(5,3),"Standby");
    }
    #[test]fn distinct_page_states(){
        let mut d=Data::default();
        let s=&mut d.snap;
        for (i,kind) in [6,4,3,7,3].into_iter().enumerate(){
            s.add(i as u32,1|(kind<<4),if i<2{16}else{32});
        }
        s.finish(HashMap::new(),String::new());d.derive();
        let mut v=View{data:d,tab:5,sort:Some((3,true)),..Default::default()};
        v.rebuild();
        assert_eq!(v.cell(0,3),"8 K");assert_eq!(v.cell(0,6),"4 K");
        assert_eq!(v.cell(1,3),"0 K");assert_eq!(v.cell(1,4),"4 K");assert_eq!(v.cell(1,5),"4 K");
        v.column=4;v.filter=">0".into();v.rebuild();assert_eq!(v.len(),1);assert_eq!(v.cell(0,3),"8 K");
        v.filter="0".into();v.rebuild();assert_eq!(v.len(),1);assert_eq!(v.cell(0,3),"0 K");
    }
}



#[cfg(test)]
#[test]fn session_source_layout(){
    let mut raw=[0u64;50];raw[0]=8;raw[1]=4;
    for (i,(ty,pid,sid)) in [(2u64,4u64,u32::MAX),(2,1234,0),(2,9876,1),(1,1234,99)].into_iter().enumerate(){
        let base=2+i*12;
        raw[base]=ty|(pid<<32);raw[base+3]=pid;
        raw[base+6]=(0x41424344u64<<32)|sid as u64;
    }
    let m=private_sources(&raw);
    assert_eq!(m.sessions.len(),3);
    assert_eq!(m.sessions[&4],u32::MAX);
    assert_eq!(m.sessions[&1234],0);assert_eq!(m.sessions[&9876],1);
    assert!(private_sources(&raw[..49]).sessions.is_empty());
}

#[cfg(test)]
mod compact_page_tests {
    use super::*;
    #[test]
    fn address_blocks_and_holes(){
        let pfns=[0,1,0xF123,0xFFFF,0x10000,0x10001,0x8177CE,0xFFFF0001,u32::MAX];
        let mut s=Snapshot::default();
        assert_eq!(s.find_pfn(0),None);
        for pfn in pfns{s.add(pfn,6<<4,0x7fff_ffff_f000)}
        assert_eq!(s.pfns().collect::<Vec<_>>(),pfns);
        for (i,pfn) in pfns.into_iter().enumerate(){
            assert_eq!(s.pfn(i),pfn);
            assert_eq!(s.find_pfn(pfn),Some(i));
            assert_eq!(s.cell(i,0),format!("0x{:X}",(pfn as u64)<<12));
            assert_eq!(s.pages[i].va(),0x7fff_ffff_f000)
        }
        for absent in [5,0x10002,0x8177CF,0xFFFF0000]{assert_eq!(s.find_pfn(absent),None)}
    }
    #[test]
    fn full_reference_layout(){
        let ranges=[(1,0x9E),(0x9F,0xA0),(0x100,0x30B93),(0x30B94,0x31603),(0x35BFF,0x35C00),(0x100000,0x8BFC00)];
        let mut s=Snapshot::default();
        s.pages.reserve_exact(8_327_585);
        let all=||ranges.iter().flat_map(|&(a,b)|a..b);
        for pfn in all(){s.record(pfn,Page::from_fields(0,0x62))}
        assert_eq!(s.pages.len(),8_327_585);
        assert!(s.pfns().eq(all()));
        for (i,n) in all().enumerate().step_by(4093){
            assert_eq!(s.pfn(i),n);
            assert_eq!(s.find_pfn(n),Some(i));
        }
        let bytes=s.pages.capacity()*size_of::<Page>()+s.blocks.capacity()*size_of::<Block>();
        assert!(bytes<112*1024*1024);
        eprintln!("page count {} / blocks {} / reserved bytes including block index {}",s.pages.len(),s.blocks.len(),bytes);
    }
}

#[cfg(test)]
#[test]
fn standby_all_priorities_exclude_other_lists(){
    let mut snap=Snapshot::default();
    for priority in 0..8u64{
        for list in 0..8u64{
            for _ in 0..=priority{
                let bits=(priority<<57)|(list<<4)|1;
                snap.add(snap.pages.len() as u32,bits,16);
            }
        }
    }
    assert_eq!(snap.standby_by_priority,[1,2,3,4,5,6,7,8]);
    assert_eq!(snap.matrix[1][2],36);
    assert_eq!(snap.stats[0][2],36);
    assert_eq!(snap.pages.iter().filter(|p|p.list()==2).count(),36);
    let mut d=Data::default();
    snap.finish(HashMap::new(),String::new());
    d.snap=snap;d.derive();
    assert_eq!(d.tabs[0].rows.last().unwrap()[3],"144 K");
    assert_eq!(d.tabs[2].rows.last().unwrap()[1],"144 K");
    assert_eq!(d.tabs[5].rows[0][2],"144 K");
    assert_eq!(d.priority_sum_kib(),Some(144));
}

#[cfg(test)]
#[test]fn nested_allocations_never_guess_a_pool_tag(){
    let t=u32::from_le_bytes(*b"Test") as u64;
    let m=Metadata{pools:allocations(&[3,0x1001,0x8000,t,0x2001,4096,t,0x4001,4096,t]),..Default::default()};
    assert_eq!(m.tag(0x4000,5),0);
    assert_eq!(m.tag(0x1000,5),t as u32);
}

#[cfg(test)]
mod large_tests{
    use super::*;
    #[test]
    fn short_and_reordered_batches_are_rejected(){
        let meta=Metadata::default();
        for index in [1,HEADER+1]{
            let mut s=Snapshot::default();
            let result=scan_range(&mut s,&meta,1<<29,3,|b|{b[index]-=1;Ok(())});
            assert!(result.is_err()&&s.pages.is_empty());
        }
        assert!(scan_range(&mut Snapshot::default(),&meta,u32::MAX as u64,2,|_|panic!()).is_err());
    }
    #[test]
    fn final_batch_at_top_of_pfn_space(){
        let n=BATCH as u64+1;
        let mut s=Snapshot::default();
        let mut sizes=Vec::new();
        scan_range(&mut s,&Metadata::default(),(1u64<<32)-n,n,|b|{
            sizes.push(b[1]);Ok(())
        }).unwrap();
        assert_eq!(sizes,[BATCH as u64,1]);
        assert_eq!(s.pfn(BATCH),u32::MAX);
        assert_eq!(s.find_pfn(u32::MAX),Some(BATCH));
    }
    #[test]
    fn streamed_four_tib(){
        // Process all 2^30 synthetic pages through the production read loop.
        // Reuse a 1 GiB segment's page storage. This tests each PFN and the
        // counter arithmetic without allocating the complete 14 GiB vector.
        let mut s=Snapshot::default();
        let meta=Metadata::default();
        const SEG:u64=1<<18;
        let mut batches=0u64;
        let mut total=0u64;
        for start in (0..capacity::MAX_PAGES).step_by(SEG as usize){
            s.pages.clear();s.blocks.clear();
            scan_range(&mut s,&meta,start,SEG,|block|{
                batches+=1;
                for r in block[HEADER..].chunks_exact_mut(3){
                    r[0]=0x22|((r[1]&7)<<57); // Shareable, Standby
                }
                Ok(())
            }).unwrap();
            assert_eq!(s.pages.len() as u64,SEG);
            assert_eq!(s.pfn(0) as u64,start);
            assert_eq!(s.pfn(s.pages.len()-1) as u64,start+SEG-1);
            total+=s.pages.len() as u64;
        }
        assert_eq!(total,1<<30);
        assert_eq!(batches,16_384);
        assert_eq!(s.matrix[2][2],total);
        assert_eq!(s.standby_by_priority,[total/8;8]);
        assert_eq!(kb(total*4),"4 294 967 296 K");
        eprintln!("synthetic 4 TiB, {total} page records, {batches} batches, {} page slots reused",s.pages.capacity());
    }
}
