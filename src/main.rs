// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

#![windows_subsystem="windows"]
//! UI ownership: Win32 callbacks run on the window thread. Only owned Data
//! crosses the channel. Never hold a RefCell borrow across a reentrant message.
#![deny(unused_must_use, dead_code, unused_imports)]
mod capacity;
mod files;
#[cfg(not(all(windows, target_arch="x86_64")))]
compile_error!("This release requires Windows x64.");
mod audit;
mod empty;
mod export;
mod access;
static INITIAL:std::sync::OnceLock<std::path::PathBuf>=std::sync::OnceLock::new();
mod native;
mod verify;
mod theme;
mod design;
use design::{COLORS,layout};
mod data;
mod system;
mod model;
mod storage;
use model::*;
use data::wide;
use std::{cell::RefCell,ptr::{null,null_mut},time::Instant,io::{Write,},path::PathBuf};
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::*,UI::{Controls::{*,Dialogs::*},WindowsAndMessaging::*}};
fn w(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
fn err()->String{std::io::Error::last_os_error().to_string()}
unsafe fn choose(h:HWND,save:bool,csv:bool)->Option<PathBuf>{
 let mut filename=[0u16;32768];let filter=w(if csv{"CSV (*.csv)\0*.csv\0\0"}else{"Hands Off My RAM, Sam! (*.rvy)\0*.rvy\0\0"});let suffix=if csv{"csv"}else{"rvy"};let ext=w(suffix);
 let mut o=OPENFILENAMEW{lStructSize:size_of::<OPENFILENAMEW>() as _,hwndOwner:h,lpstrFilter:filter.as_ptr(),lpstrFile:filename.as_mut_ptr(),nMaxFile:32768,lpstrDefExt:ext.as_ptr(),Flags:OFN_DONTADDTORECENT|OFN_EXPLORER|OFN_NOCHANGEDIR|OFN_PATHMUSTEXIST|if save{OFN_OVERWRITEPROMPT}else{OFN_FILEMUSTEXIST},..Default::default()};
 let ok=if save{GetSaveFileNameW(&mut o)}else{GetOpenFileNameW(&mut o)};
 if ok==0{return None}
 let path=PathBuf::from(wide(&filename));
 if save&&!path.extension().is_some_and(|x|x.eq_ignore_ascii_case(suffix)){
     msg(h,&format!("Choose a .{suffix} file."));return None
 }
 Some(path)
}

const EMPTY:[&str;5]=["Empty Working Sets","Empty System Working Set","Empty Modified Page List","Empty Standby List","Empty Priority 0 Standby List"];
// Window-thread state. Never hold a UI borrow across a Windows callback.
struct Ui{view:View,last_ok:bool,empty_result:Option<String>,pending:Option<std::sync::mpsc::Receiver<Reply>>,colors:[u32;24],font:HFONT,bold:HFONT,title:HFONT}
thread_local!{static UI:RefCell<Ui>=RefCell::new(Ui{view:View::default(),last_ok:false,empty_result:None,pending:None,colors:COLORS,font:null_mut(),bold:null_mut(),title:null_mut()});}
fn ui<R>(f:impl FnOnce(&mut Ui)->R)->R{UI.with(|s|f(&mut s.borrow_mut()))}
fn view<R>(f:impl FnOnce(&mut View)->R)->R{ui(|s|f(&mut s.view))}
unsafe fn msg(h:HWND,s:&str){MessageBoxW(h,w(s).as_ptr(),w("Hands Off My RAM, Sam!").as_ptr(),MB_OK|MB_ICONINFORMATION);}
unsafe fn status(h:HWND,s:&str){SetWindowTextW(GetDlgItem(h,30),w(s).as_ptr());}
unsafe fn menu(h:HWND){
    let bar=CreateMenu();
    for (name,items) in [
        ("&File",vec![(101,"&Open...\tCtrl+O"),(102,"&Save...\tCtrl+S"),(116,"&Export view as CSV...\tCtrl+E"),(0,""),(103,"&Find\tCtrl+F"),(104,"&Refresh\tF5"),(107,"Check selected page\tF6"),(115,"Check totals\tF9"),(106,"Run as administrator..."),(0,""),(105,"E&xit")]),
        ("&Empty",EMPTY.iter().enumerate().map(|(i,&s)|(110+i,s)).collect()),
        ("&Settings",vec![(120,"&Colors")]),("&Help",vec![(130,"&Usage"),(109,"Windows access\tF8"),(132,"&License / Villkor"),(131,"&About")])
    ]{
        let popup=CreatePopupMenu();
        for (id,text) in items{
            let flags=match id{
                0=>MF_SEPARATOR,
                106 if !access::can_elevate()=>MF_STRING|MF_GRAYED,
                107|110..=114 if !access::can_manage()=>MF_STRING|MF_GRAYED,
                _=>MF_STRING
            };
            AppendMenuW(popup,flags,id,w(text).as_ptr());
        }
        AppendMenuW(bar,MF_POPUP,popup as usize,w(name).as_ptr());
    }
    SetMenu(h,bar);
}
unsafe fn init(h:HWND){
    menu(h);
    let font=design::font(14,400);
    ui(|s|{s.font=font;s.bold=design::font(14,600);s.title=design::font(23,650)});
    let child=|class:&str,title:&str,id:usize,style:u32|{
        let win=CreateWindowExW(0,w(class).as_ptr(),w(title).as_ptr(),WS_CHILD|WS_VISIBLE|style,0,0,0,0,h,id as _,GetModuleHandleW(null()),null());
        SendMessageW(win,WM_SETFONT,font as _,1);win
    };
    for (i,t) in design::VIEWS.iter().enumerate(){
        child("BUTTON",t,design::FIRST+i,WS_TABSTOP|BS_OWNERDRAW as u32);
    }
    child("BUTTON","Refresh   F5",104,WS_TABSTOP|BS_OWNERDRAW as u32);
    let list=child("SysListView32","",40,WS_TABSTOP|WS_BORDER|LVS_REPORT|LVS_OWNERDATA|LVS_SINGLESEL|LVS_SHOWSELALWAYS);
    SendMessageW(list,LVM_SETEXTENDEDLISTVIEWSTYLE,0,(LVS_EX_DOUBLEBUFFER|LVS_EX_FULLROWSELECT|LVS_EX_LABELTIP) as _);


    child("COMBOBOX","",21,CBS_DROPDOWNLIST as u32|WS_VSCROLL|WS_TABSTOP);

    child("EDIT","",23,WS_BORDER|ES_AUTOHSCROLL as u32|WS_TABSTOP);
    SendMessageW(GetDlgItem(h,23),EM_SETCUEBANNER,0,w("Filter rows    Ctrl+F").as_ptr() as _);
    child("BUTTON","Clear",24,WS_TABSTOP);
    child("STATIC","Reading Windows memory counters...",30,0);
    child("BUTTON","Run as administrator...",106,WS_TABSTOP);
    theme::prepare(h);
    layout(h);
}
unsafe fn block(dc:HDC,r:RECT,color:u32){
    let brush=CreateSolidBrush(color);FillRect(dc,&r,brush);DeleteObject(brush);
}
unsafe fn paint(h:HWND){
    let mut ps=PAINTSTRUCT::default();let dc=BeginPaint(h,&mut ps);
    design::draw(h,dc);
    EndPaint(h,&ps);
}
// No view borrow may cross SendMessageW. The native list owns only a window
// into the logical sequence. Convert all selections to global rows first.
unsafe fn count(h:HWND){
    let list=GetDlgItem(h,40);
    let (n,note)=view(|v|{
        let total=v.len();
        v.window=capacity::Window::at(total,v.window.start);
        let win=v.window;
        let note=if let Some(error)=&v.warning{error.clone()}
        else if win.len<total{
            format!("Rows {}–{} of {}  |  Ctrl+PgUp / Ctrl+PgDn  |  {}",win.start+1,win.start+win.len,total,v.data.status)
        }else{
            let suffix=if v.tab==3{&v.data.snap.warning}else{&v.table().note};
            format!("{}  |  {} rows  {}",v.data.status,total,suffix)
        };
        (win.len,note)
    });
    let ok=SendMessageW(list,LVM_SETITEMCOUNT,n,0);
    InvalidateRect(list,null(),1);
    if !ui(|s|s.pending.is_some()){
        if ok==0 && n!=0{status(h,"Windows could not display this list.")}
        else{status(h,&note)}
    }
}

unsafe fn move_window(h:HWND,next:bool){
    let moved=view(|v|{
        let before=v.window.start;
        v.window=v.window.step(v.len(),next);
        before!=v.window.start
    });
    if moved{
        let list=GetDlgItem(h,40);
        SendMessageW(list,LVM_SETITEMCOUNT,0,0);
        count(h);
        SendMessageW(list,LVM_ENSUREVISIBLE,0,0);
    }
}
unsafe fn render(h:HWND,headers:bool){
    view(|v|v.rebuild());
    let l=GetDlgItem(h,40);
    SendMessageW(l,WM_SETREDRAW,0,0);SendMessageW(l,LVM_SETITEMCOUNT,0,0);
    if headers{
        let (tab,titles,col)=view(|v|(v.tab,v.table().cols.clone(),v.column));
        let combo=GetDlgItem(h,21);
        SendMessageW(combo,CB_RESETCONTENT,0,0);
        SendMessageW(combo,CB_ADDSTRING,0,w("All columns").as_ptr() as _);
        while SendMessageW(l,LVM_DELETECOLUMN,0,0)!=0{}
        // Win32 forces a new first column to the left. Insert the numeric
        // Start column second, then remove the temporary leading column.
        if tab==4{
            let dummy=LVCOLUMNW{mask:LVCF_WIDTH,..Default::default()};
            SendMessageW(l,LVM_INSERTCOLUMNW,0,&dummy as *const _ as _);
        }
        for (j,name) in titles.iter().enumerate(){
            let mut title=w(name);
            SendMessageW(combo,CB_ADDSTRING,0,title.as_ptr() as _);
            let mut bounds=RECT::default();
            GetClientRect(h,&mut bounds);
            let extra=(bounds.right-1315).max(0);
            let width=if tab==0 && titles.len()==10{
                let base=[151,100,96,96,96,139,92,90,90,88][j];
                let surplus=(bounds.right-236-2-1038).max(0);
                base+surplus/10+if j==0{surplus%10}else{0}
            }else if tab==0 && titles.len()==2{
                if j==0{(bounds.right-520).clamp(210,400)}else{200}
            }else if tab==3{
                let base=[119,78,120,67,56,89,142,146,126,77][j];
                base+match j{6=>extra/2,7=>extra/3,8=>extra/6,_=>0}
            }else{match (tab,j){(5|6,0)=>415,(0,0)=>177,(1,0)=>206,(1,1|2)|(3,3|4)=>80,
                (6,2)=>136,(0,5)|(5,4)=>155,(5,3)=>112,(4,_)=>112,(5,_)=>92,(6,_)=>90,_=>110}};
            let right=match tab{3=>matches!(j,0|3|5|8),4=>true,6=>matches!(j,1|2|4),_=>j!=0};
            let c=LVCOLUMNW{mask:LVCF_FMT|LVCF_TEXT|LVCF_WIDTH|LVCF_SUBITEM,fmt:if right{LVCFMT_RIGHT}else{LVCFMT_LEFT},pszText:title.as_mut_ptr(),iSubItem:j as _,cx:width,..Default::default()};
            SendMessageW(l,LVM_INSERTCOLUMNW,j+usize::from(tab==4),&c as *const _ as _);
        }
        if tab==4{SendMessageW(l,LVM_DELETECOLUMN,0,0);}
        SendMessageW(combo,CB_SETCURSEL,col,0);layout(h);
    }
    if let Some((cols,sort))=view(|v|(v.tab==5).then_some((v.table().cols.len(),v.sort))){
        let header=SendMessageW(l,LVM_GETHEADER,0,0) as HWND;
        for j in 0..cols{
            let mut item=HDITEMW{mask:HDI_FORMAT,..Default::default()};
            if SendMessageW(header,HDM_GETITEMW,j,&mut item as *mut _ as _)!=0{
                item.fmt&=!(HDF_SORTUP|HDF_SORTDOWN);
                if let Some((i,desc))=sort{if i==j{item.fmt|=if desc{HDF_SORTDOWN}else{HDF_SORTUP}}}
                SendMessageW(header,HDM_SETITEMW,j,&item as *const _ as _);
            }
        }
    }
    count(h);SendMessageW(l,WM_SETREDRAW,1,0);InvalidateRect(l,null(),1);
}
unsafe fn switch(h:HWND,tab:usize){
    if tab>=7{return}
    view(|v|{v.tab=tab;v.sort=(tab==5).then_some((3,true));v.column=0;v.filter.clear()});
    SetWindowTextW(GetDlgItem(h,23),w("").as_ptr());KillTimer(h,2);
    render(h,true)
}
type Reply=Result<Data,String>;
// Only the UI thread owns the receiver. A timer wakes it even if the worker
// disconnects. No pointer or application data crosses a window message.
const POLL:usize=41;
unsafe fn refresh(h:HWND,path:Option<PathBuf>){
    if ui(|s|s.pending.is_some()){return}
    let (sender,receiver)=std::sync::mpsc::sync_channel::<Reply>(1);
    if SetTimer(h,POLL,16,None)==0{
        status(h,"Cannot start refresh timer.");return
    }
    ui(|s|{s.last_ok=false;s.pending=Some(receiver)});
    status(h,"Reading memory data...");
    let task=std::thread::Builder::new().name("memory-reader".into()).spawn(move||{
        let result=match path {
            Some(p)=>storage::open(&p).map_err(|e|e.to_string()),
            None=>Data::read(),
        };
        // Closing the window drops the receiver and any unconsumed result.
        let _=sender.send(result);
    });
    if let Err(e)=task{
        ui(|s|s.pending=None);
        KillTimer(h,POLL);
        status(h,&format!("Cannot start reader: {e}"));
    }
}
fn poll_reply()->Option<Reply>{
    use std::sync::mpsc::TryRecvError;
    ui(|s|{
        let result=match s.pending.as_ref()?.try_recv(){
            Ok(reply)=>reply,
            Err(TryRecvError::Empty)=>return None,
            Err(TryRecvError::Disconnected)=>Err("Reader stopped unexpectedly.".to_string()),
        };
        s.pending=None;
        s.last_ok=result.is_ok();
        Some(result)
    })
}
unsafe fn colors(h:HWND){
    let popup=CreatePopupMenu();
    let mut pt=POINT::default();GetCursorPos(&mut pt);
    for (i,t) in system::TYPES.iter().chain(system::ORDER.iter().map(|&i|&system::LIST[i])).enumerate(){
        if i==16{AppendMenuW(popup,MF_SEPARATOR,0,null());}
        AppendMenuW(popup,MF_STRING,i+1,w(t).as_ptr());
    }
    AppendMenuW(popup,MF_SEPARATOR,0,null());AppendMenuW(popup,MF_STRING,25,w("Restore defaults").as_ptr());
    theme::style_menu(popup,false);
    let id=TrackPopupMenu(popup,TPM_RETURNCMD,pt.x,pt.y,0,h,null()) as usize;DestroyMenu(popup);
    if id==25{ui(|s|s.colors=COLORS)}
    else if (1..=24).contains(&id){
        let mut palette=[0u32;16];
        let mut d=CHOOSECOLORW{lStructSize:size_of::<CHOOSECOLORW>() as _,hwndOwner:h,rgbResult:ui(|s|s.colors[id-1]),lpCustColors:palette.as_mut_ptr(),Flags:CC_RGBINIT|CC_FULLOPEN,..Default::default()};
        if ChooseColorW(&mut d)!=0{let color=d.rgbResult;ui(|s|s.colors[id-1]=color)}
    }
    InvalidateRect(h,null(),1);InvalidateRect(GetDlgItem(h,40),null(),1);
}

#[link(name="user32")] extern "system" {fn SetFocus(h:HWND)->HWND;}
// Only reached from an enabled menu item. Keep the outcome outside Data so it
// cannot be written to a snapshot. Failures leave the current view intact.
unsafe fn run_empty(h:HWND,index:usize,execute:impl FnOnce(usize)->Result<String,String>){
    match execute(index){
        Err(error)=>status(h,&error),
        Ok(report)=>{
            refresh(h,None);
            if ui(|s|s.pending.is_some()){
                status(h,&report);
                ui(|s|s.empty_result=Some(report));
            }else{
                status(h,&format!("{report} | Refresh unavailable"));
            }
        }
    }
}
unsafe fn command(h:HWND,id:usize){
    match id{
        200..=206=>switch(h,id-design::FIRST),
        103=>{SetFocus(GetDlgItem(h,23));SendMessageW(GetDlgItem(h,23),EM_SETSEL,0,-1);}
        105=>{DestroyWindow(h);}
        120=>colors(h),
        109=>msg(h,&access::report()),
        130=>msg(h,"Ctrl+1 to Ctrl+7 select a view. F5 reads live data. Ctrl+F focuses the filter. Choose a column or search by name. Use 0x for hexadecimal addresses. Press Enter in the filter on Page explorer to jump to the address. F6 compares the selected page with a live reading. F9 checks coverage and totals. Ctrl+E exports all filtered rows as CSV. In very large lists Ctrl+PgUp and Ctrl+PgDn change the visible range.\n\nFile usage starts with the largest Modified values. Filter Modified by >0 for nonzero rows. Double-click a Modified cell to see the modified pages first.\n\nClick the plus sign in File pages to expand a file. Double-click File usage to jump to its pages. Click a column title to sort.\n\nFull physical data needs administrator permissions. A dash means unavailable. K = 1,024 bytes. Open and Save use .rvy snapshots. Empty runs immediately on the live system, including while viewing a saved snapshot. Results appear in the status bar."),
        132=>msg(h,include_str!("../NOTICE.txt")),
        131=>msg(h,"Hands Off My RAM, Sam!  •  0.3.8  •  Windows x64\nProject by Luna Karlsson • AI-assisted code\n\nOpen source under GNU GPLv3. See Help > License / Villkor.\nIndependent Rust memory viewer. Unaffiliated with OpenAI, Microsoft or Sysinternals.\n\nPFN and FileInfo interfaces depend on the Windows build."),
        24=>{SetWindowTextW(GetDlgItem(h,23),w("").as_ptr());SendMessageW(GetDlgItem(h,21),CB_SETCURSEL,0,0);KillTimer(h,2);view(|v|{v.filter.clear();v.column=0});render(h,false)}
        _ if ui(|s|s.pending.is_some())=>status(h,"Reading data, please wait..."),
        117|118=>move_window(h,id==118),
        116 if view(|v|v.warning.is_some())=>status(h,"Clear the filter or select another view before export."),
        101=>if let Some(p)=choose(h,false,false){refresh(h,Some(p))},
        102=>if MessageBoxW(h,w("The saved file can include private paths, process IDs and memory addresses in plain text. Save to a trusted location?").as_ptr(),w("Save snapshot").as_ptr(),MB_YESNO|MB_ICONWARNING|MB_DEFBUTTON2)==IDYES {if let Some(p)=choose(h,true,false){
            if let Err(e)=view(|v|storage::save(&v.data,&p)){msg(h,&e.to_string())}else{status(h,"Snapshot saved.")}
        }}
        115=>{let text=view(|v|audit::Audit::read(&v.data).report(&v.data));msg(h,&text)}
        116=>if MessageBoxW(h,w(&format!("Export {} rows from this view? CSV can include private paths, process IDs and addresses. Large exports can take time.",view(|v|v.len()))).as_ptr(),w("Export CSV").as_ptr(),MB_YESNO|MB_ICONWARNING|MB_DEFBUTTON2)==IDYES{
            if let Some(p)=choose(h,true,true){
                status(h,"Exporting CSV...");
                match view(|v|export::save(v,&p,false)){
                    Ok(())=>status(h,"View exported to CSV."),
                    Err(e)=>{status(h,"CSV export failed.");msg(h,&e.to_string())}
                }
            }
        }
        104=>refresh(h,None),
        107|110..=114 if !access::can_manage()=>status(h,"Action unavailable. Press F8 for Windows access details."),
        107=>{
            let selected=SendMessageW(GetDlgItem(h,40),LVM_GETNEXTITEM,usize::MAX,LVNI_SELECTED as _) as usize;
            let info=view(|v|{
                if v.tab!=3||v.len()==0{return None}
                let row=v.window.global(selected).or_else(||(v.len()==1).then_some(0))?;
                let i=v.row(row).0;
                let snap=&v.data.snap;
                Some((snap.pfn(i),snap.summary(i)))
            });
            if let Some((pfn,before))=info{
                match system::check(pfn){
                    Ok(now)=>msg(h,&format!("Physical address 0x{:X}\n\nSnapshot\n{before}\n\nLive check\n{now}\n\nF5 refreshes all rows.",(pfn as u64)<<12)),
                    Err(e)=>msg(h,&e)
                }
            }else{msg(h,"Select one row on Page explorer first.")}
        }
        106 if access::can_elevate()=>{
            use std::os::windows::ffi::OsStrExt;
            let Ok(path)=std::env::current_exe() else{return status(h,"Cannot determine application path.")};
            let Some(folder)=path.parent() else{return status(h,"Cannot determine application folder.")};
            let exe:Vec<u16>=path.as_os_str().encode_wide().chain([0]).collect();
            let dir:Vec<u16>=folder.as_os_str().encode_wide().chain([0]).collect();
            // The elevation request is for this executable only. No snapshot path
            // or other caller-controlled arguments are forwarded.
            let result=windows_sys::Win32::UI::Shell::ShellExecuteW(h,w("runas").as_ptr(),exe.as_ptr(),null(),dir.as_ptr(),SW_SHOW);
            if result as isize<=32{status(h,"Administrator launch cancelled or unavailable. No retry.")}
        }
        106=>status(h,"Elevation unavailable in this session. Press F8 for details."),
        110..=114=>run_empty(h,id-110,empty::execute),
        _=>{}
    }
}
// Truncate only between UTF-16 characters and always leave space for NUL.
fn write_label(dst:&mut [u16],value:&str){
    if dst.is_empty(){return}
    let mut n=0;
    for ch in value.chars(){
        if ch=='\0'||n+ch.len_utf16()>=dst.len(){break}
        n+=ch.encode_utf16(&mut dst[n..]).len();
    }
    dst[n]=0;
}
#[test]
fn bounded_native_text(){
    let mut short=[9;3];write_label(&mut short,"a🌙");
    assert_eq!(short,[97,0,9]);
    let mut fit=[9;4];write_label(&mut fit,"a🌙b");assert_eq!(fit[3],0);
    assert_eq!(wide(&fit),"a🌙");
    write_label(&mut [],"");write_label(&mut short[..1],"x");assert_eq!(short[0],0);
}
unsafe fn goto_address(h:HWND){
    let mut buf=[0u16;64];GetWindowTextW(GetDlgItem(h,23),buf.as_mut_ptr(),64);
    let s=wide(&buf);let hex=s.trim().trim_start_matches("0x").trim_start_matches("0X");
    let Ok(address)=u64::from_str_radix(hex,16)else{return};
    let Ok(pfn)=u32::try_from(address>>12)else{return};
    let Some(row)=view(|v|v.data.snap.find_pfn(pfn))else{status(h,"Address not present in this snapshot.");return};
    view(|v|v.sort=None);command(h,24);
    let row=view(|v|{
        v.window=capacity::Window::at(v.len(),row);
        row-v.window.start
    });
    count(h);
    let list=GetDlgItem(h,40);
    let item=LVITEMW{stateMask:LVIS_SELECTED|LVIS_FOCUSED,state:LVIS_SELECTED|LVIS_FOCUSED,..Default::default()};
    SendMessageW(list,LVM_SETITEMSTATE,row,&item as *const _ as _);
    SendMessageW(list,LVM_ENSUREVISIBLE,row,0);SetFocus(list);
}
// SAFETY: process only native notifications for the expected child; borrow
// control buffers for this callback only, never store them in the model.
unsafe extern "system" fn proc(h:HWND,m:u32,a:usize,b:isize)->isize{
 match m{
 WM_CREATE=>{
    init(h);
    if [21,23,24,30,40,104,106,200,201,202,203,204,205,206].iter().any(|&id|GetDlgItem(h,id).is_null()){return -1}
    refresh(h,INITIAL.get().cloned());
    if !ui(|s|s.pending.is_some()){return -1}
 }
 WM_ACTIVATEAPP if a!=0=>{
    SetTimer(h,3,100,None);
    return DefWindowProcW(h,m,a,b)
 }
 WM_SETTINGCHANGE|WM_THEMECHANGED|WM_SYSCOLORCHANGE|WM_DWMCOLORIZATIONCOLORCHANGED=>{
    SetTimer(h,3,100,None);
    return DefWindowProcW(h,m,a,b)
 }
 WM_ERASEBKGND=>{theme::background(h,a as HDC);return 1}
 WM_CTLCOLORSTATIC if theme::mode()==theme::Mode::Light=>{
    SetBkColor(a as HDC,0xffffff);SetTextColor(a as HDC,0x795b43);return GetStockObject(WHITE_BRUSH) as isize
 }
 WM_CTLCOLORSTATIC|WM_CTLCOLOREDIT|WM_CTLCOLORLISTBOX if theme::dark()=>{
    return theme::control(a as HDC,m==WM_CTLCOLORSTATIC)
 }
 WM_MEASUREITEM if b!=0&&theme::dark()&&a==0=>{
    let item=&mut *(b as *mut MEASUREITEMSTRUCT);
    if item.CtlType==ODT_MENU{theme::measure_menu(item);return 1}
    return DefWindowProcW(h,m,a,b)
 }
 WM_DRAWITEM if b!=0&&matches!(a,104|200..=206)=>{
    let item=&*(b as *const DRAWITEMSTRUCT);
    if item.CtlType==ODT_BUTTON && item.CtlID as usize==a && item.hwndItem==GetDlgItem(h,a as i32){design::button(item);return 1}
    return DefWindowProcW(h,m,a,b)
 }
 WM_DRAWITEM if b!=0&&theme::dark()&&a==0=>{
    let item=&*(b as *const DRAWITEMSTRUCT);
    if item.CtlType==ODT_MENU{theme::draw_menu(item);return 1}
    return DefWindowProcW(h,m,a,b)
 }
 WM_GETMINMAXINFO if b!=0=>{(*(b as *mut MINMAXINFO)).ptMinTrackSize=POINT{x:770,y:460};}
 WM_SIZE=>if a!=SIZE_MINIMIZED as usize{layout(h)},
 WM_PAINT=>paint(h),
 WM_COMMAND=>{
    let id=a&65535;
    if (id==23&&a>>16==EN_CHANGE as usize)||(id==21&&a>>16==CBN_SELCHANGE as usize){SetTimer(h,2,240,None);}
    // Empty commands belong to the menu, never to child control notifications.
    else if a>>16==0 && (b==0||!(110..=114).contains(&id)){command(h,id)}
 }
 WM_TIMER if a!=POLL=>if a==3{
    KillTimer(h,3);
    let next=theme::detect();
    if next!=theme::mode()||next==theme::Mode::Contrast{theme::apply(h,next)}
 }else if a==2{
    KillTimer(h,2);let mut buf=[0u16;2048];GetWindowTextW(GetDlgItem(h,23),buf.as_mut_ptr(),2048);
    let col=SendMessageW(GetDlgItem(h,21),CB_GETCURSEL,0,0).max(0) as usize;
    view(|v|{v.filter=wide(&buf);v.column=col});render(h,false)
 }
 WM_NOTIFY if b==0 || a!=40 || (b as usize)%align_of::<NMHDR>()!=0=>return 0,
 WM_NOTIFY=>{
 let hdr=&*(b as *const NMHDR);
 if hdr.hwndFrom.is_null() || hdr.idFrom!=40 || hdr.hwndFrom!=GetDlgItem(h,hdr.idFrom as i32){return 0}
 if hdr.idFrom==40{match hdr.code{
 LVN_GETDISPINFOW=>{
    let item=&mut (*(b as *mut NMLVDISPINFOW)).item;
    if item.mask&LVIF_TEXT!=0&&item.cchTextMax>0&&!item.pszText.is_null(){
        let value=view(|v|v.window.global(item.iItem as usize)
            .map(|row|v.cell(row,item.iSubItem as usize)).unwrap_or_default());
        // SAFETY: this synchronous notification supplies a writable WCHAR
        // buffer. Limit the borrow to the control's capacity and one field.
        if (item.pszText as usize)%align_of::<u16>()!=0{return 0}
        let size=(item.cchTextMax as usize).min(32768);
        let out=std::slice::from_raw_parts_mut(item.pszText,size);
        write_label(out,&value);
    }
 }
 NM_CUSTOMDRAW=>{
    if theme::mode()==theme::Mode::Contrast{return CDRF_DODEFAULT as _}
    let cd=&mut *(b as *mut NMLVCUSTOMDRAW);
    let stage=cd.nmcd.dwDrawStage;
    if stage==CDDS_PREPAINT{return CDRF_NOTIFYITEMDRAW as _}
    if stage==CDDS_ITEMPREPAINT{return CDRF_NOTIFYSUBITEMDRAW as _}
    if stage==(CDDS_ITEMPREPAINT|CDDS_SUBITEM){
        let i=cd.nmcd.dwItemSpec;let j=cd.iSubItem as usize;
        let tint=ui(|s|{
            let v=&s.view;
            if i>=v.len()||v.tab!=0||v.data.snap.pages.is_empty(){return None}
            let row=v.row(i).0;
            if row+1==v.table().rows.len(){return Some(0xececec)}
            if j==0&&row<16{return Some(s.colors[row])}
            if (2..10).contains(&j){return Some(s.colors[14+j])}
            None
        });
        if let Some(c)=tint{cd.clrTextBk=theme::tint(c);return CDRF_NEWFONT as _}
    }
 }
 LVN_COLUMNCLICK=>{
    let j=(*(b as *const NMLISTVIEW)).iSubItem as usize;
    let expanded=view(|v|if v.tab==6&&j>=2{v.expanded.map(|i|v.order[i])}else{None});
    view(|v|if j<v.table().cols.len(){v.sort=Some((j,match v.sort{Some((k,r)) if k==j=>!r,_=>j>0}))});
    render(h,false);
    if let Some(key)=expanded{view(|v|if let Some(i)=v.order.iter().position(|n|*n==key){v.expand(i)});count(h)}
 }
 NM_CLICK|NM_DBLCLK=>{
    let click=&*(b as *const NMITEMACTIVATE);
    let Some(i)=view(|v|v.window.global(click.iItem as usize))else{return 0};
    if view(|v|i<v.len()&&v.tab==6)&&((hdr.code==NM_CLICK&&click.ptAction.x<36)||(hdr.code==NM_DBLCLK&&click.ptAction.x>=36)){
        view(|v|v.expand(i));count(h)
    }else if hdr.code==NM_DBLCLK&&view(|v|v.tab==5&&i<v.len()){
        let id=view(|v|v.row(i).0);
        let modified=click.iSubItem==3;
        switch(h,6);view(|v|{v.expand(id);if modified{v.modified_first()}});count(h);
        let list=GetDlgItem(h,40);
        let end=view(|v|id+v.children.len().min(4));
        SendMessageW(list,LVM_ENSUREVISIBLE,end,0);SendMessageW(list,LVM_ENSUREVISIBLE,id,0);
    }
 }
 _=>{}
 }}}
 WM_TIMER if a==POLL=>{
    let Some(r)=poll_reply() else{return 0};
    let completed=ui(|s|s.empty_result.take());
    KillTimer(h,POLL);
    match r{
        Ok(data)=>{
            // Preserve a filter typed during a long scan, including the debounce interval.
            let mut buf=[0u16;2048];
            GetWindowTextW(GetDlgItem(h,23),buf.as_mut_ptr(),2048);
            let col=SendMessageW(GetDlgItem(h,21),CB_GETCURSEL,0,0).max(0) as usize;
            let live=data.counter_samples.is_some();
            let text=view(|v|{
                v.filter=wide(&buf);v.column=col;
                v.replace_data(data);
                if !live{v.sort=(v.tab==5).then_some((3,true));v.column=0;v.filter.clear()}
                v.filter.clone()
            });
            SetWindowTextW(GetDlgItem(h,23),w(&text).as_ptr());KillTimer(h,2);render(h,true);
            if let Some(report)=completed{
                let summary=view(|v|v.warning.clone().unwrap_or_else(||v.data.status.clone()));
                status(h,&format!("{report} | {summary}"));
            }
        }
        Err(e)=>{
            if let Some(report)=completed{
                status(h,&format!("{report} | Refresh failed | {e}"));return 0
            }
            let prior=view(|v|!v.data.status.is_empty());
            if prior{status(h,&format!("Showing previous data. {e}"))}else{status(h,&e)}
        }
    }
 }
 WM_NCDESTROY=>{let result=DefWindowProcW(h,m,a,b);theme::destroy();return result}
 WM_DESTROY=>{KillTimer(h,POLL);ui(|s|{s.pending=None;s.empty_result=None});for f in ui(|s|[s.font,s.bold,s.title]){if !f.is_null(){DeleteObject(f);}}PostQuitMessage(0)}
 _=>return DefWindowProcW(h,m,a,b)
 }0
}
// Do not truncate a previous test report or a file with the same name.
fn write_report(path:&std::path::Path,bytes:&[u8])->std::io::Result<()>{
    files::write(path,files::Mode::New,|file|file.write_all(bytes))
}

#[test]
fn report_preserves_an_existing_file(){
    let path=std::env::temp_dir().join(format!("homrs-report-{}-{}.txt",std::process::id(),std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    write_report(&path,b"first").unwrap();
    assert_eq!(write_report(&path,b"second").unwrap_err().kind(),std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(&path).unwrap(),b"first");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn shipped_terms_match_the_build() {
    let notice = include_str!("../NOTICE.txt");
    assert!(notice.contains(env!("CARGO_PKG_VERSION")));
    assert_eq!(env!("CARGO_PKG_LICENSE"), "GPL-3.0-only");
    assert!(notice.contains(env!("CARGO_PKG_LICENSE")));
    assert!(notice.contains("THIRD-PARTY.txt"));
    assert!(notice.contains("WITHOUT ANY WARRANTY"));
    assert!(!notice.contains(char::from(0)));
}

#[test]
fn distribution_includes_gpl_and_dependency_notices() {
    let license = include_str!("../LICENSE");
    assert!(license.contains("GNU GENERAL PUBLIC LICENSE"));
    assert!(license.contains("Version 3, 29 June 2007"));
    assert!(license.contains("END OF TERMS AND CONDITIONS"));
    let third_party = include_str!("../THIRD-PARTY.txt");
    for name in ["windows-sys", "windows-link"] {
        assert!(third_party.contains(name));
    }
}

fn main(){unsafe{
 // Restrict subsequent default DLL searches in this process only.
 if SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)==0{std::process::exit(77)}
 let args=access::args();
 let action=args.first().and_then(|s|s.to_str());
 if action==Some("--open"){
    if !(args.len()==2||args.len()==3&&args[2]=="--smoke"){std::process::exit(2)}
    let _=INITIAL.set(PathBuf::from(&args[1]));
 }
 if action==Some("--check")||action==Some("--export-csv"){
    let csv=action==Some("--export-csv");
    let required=if csv{4}else{3};
    if args.len()!=required{std::process::exit(2)}
    let dest=PathBuf::from(&args[args.len()-1]);
    let suffix=if csv{"csv"}else{"txt"};
    if !dest.extension().is_some_and(|s|s.eq_ignore_ascii_case(suffix)){std::process::exit(2)}
    let Ok(data)=storage::open(&PathBuf::from(&args[1]))else{std::process::exit(1)};
    if csv{
        let Some(n)=args[2].to_str().and_then(|s|s.parse::<usize>().ok()).filter(|n|(1..=7).contains(n))else{std::process::exit(2)};
        let mut v=View{tab:n-1,data,..Default::default()};v.rebuild();
        if export::save(&v,&dest,true).is_err(){std::process::exit(5)}
    }else{
        let check=audit::Audit::read(&data);
        if write_report(&dest,check.report(&data).as_bytes()).is_err(){std::process::exit(5)}
        if check.priority=="mismatch"||check.state=="mismatch"||check.ranges=="different"{std::process::exit(6)}
        if check.state=="unavailable"{std::process::exit(7)}
    }
    return
 }
 if action==Some("--capture"){
    let Some(path)=args.get(1).map(PathBuf::from) else{std::process::exit(2)};
    if args.len()!=2||!path.extension().is_some_and(|s|s.eq_ignore_ascii_case("rvy")){std::process::exit(2)}
    let Ok(data)=Data::read()else{std::process::exit(1)};
    if data.snap.pages.is_empty()||storage::save_new(&data,&path).is_err(){std::process::exit(1)}
    return
 }
 if action==Some("--bench"){
    let mut report=String::new();let mut failed=false;
    for _ in 0..3{
        let start=Instant::now();
        match Data::read(){
            Ok(d)=>report.push_str(&format!("{:.3} ms | {} processes | {} pages | {} file IDs | {} | {}\n",start.elapsed().as_secs_f64()*1000.,d.tabs[1].rows.len(),d.snap.pages.len(),d.snap.stats.len(),d.status,d.snap.warning)),
            Err(e)=>{failed=true;report.push_str(&format!("{e}\n"))}
        }
    }
    if write_report(std::path::Path::new("HandsOffMyRAM-benchmark.txt"),report.as_bytes()).is_err(){std::process::exit(5)} if failed{std::process::exit(6)} return
 }
 if action==Some("--self-trim"){
    use windows_sys::Win32::System::{Threading::GetCurrentProcess,ProcessStatus::*};
    let mut buffer=vec![0u8;16*1024*1024];
    for x in buffer.iter_mut().step_by(4096){std::ptr::write_volatile(x,1)}
    let sample=||{let mut p=PROCESS_MEMORY_COUNTERS::default();
        if GetProcessMemoryInfo(GetCurrentProcess(),&mut p,size_of_val(&p) as _)==0{std::process::exit(3)}p.WorkingSetSize};
    let before=sample();
    let ok=EmptyWorkingSet(GetCurrentProcess());
    let after=sample();
    std::hint::black_box(buffer);
    if write_report(std::path::Path::new("HandsOffMyRAM-self-test.txt"),format!("Self only, EmptyWorkingSet result {ok}, before {before} bytes, after {after} bytes.").as_bytes()).is_err(){std::process::exit(5)}
    if ok==0{std::process::exit(1)}return
 }
 let started=Instant::now();
 let verify=action==Some("--verify");
 InitCommonControls();let class=w("HandsOffMyRAMWindow");let instance=GetModuleHandleW(null());
 let wc=WNDCLASSW{lpfnWndProc:Some(proc),hInstance:instance,lpszClassName:class.as_ptr(),hIcon:LoadIconW(instance,101usize as *const u16),hCursor:LoadCursorW(null_mut(),IDC_ARROW),hbrBackground:null_mut(),..Default::default()};
 if RegisterClassW(&wc)==0{std::process::exit(30)}
 let test=action==Some("--smoke")||INITIAL.get().is_some()&&args.len()==3;
 let mut area=RECT::default();
 let (width,height)=if SystemParametersInfoW(SPI_GETWORKAREA,0,(&mut area as *mut RECT).cast(),0)!=0{
    ((area.right-area.left-24).clamp(770,1310),(area.bottom-area.top-34).clamp(460,740))
 }else{(1100,670)};
 let h=CreateWindowExW(0,class.as_ptr(),w("Hands Off My RAM, Sam!  •  Memory Map  •  Windows x64").as_ptr(),WS_OVERLAPPEDWINDOW|WS_CLIPCHILDREN,CW_USEDEFAULT,CW_USEDEFAULT,width,height,null_mut(),null_mut(),instance,null());
 if h.is_null(){std::process::exit(31)}
 if verify{
    let n=args.get(1).map_or(Some(3),|s|s.to_str()?.parse::<u32>().ok());
    let Some(rounds)=n.filter(|n|(1..=500).contains(n)) else{std::process::exit(2)};
    let result=verify::run(h,rounds,started);
    DestroyWindow(h);
    if result.is_err(){std::process::exit(34)}
    return
 }
 if !test{ShowWindow(h,SW_SHOW);}

 let mut message=MSG::default();
 loop{
    match GetMessageW(&mut message,null_mut(),0,0){
        -1=>std::process::exit(32),
        0 if test=>std::process::exit(33),
        0=>break,
        _=>{}
    }
    if message.message==WM_KEYDOWN{
        if message.wParam==13&&message.hwnd==GetDlgItem(h,23)&&view(|v|v.tab==3&&v.column<=1){goto_address(h);continue}
        #[link(name="user32")]extern "system"{fn GetKeyState(k:i32)->i16;}
        let cmd=if message.wParam==116{104}else if message.wParam==117{107}else if message.wParam==119{109}else if message.wParam==120{115}else if GetKeyState(17)<0{
            match message.wParam{33=>117,34=>118,49..=55=>design::FIRST+message.wParam-49,69=>116,70=>103,79=>101,83=>102,_=>0}
        }else{0};
        if cmd>0{command(h,cmd);continue}
        if message.wParam==9{
            let back=GetKeyState(16)<0;
            if GetKeyState(17)<0{
                switch(h,(view(|v|v.tab)+if back{6}else{1})%7);
            }else{
                let next=GetNextDlgTabItem(h,message.hwnd,i32::from(back));
                if !next.is_null(){SetFocus(next);}
            }
            continue
        }
    }
    TranslateMessage(&message);DispatchMessageW(&message);
    if test && message.message==WM_TIMER && message.wParam==POLL && !ui(|s|s.pending.is_some()){
        if !ui(|s|s.last_ok)||INITIAL.get().is_none()&&view(|v|v.data.tabs[1].rows.is_empty()){std::process::exit(4)}
        if INITIAL.get().is_none() && access::win32_only() && (access::can_manage() || access::can_elevate() ||
            view(|v|!v.data.snap.pages.is_empty() || v.data.standby_pages().is_some() ||
                !v.data.tabs[2].rows.is_empty() || !v.data.tabs[4].rows.is_empty())){
            std::process::exit(35)
        }
        for tab in 0..7{
            switch(h,tab);
            let l=GetDlgItem(h,40);
            let n=SendMessageW(l,LVM_GETITEMCOUNT,0,0);
            if n==0 && INITIAL.get().is_some() && matches!(tab,1|2|4){continue}
            if n==0 && matches!(tab,2|4) && view(|v|!v.table().note.is_empty()){continue}
            if n==0{if !matches!(tab,3|5|6)||view(|v|!v.data.snap.pages.is_empty()){std::process::exit(10+tab as i32)}continue}
            let mut text=[0u16;256];let mut item=LVITEMW{mask:LVIF_TEXT,pszText:text.as_mut_ptr(),cchTextMax:256,..Default::default()};
            SendMessageW(l,LVM_GETITEMW,0,&mut item as *mut _ as _);
            if text[0]==0{std::process::exit(20+tab as i32)}
        }
        DestroyWindow(h);break
    }
 }
}}



#[cfg(test)]
mod tests{
    use super::*;
    fn fixture()->Data{
        let mut d=Data::read().unwrap();
        d.snap=system::sample();d.tabs[1].rows.retain(|r|r[2]!="120");d.tabs[1].push(["Demo.exe","1","120","4 K","0 K","0 K","8 K","4 K","3","1"].map(String::from));d.derive();d
    }
    #[test]fn reply_disconnect_and_stale_timer(){
        let (tx,rx)=std::sync::mpsc::sync_channel(1);
        ui(|s|s.pending=Some(rx));
        assert!(poll_reply().is_none());
        drop(tx);
        assert!(poll_reply().unwrap().is_err());
        assert!(poll_reply().is_none());
        assert!(!ui(|s|s.last_ok));
    }
    #[test]fn standalone_example(){
        let mut d=Data::default();
        d.status="DEMO • Synthetic data only • F5 loads live data".into();
        d.snap=system::sample();
        d.tabs[1]=Table::new("Process|Session|PID|Private|Standby|Modified|Working Set|Private Commit|Page Faults|Threads");
        d.tabs[1].push(["Demo.exe","1","120","4 K","0 K","0 K","8 K","4 K","3","1"].map(String::from));
        d.tabs[2]=Table::new("Priority|Standby|Repurposed");
        for i in 0..8{d.tabs[2].push([i.to_string(),kb(if i==5{4096}else{0}),kb(0)])}
        d.tabs[2].push(["Total".into(),kb(4096),kb(0)]);
        d.tabs[4]=Table::new("Start|End|Size");d.tabs[4].push(["0x0","0x404000","4 112 K"].map(String::from));d.tabs[4].push(["Total","","4 112 K"].map(String::from));
        d.derive();
        let path=std::env::temp_dir().join(format!("HandsOffMyRAM-demo-{}.rvy",std::process::id()));
        storage::save(&d,&path).unwrap();
        let loaded=storage::open(&path).unwrap();
        assert_eq!(loaded.snap.pages.len(),1028);
        assert_eq!(loaded.tabs[4].rows,d.tabs[4].rows);
        std::fs::remove_file(path).unwrap()
    }
    #[test]fn filters_and_tree(){
        let mut v=View{data:fixture(),tab:3,..Default::default()};
        v.rebuild();assert_eq!(v.len(),1028);assert_eq!(v.cell(1027,7),"Demo.exe (120)");assert_eq!(v.cell(1027,9),"");
        for (c,f,n) in [(1,"0x4000",1),(2,"standby",1024),(3,"mapped file",1026),(4,"5",1024),(5,"Yes",1024),(6,"0x800",1),(7,"y.dll",1),(8,"120",1),(8,"demo.exe",1),(9,"0x4e02000000",1),(10,"Demo",1)]{
            v.column=c;v.filter=f.to_string();v.rebuild();assert_eq!(v.len(),n);
        }
        v.filter.clear();v.column=0;v.tab=6;v.rebuild();v.expand(0);
        assert_eq!(v.len(),1027);assert_eq!(v.cell(1,1),"4 K");
        v.expand(1026);assert_eq!(v.len(),3);assert_eq!(v.cell(2,2),"0x401000");
        v.expand(1);assert_eq!(v.len(),2);
        v.tab=5;v.sort=Some((1,false));v.rebuild();assert_eq!(v.cell(0,0),"Y.dll");
        v.tab=0;v.sort=None;v.rebuild();assert_eq!(v.cell(1,3),"4 096 K");
    }
    #[test]fn controls(){unsafe{
        InitCommonControls();
        let class=w("HandsOffMyRAMGuiTest");
        let instance=GetModuleHandleW(null());
        let wc=WNDCLASSW{lpfnWndProc:Some(proc),hInstance:instance,lpszClassName:class.as_ptr(),..Default::default()};
        RegisterClassW(&wc);
        let h=CreateWindowExW(0,class.as_ptr(),class.as_ptr(),WS_OVERLAPPEDWINDOW|WS_CLIPCHILDREN,0,0,1050,650,null_mut(),null_mut(),instance,null());
        assert!(!h.is_null());
        let mut message=MSG::default();
        while ui(|s|s.pending.is_some())&&GetMessageW(&mut message,null_mut(),0,0)>0{DispatchMessageW(&message);}
        // A mock executor tests feedback, refresh and denial without a real Empty.
        let status_text=||{
            let mut buf=[0u16;512];
            GetWindowTextW(GetDlgItem(h,30),buf.as_mut_ptr(),512);
            wide(&buf)
        };
        for index in 0..5{
            let mut calls=0;
            run_empty(h,index,|i|{calls+=1;assert_eq!(i,index);Ok(format!("{} | Accepted",EMPTY[i]))});
            assert_eq!(calls,1);
            assert!(ui(|s|s.pending.is_some()));
            assert!(status_text().starts_with(EMPTY[index]));
            while ui(|s|s.pending.is_some()) && GetMessageW(&mut message,null_mut(),0,0)>0{DispatchMessageW(&message);}
            assert!(status_text().starts_with(EMPTY[index]));
            assert!(ui(|s|s.empty_result.is_none()));
            assert!(!view(|v|v.data.status.contains("Accepted")));
        }
        run_empty(h,1,|_|Err("Windows denied the operation".into()));
        assert!(status_text().contains("denied"));
        assert!(!ui(|s|s.pending.is_some()));
        design::test_drawing(h);
        view(|v|v.data=fixture());
        let bar=GetMenu(h);assert_eq!(GetMenuItemCount(bar),4);
        assert_eq!(GetMenuItemCount(GetSubMenu(bar,1)),5);
        let file_menu=GetSubMenu(bar,0);
        assert_eq!(GetMenuState(file_menu,108,MF_BYCOMMAND),u32::MAX);
        for id in [107,115]{assert_ne!(GetMenuState(file_menu,id,MF_BYCOMMAND),u32::MAX)}
        for id in 110..=114{
            assert_eq!(GetMenuState(GetSubMenu(bar,1),id,MF_BYCOMMAND)&MF_GRAYED!=0,!access::can_manage());
        }
        assert_eq!(GetMenuState(GetSubMenu(bar,0),106,MF_BYCOMMAND)&MF_GRAYED!=0,!access::can_elevate());
        for (i,name) in design::VIEWS.iter().enumerate(){
            let btn=GetDlgItem(h,(design::FIRST+i) as i32);
            assert!(!btn.is_null());let mut buf=[0u16;80];
            GetWindowTextW(btn,buf.as_mut_ptr(),80);assert_eq!(&wide(&buf),name);
            SendMessageW(btn,BM_CLICK,0,0);assert_eq!(view(|v|v.tab),i);
        }
        assert!(!GetDlgItem(h,104).is_null());
        switch(h,0);
        let l=GetDlgItem(h,40);
        // Exercise the real virtual control without allocating a multi-GiB snapshot.
        let test_window=capacity::Window::at(1<<30,1<<29);
        assert_ne!(SendMessageW(l,LVM_SETITEMCOUNT,test_window.len,0),0);
        assert_eq!(SendMessageW(l,LVM_GETITEMCOUNT,0,0),test_window.len as isize);
        SendMessageW(l,LVM_SETITEMCOUNT,0,0);
        for t in 0..7{
            switch(h,t);assert!(SendMessageW(l,LVM_GETITEMCOUNT,0,0)>0);
            let mut text=[0u16;256];let mut item=LVITEMW{mask:LVIF_TEXT,pszText:text.as_mut_ptr(),cchTextMax:256,..Default::default()};
            SendMessageW(l,LVM_GETITEMW,0,&mut item as *mut _ as _);
            assert_ne!(text[0],0);
            if t==4{
                let header=SendMessageW(l,LVM_GETHEADER,0,0) as HWND;
                assert_eq!(SendMessageW(header,HDM_GETITEMCOUNT,0,0),3);
                for j in 0..3{
                    let mut column=LVCOLUMNW{mask:LVCF_FMT|LVCF_SUBITEM,..Default::default()};
                    assert_ne!(SendMessageW(l,LVM_GETCOLUMNW,j,&mut column as *mut _ as _),0);
                    assert_eq!(column.fmt&LVCFMT_RIGHT,LVCFMT_RIGHT,"column {j}");
                    item.iSubItem=j as i32;
                    text.fill(0);
                    SendMessageW(l,LVM_GETITEMW,0,&mut item as *mut _ as _);
                    assert_eq!(String::from_utf16_lossy(&text[..text.iter().position(|&x|x==0).unwrap()]),view(|v|v.cell(0,j)));
                }
            }
            if t==0{paint(h);}
        }
        view(|v|v.expand(0));count(h);assert_eq!(SendMessageW(l,LVM_GETITEMCOUNT,0,0),1027);
        switch(h,3);SetWindowTextW(GetDlgItem(h,23),w("X.dll").as_ptr());SendMessageW(h,WM_TIMER,2,0);
        assert_eq!(SendMessageW(l,LVM_GETITEMCOUNT,0,0),1025);
        theme::verify_switch(h);
        command(h,24);assert_eq!(SendMessageW(l,LVM_GETITEMCOUNT,0,0),1028);
        SetWindowTextW(GetDlgItem(h,23),w("0x4000").as_ptr());goto_address(h);
        assert_eq!(SendMessageW(l,LVM_GETNEXTITEM,usize::MAX,LVNI_SELECTED as _),4);
        SetWindowTextW(GetDlgItem(h,23),w("Standby").as_ptr());
        SendMessageW(GetDlgItem(h,21),CB_SETCURSEL,2,0);
        // Exercise the same command as F5 and close with a read outstanding.
        command(h,104);
        assert!(ui(|s|s.pending.is_some()));
        while ui(|s|s.pending.is_some()) && GetMessageW(&mut message,null_mut(),0,0)>0{DispatchMessageW(&message);}
        assert!(ui(|s|s.last_ok));
        assert!(view(|v|v.column==2&&v.filter=="Standby"));
        refresh(h,Some(PathBuf::from("DEMO.rvy")));
        DestroyWindow(h);
        assert!(ui(|s|s.pending.is_none()));
    }}
}
