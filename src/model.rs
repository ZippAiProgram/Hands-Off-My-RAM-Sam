// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

#![forbid(unsafe_code)]
use super::*;
use system::{Snapshot,ORDER,TYPES,LIST};
pub const HEAD:&str="Physical Address|List|Use|Priority|Image|Offset|File Name|Process|Virtual Address|Pool Tag";
pub fn kb(n:u64)->String{
    let raw=n.to_string();
    let mut out=String::with_capacity(raw.len()+8);
    for (i,c) in raw.chars().enumerate(){if i>0&&(raw.len()-i)%3==0{out.push(' ')}out.push(c)}
    out.push_str(" K");out
}
fn number(s:&str)->Option<i64>{
    if let Some(h)=s.strip_prefix("0x"){return i64::from_str_radix(h,16).ok()}
    s.trim_end_matches(" K").replace(' ',"").parse().ok()
}
#[derive(Default)]
pub struct Table{pub cols:Vec<String>,pub rows:Vec<Vec<String>>,pub note:String}
impl Table{
    pub fn new(s:&str)->Self{Self{cols:s.split('|').map(str::to_owned).collect(),..Default::default()}}
    pub fn push<const N:usize>(&mut self,row:[String;N]){self.rows.push(row.into())}
}
#[derive(Default)]
pub struct Data{
    // Session-local counter observations. Do not mix a saved snapshot with live Windows.
    pub counter_samples: Option<(String,Option<u64>,Option<u64>,u128)>,
    pub file_rows:Vec<usize>,pub tabs:[Table;7],pub snap:Snapshot,pub bars:[u64;8],pub status:String,
}
impl Data{
    pub fn read()->Result<Self,String>{
        let start=Instant::now();
        let stamp=data::timestamp();
        let mut d=Self::default();
        let (counts,priority,bars)=data::basic()?;
        d.tabs[0]=counts;d.tabs[2]=priority;d.bars=bars;
        d.tabs[1]=data::processes()?;
        d.tabs[4]=data::ranges().unwrap_or_else(|e|Table{note:e,..Table::new("Start|End|Size")});
        match system::scan(){
            Ok(s)=>{d.snap=s;d.status=format!("{stamp}  |  {} pages  |  {:.1} ms",d.snap.pages.len(),start.elapsed().as_secs_f64()*1000.)}
            Err(e)=>d.status=format!("Limited • {e}")
        }
        let first=(!d.tabs[2].rows.is_empty()).then_some(d.bars[1]);
        let last=data::standby_now();
        d.counter_samples=Some((stamp,first,last,start.elapsed().as_millis()));
        d.apply_sessions();
        d.derive();Ok(d)
    }
    // Only reconcile live measurements. Saved snapshots retain their original
    // session IDs even if a PID has since been reused.
    fn apply_sessions(&mut self){
        let t=&mut self.tabs[1];
        let mut matched=0;
        for row in &mut t.rows{
            if let Some(&session)=row[2].parse::<u32>().ok().and_then(|pid|self.snap.sessions.get(&pid)){
                row[1]=data::session_text(Some(session));matched+=1;
            }
        }
        let missing=t.rows.iter().filter(|r|r[1]=="–").count();
        t.note=format!("Session: {matched} from memory data, {} from Windows, {missing} unknown. -1 = no session.",t.rows.len()-matched-missing);
    }
    pub fn standby_pages(&self)->Option<u64>{
        (!self.snap.pages.is_empty() || self.tabs[2].rows.iter().any(|r|r.first().is_some_and(|s|s=="Total"))
            || self.bars.iter().any(|&v|v!=0)).then_some(self.bars[1])
    }
    pub fn priority_sum_kib(&self)->Option<u64>{
        (0..8).try_fold(0u64,|acc,i|{
            let label=i.to_string();
            let mut rows=self.tabs[2].rows.iter().filter(|row|row.first()==Some(&label));
            let value=rows.next()?.get(1)?;
            if rows.next().is_some(){return None}
            let raw=u64::try_from(number(value)?).ok()?;
            acc.checked_add(raw)
        })
    }
    pub fn derive(&mut self){
        self.tabs[3]=Table::new(HEAD);
        self.tabs[5]=Table::new("Path|Total|Standby|Modified|Modified No-Write|Active");
        self.file_rows.clear();
        self.tabs[6]=Table::new("Path|Size|Physical Address|List|Offset|Image");
        self.snap.set_owners(&self.tabs[1]);
        let s=&self.snap;
        if s.pages.is_empty(){
            for tab in [3,5,6]{self.tabs[tab].note="Physical pages unavailable in this measurement.".into()}
            return
        }
        self.bars=[0;8];
        let mut t=Table::new("Usage|Total|Active|Standby|Modified|Modified No Write|Transition|Zeroed|Free|Bad");
        for (i,c) in s.matrix.iter().enumerate(){
            let n=c.iter().sum::<u64>();
            if i>=14&&n==0{continue}
            let mut row=vec![TYPES[i].into(),kb(n*4)];
            for (j,&k) in ORDER.iter().enumerate(){
                self.bars[j]+=c[k];
                row.push(if c[k]==0{String::new()}else{kb(c[k]*4)})
            }
            t.rows.push(row)
        }
        let mut row=vec!["Total".into(),kb(s.pages.len() as u64*4)];
        row.extend(self.bars.iter().map(|n|kb(n*4)));t.rows.push(row);
        self.tabs[0]=t;
        // Windows list counters were taken before the scan. Use the actual recorded
        // Standby pages for the eight priority rows and keep Repurposed independent.
        let mut priorities=Table::new("Priority|Standby|Repurposed");
        for (i,pages) in s.standby_by_priority.iter().copied()
            .chain(std::iter::once(s.standby_by_priority.iter().sum::<u64>())).enumerate(){
            let name=if i<8{i.to_string()}else{"Total".to_owned()};
            let reused=self.tabs[2].rows.iter().find(|row|row.first()==Some(&name))
                .and_then(|row|row.get(2)).cloned().unwrap_or_else(||"–".into());
            priorities.push([name,kb(pages*4),reused]);
        }
        priorities.note="Standby from recorded pages. Repurposed is a separate counter.".into();
        self.tabs[2]=priorities;
        for row in &mut self.tabs[1].rows{
            if let Some(c)=row[2].parse::<u32>().ok().and_then(|id|s.private.get(&id)){
                for (j,k) in [6,2,3].into_iter().enumerate(){row[j+3]=kb(c[k] as u64*4)}
            }else{
                // No PFN match. A previous private working-set reading is not a PFN count.
                row[3..6].fill("–".to_owned());
            }
        }
        // The same file can be mapped via more than one kernel file key.
        // Merge only exact, fully qualified paths. Keep ambiguous keys separate.
        let mut known=std::collections::HashMap::<&str,usize>::new();
        let mut groups=Vec::<(&str,[u64;8])>::new();
        self.file_rows.push(usize::MAX); // file ID 0 means no file
        for (i,c) in s.stats.iter().enumerate(){
            let name=s.paths[i+1].as_str();
            let id=if std::path::Path::new(name).is_absolute()||name.starts_with(r"\Device\"){
                *known.entry(name).or_insert(groups.len())
            }else{groups.len()};
            if id==groups.len(){groups.push((name,[0;8]))}
            for (dst,src) in groups[id].1.iter_mut().zip(c){*dst+=*src as u64}
            self.file_rows.push(id);
        }
        let transition=s.matrix[1][7]!=0;
        if transition{self.tabs[5].cols.push("Transition".into())}
        let mut modified=0u64;let mut with_changes=0;
        for (name,c) in groups{
            let mut row=vec![name.to_owned(),kb(c.iter().sum::<u64>()*4)];
            for j in [2,3,4,6]{row.push(kb(c[j]*4))}
            if transition{row.push(kb(c[7]*4))}
            modified+=c[3];with_changes+=usize::from(c[3]!=0);
            self.tabs[5].rows.push(row);
        }
        let check=if modified==s.matrix[1][3]{String::new()}else{format!(" | Mapped File mismatch: {}",kb(s.matrix[1][3]*4))};
        self.tabs[5].note=format!("Modified: {} in {with_changes} rows{check} | {}",kb(modified*4),s.warning);
        self.tabs[6].note=s.warning.clone();
    }
}

