// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]
use super::*;
use std::io::{self,Read,BufReader,Error,ErrorKind};
fn invalid()->Error{Error::new(ErrorKind::InvalidData,"Invalid or unsupported .rvy snapshot")}
const TEXT_BUDGET:usize=256<<20;
const TABLES:[(usize,usize,u32);4]=[(0,10,64),(1,10,200000),(2,3,16),(4,3,65536)];
fn text(out:&mut impl Write,s:&str,budget:&mut usize)->io::Result<()>{
    *budget=budget.checked_sub(s.len()).ok_or_else(invalid)?;
    if s.len()>131072 || s.contains('\0'){return Err(invalid())}
    out.write_all(&(s.len() as u32).to_le_bytes())?;out.write_all(s.as_bytes())
}
fn encode(d:&Data,out:&mut impl Write)->io::Result<()>{
    let mut remaining=TEXT_BUDGET;
    capacity::page_count(d.snap.pages.len() as u64)?;
    if d.snap.paths.len()>capacity::MAX_PATHS{return Err(invalid())}
    out.write_all(b"RV04X64\0")?;
    text(out,&d.status,&mut remaining)?;text(out,&d.snap.warning,&mut remaining)?;
    for v in d.bars{out.write_all(&v.to_le_bytes())?}
    for (i,width,max) in TABLES{
        let t=&d.tabs[i];
        if t.rows.len()>max as usize || (t.cols.len()!=width&&!(i==0&&t.cols.len()==2)){return Err(invalid())}
        text(out,&t.cols.join("|"),&mut remaining)?;text(out,&t.note,&mut remaining)?;
        out.write_all(&(t.rows.len() as u32).to_le_bytes())?;
        for row in &t.rows{
            if row.len()!=t.cols.len(){return Err(invalid())}
            for v in row{text(out,v,&mut remaining)?}
        }
    }
    out.write_all(&(d.snap.paths.len() as u32).to_le_bytes())?;
    for p in &d.snap.paths{text(out,p,&mut remaining)?}
    out.write_all(&(d.snap.pages.len() as u32).to_le_bytes())?;
    for (pfn,p) in d.snap.pfns().zip(&d.snap.pages){
        out.write_all(&pfn.to_le_bytes())?;
        out.write_all(&p.aux.to_le_bytes())?;
        out.write_all(&p.bits.to_le_bytes())?;
    }
    out.flush()
}
/// CLI capture never replaces an existing path, even if a concurrent writer
/// creates it between option parsing and encoding.
pub fn save_new(d:&Data,path:&PathBuf)->io::Result<()>{
    files::write(path,files::Mode::New,|out|encode(d,out))
}
pub fn save(d:&Data,path:&PathBuf)->io::Result<()>{
    files::write(path,files::Mode::ConfirmedSave,|out|encode(d,out))
}
fn bytes<const N:usize>(r:&mut impl Read)->io::Result<[u8;N]>{let mut a=[0;N];r.read_exact(&mut a)?;Ok(a)}
fn u32v(r:&mut impl Read)->io::Result<u32>{Ok(u32::from_le_bytes(bytes(r)?))}
fn string(r:&mut impl Read,budget:&mut usize)->io::Result<String>{
    let n=u32v(r)? as usize;
    if n>131072||n>*budget{return Err(invalid())}
    *budget-=n;let mut v=vec![0;n];r.read_exact(&mut v)?;if v.contains(&0){return Err(invalid())}String::from_utf8(v).map_err(|_|invalid())
}
// Both RV03 and RV04 may contain the old inclusive last byte. Only
// convert a range if the saved size confirms the old convention.
fn legacy_range_limit(row:&[String])->Option<u64>{
    let [start,end,size]=row else{return None};
    let address=|s:&str|u64::from_str_radix(s.strip_prefix("0x")?,16).ok();
    let bytes=size.strip_suffix(" K")?.replace(' ',"").parse::<u64>().ok()?.checked_mul(1024)?;
    let limit=address(start)?.checked_add(bytes)?;
    (bytes>0 && address(end)?.checked_add(1)?==limit).then_some(limit)
}
#[cfg(test)]
fn decode(r:&mut &[u8])->io::Result<Data>{
    decode_checked(r,r.len() as u64)
}
fn decode_checked(r:&mut impl Read,file_len:u64)->io::Result<Data>{
    if file_len>capacity::MAX_RVY{return Err(invalid())}
    let r=&mut r.take(file_len);
    let signature=bytes::<8>(r)?;
    let legacy=&signature==b"RV03X64\0";
    if !legacy&&&signature!=b"RV04X64\0"{return Err(invalid())}
    let mut budget=TEXT_BUDGET;
    let mut d=Data::default();
    let saved=string(r,&mut budget)?;
    d.status=format!("Saved  |  {}",saved.trim_start_matches("Saved  |  "));
    d.snap.warning=string(r,&mut budget)?;
    for v in &mut d.bars{*v=u64::from_le_bytes(bytes(r)?);if *v>1<<40{return Err(invalid())}}
    for (i,width,max) in TABLES{
        let mut t=Table::new(&string(r,&mut budget)?);
        if t.cols.len()!=width&&!(i==0&&t.cols.len()==2){return Err(invalid())}
        if t.cols.iter().any(|label|label.len()>256||label.contains('\0')){return Err(invalid())}
        t.note=string(r,&mut budget)?;
        let n=u32v(r)?;if n>max||u64::from(n)*t.cols.len() as u64*4>r.limit(){return Err(invalid())}
        for _ in 0..n{
            let mut row=vec![];
            for _ in &t.cols{row.push(string(r,&mut budget)?)}
            if i==4{
                if let Some(limit)=legacy_range_limit(&row){row[1]=format!("0x{limit:X}")}
            }
            t.rows.push(row)
        }
        d.tabs[i]=t
    }
    let count=u32v(r)?;
    if count as usize>capacity::MAX_PATHS || u64::from(count)*4+4>r.limit(){return Err(invalid())}
    for _ in 0..count{d.snap.paths.push(string(r,&mut budget)?)}
    let n=u32v(r)?;
    // Validate the exact remaining payload before allocating a potentially huge list.
    if n>0&&count==0 || u64::from(n)*capacity::RECORD_BYTES!=r.limit(){return Err(invalid())}
    capacity::reserve_pages(&mut d.snap.pages,u64::from(n))?;
    let mut previous=None;
    for _ in 0..n{
        let pfn=u32v(r)?;
        let p=system::Page::from_fields(u32v(r)?,u64::from_le_bytes(bytes(r)?));
        if !p.valid()||legacy&&p.kind()!=1&&p.aux!=0||p.file()>=count||p.file() as usize>d.snap.stats.len()+1||previous.is_some_and(|x|x>=pfn){return Err(invalid())}
        previous=Some(pfn);
        d.snap.record(pfn,p);
        if d.snap.private.len()>capacity::MAX_OWNERS{return Err(invalid())}
    }
    if r.limit()!=0 || (n>0 && d.snap.stats.len()+1!=count as usize){return Err(invalid())}
    d.derive();Ok(d)
}
pub fn open(path:&PathBuf)->io::Result<Data>{
    let file=files::open(path)?;
    let meta=file.metadata()?;
    decode_checked(&mut BufReader::with_capacity(1024*1024,file),meta.len())
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn stable_rv04_page_payload(){
        let original=include_bytes!("../DEMO.rvy");
        let d=decode(&mut &original[..]).unwrap();
        let size=d.snap.pages.len()*16;
        let mut bytes=Vec::new();
        encode(&d,&mut bytes).unwrap();
        assert_eq!(&bytes[bytes.len()-size..],&original[original.len()-size..]);
        let second=decode(&mut &bytes[..]).unwrap();
        assert_eq!(d.status,second.status);
        for i in 0..d.snap.pages.len(){
            for j in 0..10{assert_eq!(d.snap.cell(i,j),second.snap.cell(i,j))}
        }
    }
    #[test]fn reject_invalid_page_count_and_order(){
        let bytes=include_bytes!("../DEMO.rvy");
        let first=bytes.len()-1028*16;
        let mut bad=bytes.to_vec();
        bad[first-4..first].copy_from_slice(&134217728u32.to_le_bytes());
        assert!(decode(&mut &bad[..]).is_err());
        bad=bytes.to_vec();
        bad[first+16..first+20].copy_from_slice(&0u32.to_le_bytes());
        assert!(decode(&mut &bad[..]).is_err());
        let mut more=bytes.to_vec();
        more.push(0);
        assert!(decode(&mut &more[..]).is_err());
        for len in [0,1,7,8,11,25,first,bytes.len()-1]{
            assert!(decode(&mut &bytes[..len]).is_err());
        }
    }
    #[test]fn capture_does_not_replace(){
        let path=std::env::temp_dir().join(format!("homrs-capture-test-{}.rvy",std::process::id()));
        let mut file=std::fs::File::create_new(&path).unwrap();
        file.write_all(b"unchanged").unwrap();
        drop(file);
        assert!(save_new(&Data::default(),&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(),b"unchanged");
        std::fs::remove_file(path).unwrap();
    }
    #[test]fn rv04_range_conversion_only_once(){
        let mut d=Data::read().unwrap();
        d.tabs[4].rows=vec![vec!["0x100000000".into(),"0x8BFBFFFFF".into(),"32 501 760 K".into()]];
        for _ in 0..2{
            let mut buf=vec![];
            encode(&d,&mut buf).unwrap();
            d=decode(&mut &buf[..]).unwrap();
            assert_eq!(d.tabs[4].rows[0],["0x100000000","0x8BFC00000","32 501 760 K"]);
        }
    }
    #[test]fn roundtrip(){
        let mut d=Data::read().unwrap();
        let mut v=vec![];encode(&d,&mut v).unwrap();
        let restored=decode(&mut &v[..]).unwrap();
        assert_eq!(restored.tabs[2].rows,d.tabs[2].rows);
        assert_eq!(restored.tabs[4].rows,d.tabs[4].rows);
        assert_eq!(restored.tabs[1].rows,d.tabs[1].rows);
        assert!(decode(&mut &v[..v.len()-1]).is_err());
        assert!(decode(&mut &b"not valid"[..]).is_err());
        d.snap=system::sample();d.derive();
        v.clear();encode(&d,&mut v).unwrap();
        let b=decode(&mut &v[..]).unwrap();assert_eq!(b.tabs[5].rows,d.tabs[5].rows);
        assert_eq!(b.snap.pages.len(),d.snap.pages.len());
        assert_eq!(b.snap.cell(1026,9),"Demo");assert_eq!(b.snap.cell(1027,8),"0x4E02000000");
    }
}



