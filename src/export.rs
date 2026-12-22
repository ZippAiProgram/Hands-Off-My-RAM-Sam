// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! UTF-8 CSV. Encode a row at a time even for large physical page views.
#![forbid(unsafe_code)]
use super::*;
use std::io;
use std::path::Path;

fn field(out:&mut impl Write,s:&str)->io::Result<()>{
    out.write_all(b"\"")?;
    let trimmed=s.trim_start_matches(|c:char|c.is_whitespace()||c.is_control()||c=='\u{feff}');
    if trimmed.starts_with(['=','+','-','@','＝','＋','－','＠']) && s.parse::<i64>().is_err(){
        out.write_all(b"'")?;
    }
    for (i,piece) in s.split('"').enumerate(){
        if i!=0{out.write_all(b"\"\"")?}
        out.write_all(piece.as_bytes())?;
    }
    out.write_all(b"\"")
}
fn row(out:&mut impl Write,len:usize,get:impl Fn(usize)->String)->io::Result<()>{
    for j in 0..len{
        if j>0{out.write_all(b",")?}
        field(out,&get(j))?
    }
    out.write_all(b"\r\n")
}
fn encode(v:&View,out:&mut impl Write,all_pages:bool)->io::Result<()>{
    let cols=&v.table().cols;
    if cols.is_empty(){return Err(io::Error::other("No data loaded"))}
    out.write_all(b"\xef\xbb\xbf")?;
    row(out,cols.len(),|j|cols[j].clone())?;
    if v.tab==6 && all_pages{
        let s=&v.data.snap;
        for (i,p) in s.pages.iter().enumerate(){
            if p.file()!=0{row(out,6,|j|if j==1{"4 K".into()}else{s.cell(i,[6,0,0,1,5,4][j])})?}
        }
    }else{
        for i in 0..v.len(){
            row(out,cols.len(),|j|{
                if v.tab==6 && j==0{
                    let (n,child)=v.row(i);
                    if child{return v.data.snap.cell(n,6)}
                    return v.data.tabs[5].rows[n][0].clone()
                }
                if v.tab==5{return v.table().rows[v.row(i).0][j].clone()}
                v.cell(i,j)
            })?;
        }
    }
    out.flush()
}
pub fn save(v:&View,path:&Path,cli:bool)->io::Result<()>{
    let mode=if cli{files::Mode::New}else{files::Mode::ConfirmedSave};
    files::write(path,mode,|out|encode(v,out,cli))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn quoted_unicode_and_formulas(){
        let mut bytes=Vec::new();
        row(&mut bytes,4,|j|["a,\"å\"\nö","\t=1+1","-1","@calc"][j].into()).unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(),"\"a,\"\"å\"\"\nö\",\"'\t=1+1\",\"-1\",\"'@calc\"\r\n");
    }
    #[test]fn visible_or_flat_file_pages(){
        let mut v=View{tab:6,column:4,filter:"Modified".into(),..Default::default()};
        v.data.snap=system::sample();v.data.derive();v.rebuild();v.expand(0);
        let mut b=Vec::new();encode(&v,&mut b,false).unwrap();
        let text=String::from_utf8(b).unwrap();
        assert_eq!(text.lines().count(),3);assert!(!text.contains("X.dll"));
        assert!(text.contains("\"Y.dll\",\"4 K\",\"0x401000\",\"Modified\""));
        let mut b=Vec::new();encode(&v,&mut b,true).unwrap();
        assert_eq!(String::from_utf8(b).unwrap().lines().count(),1027);
    }
}