#[derive(Default)]
pub struct View{
    pub data:Data,pub tab:usize,pub filter:String,pub column:usize,pub sort:Option<(usize,bool)>,
    pub window:capacity::Window,pub warning:Option<String>,
    pub order:Vec<u32>,pub direct:bool,pub expanded:Option<usize>,pub children:Vec<u32>
}

// File page filters use the actual page fields, not file summary counters.
struct FileFilter {
    col:usize, num:Option<u64>, lists:[bool;8], yes:bool, no:bool,
}
impl FileFilter {
    fn new(col:usize,f:&str)->Self {
        Self{col,num:number(f).and_then(|n|n.try_into().ok()),
             lists:LIST.map(|s|s.to_lowercase().contains(f)),
             yes:"yes".starts_with(f), no:"no".starts_with(f)}
    }
    fn matches(&self,s:&Snapshot,i:usize)->bool{
        let p=s.pages[i];
        if p.file()==0{return false}
        let image=if p.image(){self.yes}else{self.no};
        let address=||self.num.is_some_and(|n|n==(s.pfn(i) as u64)<<12);
        match self.col{
            3=>address(),4=>self.lists[p.list()],5=>self.num==Some(p.bytes()),6=>image,
            0=>address()||self.lists[p.list()]||self.num==Some(p.bytes())||image,
            _=>false,
        }
    }
}
fn file_header_hit(r:&[String],col:usize,f:&str)->bool{
    r[..2].iter().enumerate().any(|(j,x)|(col==0||j+1==col)&&x.to_lowercase().contains(f))
}