#[cfg(test)]
#[test]fn old_demo(){
    let d=decode(&mut &include_bytes!("../DEMO-0.3.2.rvy")[..]).unwrap();
    assert_eq!(d.snap.pages.len(),1028);
    assert_eq!(d.tabs[4].rows[0],["0x0","0x404000","4 112 K"]);
    assert_eq!(d.snap.cell(1027,7),"Demo.exe (120)");
    assert_eq!(d.snap.cell(1027,8),"");
    assert_eq!(d.snap.cell(1027,9),"");
}

#[cfg(test)]
#[test]
fn standby_saved_pages_override_stale_summary_and_never_query_live(){
    for file in [include_bytes!("../DEMO.rvy").as_slice(),include_bytes!("../DEMO-0.3.2.rvy").as_slice()]{
        let mut d=decode(&mut &file[..]).unwrap();
        d.tabs[2].rows[5][1]=kb(2096);
        d.tabs[2].rows[8][1]=kb(2096);
        d.bars[1]=524;
        let mut buf=Vec::new();encode(&d,&mut buf).unwrap();
        let fixed=decode(&mut &buf[..]).unwrap();
        assert_eq!(fixed.standby_pages(),Some(1024));
        assert_eq!(fixed.tabs[2].rows[5][1],kb(4096));
        assert_eq!(fixed.tabs[2].rows[8][1],kb(4096));
        assert_eq!(fixed.tabs[0].rows.last().unwrap()[3],kb(4096));
        assert!(fixed.counter_samples.is_none());
    }
}