// Avoid a full index allocation on a narrow filter. On failure expose no
// partial selection as if it were the complete result.
fn collect_indices(dst:&mut Vec<u32>, source:impl Iterator<Item=u32>, expected:usize)->std::io::Result<()>{
    let result=(||{
        capacity::reserve_indices(dst,expected)?;
        for index in source{
            if dst.len()==dst.capacity(){
                let growth=dst.len().clamp(256,4<<20);
                capacity::reserve_indices(dst,dst.len()+growth)?;
            }
            dst.push(index);
        }
        Ok(())
    })();
    if result.is_err(){*dst=Vec::new()}
    result
}

impl View{
    pub fn replace_data(&mut self,data:Data){
        let reset=self.table().cols!=data.tabs[self.tab].cols;
        // A refresh can shrink the working set substantially. Release old
        // sort buffers before building indices for the new sample.
        if self.order.capacity()>131072{self.order=Vec::new()}
        if self.children.capacity()>131072{self.children=Vec::new()}
        self.data=data;
        if reset{
            self.sort=(self.tab==5).then_some((3,true));
            self.column=0;
            self.filter.clear();
        }
    }
    pub fn table(&self)->&Table{&self.data.tabs[self.tab]}
    pub fn len(&self)->usize{if self.direct{self.data.snap.pages.len()}else{self.order.len()+self.children.len()}}
    pub fn row(&self,i:usize)->(usize,bool){
        if self.direct{
            let reverse=self.sort==Some((0,true));
            return(if reverse{self.len()-1-i}else{i},false)
        }
        let mut n=i;
        if let Some(pos)=self.expanded{
            if i>pos&&i<=pos+self.children.len(){return (self.children[i-pos-1] as usize,true)}
            if i>pos{n-=self.children.len()}
        }
        (self.order[n] as usize,false)
    }
    pub fn cell(&self,i:usize,j:usize)->String{
        if i>=self.len()||j>=self.table().cols.len(){return String::new()}
        let (index,child)=self.row(i);
        match self.tab{
            3=>self.data.snap.cell(index,j),
            5 if j>=2&&j!=3&&self.table().rows[index][j]=="0 K"=>String::new(),
            6 if child=>match j{0=>"      └─".into(),1=>"4 K".into(),_=>self.data.snap.cell(index,[0,0,0,1,5,4][j])},
            6=>match j{0=>format!("{}  {}",if self.expanded==Some(i){"⊟"}else{"⊞"},self.data.tabs[5].rows[index][0]),
                1=>self.data.tabs[5].rows[index][1].clone(),_=>String::new()},
            _=>self.table().rows[index][j].clone()
        }
    }
    pub fn expand(&mut self,i:usize){
        if self.tab!=6||i>=self.len(){return}
        let (index,child)=self.row(i);
        if child{return}
        let pos=if self.expanded.is_some_and(|p|p<i){i-self.children.len()}else{i};
        self.warning=None;
        self.children.clear();
        if self.expanded==Some(pos){self.expanded=None;return}
        self.expanded=Some(pos);
        self.window=capacity::Window::default();
        let f=self.filter.trim().to_lowercase();
        let all=f.is_empty()||file_header_hit(&self.data.tabs[5].rows[index],self.column,&f);
        let filter=FileFilter::new(self.column,&f);
        let s=&self.data.snap;
        let matches=s.pages.iter().enumerate().filter_map(|(n,p)|
            (p.file()!=0&&self.data.file_rows[p.file() as usize]==index&&(all||filter.matches(s,n))).then_some(n as u32));
        if let Err(e)=collect_indices(&mut self.children,matches,0){
            self.warning=Some(e.to_string());self.expanded=None;return
        }
        let (col,desc)=self.sort.filter(|&(j,_)|j>=2).unwrap_or((4,false));
        self.children.sort_unstable_by_key(|&n|{
            let p=s.pages[n as usize];
            let key=match col{2=>n as u64,3=>p.list() as u64,5=>p.image() as u64,_=>p.offset()};
            (if desc{!key}else{key},n)
        })
    }
    pub fn modified_first(&mut self){
        let pages=&self.data.snap.pages;
        // Preserve offset order inside each list without a second full-size sort buffer.
        self.children.sort_unstable_by_key(|&n|{
            let p=pages[n as usize];(p.list()!=3,p.offset(),n)
        });
    }
    pub fn rebuild(&mut self){
        self.window=capacity::Window::default();
        self.warning=None;
        self.expanded=None;self.children.clear();self.order.clear();
        let f=self.filter.trim().to_lowercase();
        let col=self.column;
        self.direct=self.tab==3&&f.is_empty()&&self.sort.is_none_or(|x|x.0==0);
        // Release large filter/sort indices once the view becomes direct again.
        if self.direct || self.tab!=3{
            if self.order.capacity()>131072{self.order=Vec::new()}
        }
        if self.children.capacity()>131072{self.children=Vec::new()}
        if self.direct{return}
        if self.tab==3{
            let s=&self.data.snap;
            if col==1&&!f.is_empty(){
                if let Some(address)=number(&f).filter(|n|*n>=0&&*n%4096==0){
                    if let Ok(pfn)=u32::try_from(address>>12){
                        if let Some(i)=s.find_pfn(pfn){self.order.push(i as u32)}
                    }
                }
                return
            }
            let kinds=TYPES.map(|x|x.to_lowercase().contains(&f));
            let lists=LIST.map(|x|x.to_lowercase().contains(&f));
            let paths:Vec<_>=s.paths.iter().map(|p|p.to_lowercase().contains(&f)).collect();
            let owners:std::collections::HashSet<u32>=s.owners.iter().filter_map(|(&pid,name)|name.to_lowercase().contains(&f).then_some(pid)).collect();
            let num=number(&f).and_then(|x|u64::try_from(x).ok());
            let address_row=num.filter(|n|n%4096==0)
                .and_then(|n|u32::try_from(n>>12).ok()).and_then(|pfn|s.find_pfn(pfn));
            let matches=s.pages.iter().enumerate().filter_map(|(i,&p)|{
                let hit=f.is_empty()||match col{
                    1=>Some(i)==address_row,2=>lists[p.list()],3=>kinds[p.kind()],4=>Some(p.priority())==num,
                    5=>p.file()>0&&if p.image(){"yes"}else{"no"}.starts_with(&f),
                    6=>p.file()>0&&Some(p.bytes())==num,7=>paths[p.file() as usize],
                    8=>p.pid()!=0&&if num.is_some(){Some(p.pid() as u64)==num}else{owners.contains(&p.pid())},
                    9=>p.va()!=0&&Some(p.va())==num,
                    10=>p.tag()!=0&&p.tag_text().to_lowercase().contains(&f),
                    _=>kinds[p.kind()]||lists[p.list()]||paths[p.file() as usize]||Some(i)==address_row
                       ||p.pid()!=0&&(owners.contains(&p.pid())||Some(p.pid() as u64)==num)
                       ||p.va()!=0&&Some(p.va())==num
                       ||p.file()!=0&&(Some(p.bytes())==num||if p.image(){"yes"}else{"no"}.starts_with(&f))
                       ||(!f.starts_with("0x")&&Some(p.priority())==num)||p.tag()!=0&&p.tag_text().to_lowercase().contains(&f)
                };
                hit.then_some(i as u32)
            });
            let expected=if f.is_empty(){s.pages.len()}else{0};
            if let Err(e)=collect_indices(&mut self.order,matches,expected){
                self.warning=Some(e.to_string());return
            }
            if let Some((j,reverse))=self.sort{
                if j==6{self.order.sort_unstable_by_key(|&i|&s.paths[s.pages[i as usize].file() as usize])}
                else if j==7{self.order.sort_unstable_by_key(|&i|s.owners.get(&s.pages[i as usize].pid()))}
                else if j!=0{self.order.sort_unstable_by_key(|&i|s.pages[i as usize].key(j))}
                if reverse{self.order.reverse()}
            }
        }else{
            let rows=&self.data.tabs[self.tab.min(5)].rows;
            let mut matching=Vec::new();
            if self.tab==6 && !f.is_empty() && !matches!(col,1|2) {
                let check=FileFilter::new(col,&f);
                matching.resize(rows.len(),false);
                let s=&self.data.snap;
                for (i,p) in s.pages.iter().enumerate(){
                    if p.file()==0{continue}
                    let group=self.data.file_rows[p.file() as usize];
                    if !matching[group]&&check.matches(s,i){matching[group]=true}
                }
            }
            self.order.extend(rows.iter().enumerate().filter_map(|(i,r)|{
                let hit=if self.tab==6{f.is_empty()||file_header_hit(r,col,&f)||matching.get(i)==Some(&true)}
                else if self.tab==5&&col>1&&col<=r.len()&&f==">0"{r[col-1]!="0 K"}
                else if self.tab==5&&col>1&&col<=r.len()&&f=="0"{r[col-1]=="0 K"}
                else{f.is_empty()||r.iter().enumerate().any(|(j,x)|(col==0||j+1==col)&&x.to_lowercase().contains(&f))};
                hit.then_some(i as u32)
            }));
            if let Some((j,rev))=self.sort{
                if self.tab==6&&j>1{return}
                let total=self.order.last().is_some_and(|&i|rows[i as usize][0]=="Total");
                let len=self.order.len()-total as usize;
                let slice=&mut self.order[..len];
                if j==0&&matches!(self.tab,0|1|5|6){slice.sort_by_key(|&i|&rows[i as usize][j])}
                else{slice.sort_by_cached_key(|&i|number(&rows[i as usize][j]).unwrap_or(-1))}
                if rev{slice.reverse()}
            }
        }
    }
}













#[cfg(test)]
mod session_tests{
    use super::*;
    #[test]fn process_session_by_pid(){
        let mut d=Data::default();
        for (name,pid,orig,reported) in [
            ("System",4,"0",Some(u32::MAX)),("Registry",368,"0",Some(u32::MAX)),
            ("smss.exe",1192,"0",Some(u32::MAX)),("csrss.exe",1700,"–",Some(0)),
            ("csrss.exe",1908,"–",Some(1)),("dwm.exe",2076,"1",None),
            ("fontdrvhost.exe",2012,"–",Some(0)),("fontdrvhost.exe",2064,"–",Some(1)),
            ("dwm.exe",3076,"–",Some(8)),("missing",8080,"–",None)
        ]{
            d.tabs[1].push([name.into(),orig.into(),pid.to_string()]);
            if let Some(s)=reported{d.snap.sessions.insert(pid,s);}
        }
        d.apply_sessions();
        assert_eq!(d.tabs[1].rows.iter().map(|r|r[1].as_str()).collect::<Vec<_>>(),["-1","-1","-1","0","1","1","0","1","8","–"]);
    }
}

#[cfg(test)]
mod standby_tests {
    use super::*;
    #[test]
    fn standby_refreshes_stale_priority_table() {
        let mut d=Data::default();
        d.tabs[2]=Table::new("Priority|Standby|Repurposed");
        d.tabs[2].push(["5".into(),kb(6096),kb(100)]);
        d.tabs[2].push(["Total".into(),kb(6096),kb(100)]);
        d.snap=system::sample();
        d.derive();
        assert_eq!(d.tabs[0].rows.last().unwrap()[3],kb(4096));
        assert_eq!(d.tabs[2].rows.last().unwrap()[1],d.tabs[0].rows.last().unwrap()[3]);
        assert_eq!(d.tabs[2].rows[5][1],kb(4096));
        assert_eq!(d.tabs[2].rows[5][2],kb(100));
        assert_eq!(d.tabs[2].rows[8][2],kb(100));
    }
}