#[test]
fn rejects_nul_and_impossible_metadata_before_allocation(){
    let source=include_bytes!("../DEMO.rvy");
    let mut changed=source.to_vec();
    changed[12]=0;
    assert!(decode(&mut &changed[..]).is_err());
    assert!(decode_checked(&mut &source[..],capacity::MAX_RVY+1).is_err());
    let mut chunk=source.to_vec();
    let idx=chunk.len()-1028*16-4;
    chunk[idx..idx+4].copy_from_slice(&(capacity::MAX_PAGES as u32).to_le_bytes());
    assert_eq!(decode(&mut &chunk[..]).err().unwrap().kind(),ErrorKind::InvalidData);
}
#[test]
fn sparse_high_address_roundtrip_uses_full_width(){
    let mut d=decode(&mut &include_bytes!("../DEMO.rvy")[..]).unwrap();
    let frames=[0, (1<<27)-1, 1<<27, (1<<28)+7, (1<<30)-1, u32::MAX];
    let mut snap=system::Snapshot::default();
    snap.paths.push(String::new());
    for id in frames{snap.record(id,system::Page::from_fields(0,0x62))}
    d.snap=snap;d.derive();
    let mut bytes=Vec::new();encode(&d,&mut bytes).unwrap();
    let restored=decode(&mut &bytes[..]).unwrap();
    assert!(restored.snap.pfns().eq(frames));
    assert_eq!(restored.snap.cell(5,0),"0xFFFFFFFF000");
    assert_eq!(restored.snap.find_pfn(u32::MAX),Some(5));
}

#[test]
fn encode_respects_reader_limits(){
    let mut budget=3;
    let mut v=vec![];
    text(&mut v,"abc",&mut budget).unwrap();
    assert!(text(&mut v,"d",&mut budget).is_err());
    let mut d=decode(&mut &include_bytes!("../DEMO.rvy")[..]).unwrap();
    d.tabs[1].rows[0].pop();
    assert!(encode(&d,&mut v).is_err());
}