#[cfg(test)]
#[test]
fn standby_missing_is_not_zero_and_real_zero_survives(){
    let mut d=Data::default();
    assert_eq!(d.standby_pages(),None);
    assert_eq!(d.priority_sum_kib(),None);
    d.tabs[2]=Table::new("Priority|Standby|Repurposed");
    for i in 0..8{d.tabs[2].push([i.to_string(),kb(0),kb(4)]);}
    d.tabs[2].push(["Total".to_string(),kb(0),kb(32)]);
    d.derive();
    assert_eq!(d.standby_pages(),Some(0));
    assert_eq!(d.priority_sum_kib(),Some(0));
    assert_eq!(audit::Audit::read(&d).priority,"ok");
}

#[cfg(test)]
mod view_checks{
    use super::*;
    fn demo()->Data{let mut d=Data{snap:system::sample(),..Default::default()};d.derive();d}
    #[test]fn page_columns_use_children(){
        for (col,f,n,expected) in [(3,"0x401000",1,"Y.dll"),(4,"Modified",1,"Y.dll"),
                                    (4,"Standby",1024,"X.dll"),(5,"0x200",1,"X.dll"),(6,"Yes",1024,"X.dll"),(0,"active",1,"X.dll")] {
            let mut v=View{data:demo(),tab:6,column:col,filter:f.into(),..Default::default()};
            v.rebuild();assert_eq!(v.len(),1,"{f}");assert!(v.cell(0,0).contains(expected));
            v.expand(0);assert_eq!(v.children.len(),n);
            if col>0{assert_eq!(v.cell(1,col-1),f)}
        }
    }
    #[test]fn refresh_keeps_compatible_filter_and_drops_invalid_sort(){
        let mut v=View{data:demo(),tab:6,column:4,filter:"Standby".into(),sort:Some((2,true)),..Default::default()};
        v.replace_data(demo());v.rebuild();v.expand(0);
        assert_eq!(v.cell(1,2),"0x3FF000");assert_eq!(v.len(),1025);
        v.tab=0;v.sort=Some((9,false));
        let mut limited=Data::default();limited.tabs[0]=Table::new("Usage|Total");
        limited.tabs[0].push(["Physical".into(),kb(100)]);
        v.replace_data(limited);v.rebuild();
        assert_eq!((v.column,v.sort,v.len()),(0,None,1));assert!(v.filter.is_empty());
    }
    #[test]fn find_virtual_address_from_all_columns(){
        let mut v=View{data:demo(),tab:3,filter:"0x4E02000000".into(),..Default::default()};
        v.rebuild();assert_eq!(v.len(),1);assert_eq!(v.cell(0,8),v.filter);
    }
}

#[test]
fn descending_addresses_do_not_allocate_an_index(){
    let mut v=View{tab:3,sort:Some((0,true)),..Default::default()};
    v.data.snap=system::sample();v.data.derive();v.rebuild();
    assert!(v.direct&&v.order.is_empty());
    assert_eq!(v.cell(0,0),"0x403000");
    assert_eq!(v.cell(1027,0),"0x0");
    v.filter="Standby".into();v.column=2;v.rebuild();
    assert_eq!(v.len(),1024);
    assert_eq!(v.cell(0,0),"0x3FF000");
}
#[test]
fn failed_index_reservation_discards_partial_output(){
    let mut rows=vec![42];
    assert!(collect_indices(&mut rows,std::iter::empty(),usize::MAX).is_err());
    assert!(rows.is_empty());
}
