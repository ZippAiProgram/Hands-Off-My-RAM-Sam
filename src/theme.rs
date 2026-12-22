// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Per-window drawing for the UI thread. Only read the current user's preference.
use super::*;
use std::cell::Cell;
use windows_sys::Win32::{
    Graphics::Dwm::{DwmSetWindowAttribute,DWMWA_USE_IMMERSIVE_DARK_MODE},
    System::Registry::*,
    UI::{Accessibility::HIGHCONTRASTW, Shell::{DefSubclassProc,SetWindowSubclass}}
};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Mode{Light,Dark,Contrast}
thread_local!{
    static ACTIVE:Cell<Mode>=const{Cell::new(Mode::Light)};
    static MENU_BRUSH:Cell<HBRUSH>=const{Cell::new(null_mut())};
    #[cfg(test)] pub static TEST_MODE:Cell<Option<Mode>>=const{Cell::new(None)};
}
pub fn mode()->Mode{ACTIVE.with(Cell::get)}
pub fn dark()->bool{mode()==Mode::Dark}
fn preference(high_contrast:bool,light:Option<u32>)->Mode{
    match (high_contrast,light){(true,_)=>Mode::Contrast,(false,Some(0))=>Mode::Dark,_=>Mode::Light}
}
pub unsafe fn detect()->Mode{
    #[cfg(test)]
    if let Some(m)=TEST_MODE.with(Cell::get){return m}
    let mut hc=HIGHCONTRASTW{cbSize:size_of::<HIGHCONTRASTW>() as _,..Default::default()};
    let forced=SystemParametersInfoW(SPI_GETHIGHCONTRAST,hc.cbSize,(&mut hc as *mut HIGHCONTRASTW).cast(),0)!=0&&hc.dwFlags&1!=0;
    if access::win32_only(){return preference(forced,None)}
    let mut value=1u32;
    let mut bytes=4;
    let rc=RegGetValueW(HKEY_CURRENT_USER,w(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
        w("AppsUseLightTheme").as_ptr(),RRF_RT_REG_DWORD,null_mut(),(&mut value as *mut u32).cast(),&mut bytes);
    preference(forced,(rc==0&&bytes==4).then_some(value))
}

// COLORREF values use BGR byte order.
const BASE:u32=0x1e1b19;
const SURFACE:u32=0x272421;
const FIELD:u32=0x35312d;
const EDGE:u32=0x514b44;
const TEXT:u32=0xf5f2ee;
const MUTED:u32=0xd4cdc6;
const ACCENT:u32=0xffbc68;
const HOVER:u32=0x68472c;

pub fn tint(c:u32)->u32{
    let part=(c&0xfcfcfc)>>2;
    if dark(){part+0x1c1917}else{part+0xbebebe}
}
pub unsafe fn prepare(h:HWND){
    let list=GetDlgItem(h,40);
    for (win,kind) in [(SendMessageW(list,LVM_GETHEADER,0,0) as HWND,40),
                       (GetDlgItem(h,21),21),(GetDlgItem(h,24),24),(GetDlgItem(h,106),106)]{
        if !win.is_null(){SetWindowSubclass(win,Some(subclass),1,kind);}
    }
    apply(h,detect());
}
pub unsafe fn apply(h:HWND,new:Mode){
    ACTIVE.with(|c|c.set(new));
    let use_dark=i32::from(dark());
    DwmSetWindowAttribute(h,DWMWA_USE_IMMERSIVE_DARK_MODE as _,(&use_dark as *const i32).cast(),4);
    let list=GetDlgItem(h,40);
    let (bg,fg)=match new{
        Mode::Dark=>(SURFACE,TEXT),
        Mode::Light=>(0xffffff,0x362517),
        Mode::Contrast=>(GetSysColor(COLOR_WINDOW),GetSysColor(COLOR_WINDOWTEXT))
    };
    let explorer=w(if dark(){"DarkMode_Explorer"}else{"Explorer"});
    let input=w(if dark(){"DarkMode_CFD"}else{"CFD"});
    for id in [21,23,24,40,106]{
        let key=if new==Mode::Contrast{null()}else if matches!(id,21|23){input.as_ptr()}else{explorer.as_ptr()};
        SetWindowTheme(GetDlgItem(h,id),key,null());
    }
    for (message,c) in [(LVM_SETBKCOLOR,bg),(LVM_SETTEXTBKCOLOR,bg),(LVM_SETTEXTCOLOR,fg)]{
        SendMessageW(list,message,0,c as isize);
    }
    style_menu(GetMenu(h),true);
    DrawMenuBar(h);
    RedrawWindow(h,null(),null_mut(),RDW_INVALIDATE|RDW_ERASE|RDW_FRAME|RDW_ALLCHILDREN);
}
pub unsafe fn destroy(){
    let brush=MENU_BRUSH.with(|m|m.replace(null_mut()));
    if !brush.is_null(){DeleteObject(brush);}
}
pub unsafe fn background(h:HWND,dc:HDC){
    let mut r=RECT::default();
    GetClientRect(h,&mut r);
    if dark(){block(dc,r,BASE)}else{FillRect(dc,&r,GetSysColorBrush(COLOR_WINDOW));}
}
pub unsafe fn control(dc:HDC,static_label:bool)->isize{
    let bg=if static_label{BASE}else{FIELD};
    SetBkColor(dc,bg);SetTextColor(dc,if static_label{MUTED}else{TEXT});
    SetDCBrushColor(dc,bg);
    GetStockObject(DC_BRUSH) as isize
}
unsafe fn text(dc:HDC,mut rect:RECT,s:&str,flags:u32,color:u32){
    let mut buf=w(s);
    SetBkMode(dc,TRANSPARENT as _);SetTextColor(dc,color);
    DrawTextW(dc,buf.as_mut_ptr(),-1,&mut rect,flags|DT_VCENTER|DT_SINGLELINE|DT_END_ELLIPSIS);
}
unsafe fn outline(dc:HDC,r:&RECT,color:u32){
    SetDCBrushColor(dc,color);FrameRect(dc,r,GetStockObject(DC_BRUSH));
}
#[link(name="user32")]extern "system"{fn GetFocus()->HWND;}
unsafe fn draw_control(h:HWND,dc:HDC,kind:usize){
    let mut area=RECT::default();GetClientRect(h,&mut area);
    let saved=SaveDC(dc);
    let font=SendMessageW(h,WM_GETFONT,0,0) as HFONT;
    if !font.is_null(){SelectObject(dc,font);}
    let focus=GetFocus()==h;
    match kind{
        40=>{
            block(dc,area,FIELD);
            let count=SendMessageW(h,HDM_GETITEMCOUNT,0,0).clamp(0,128) as usize;
            for j in 0..count{
                let mut r=RECT::default();
                if SendMessageW(h,HDM_GETITEMRECT,j,&mut r as *mut _ as _)==0{continue}
                let mut label=[0u16;256];
                let mut item=HDITEMW{mask:HDI_FORMAT|HDI_TEXT,pszText:label.as_mut_ptr(),cchTextMax:256,..Default::default()};
                if SendMessageW(h,HDM_GETITEMW,j,&mut item as *mut _ as _)==0{continue}
                block(dc,RECT{left:r.right-1,..r},EDGE);
                r.left+=6;r.right-=6;
                let align=if item.fmt&HDF_RIGHT!=0{DT_RIGHT}else{DT_LEFT};
                if item.fmt&(HDF_SORTDOWN|HDF_SORTUP)!=0{
                    text(dc,r,if item.fmt&HDF_SORTDOWN!=0{"▼"}else{"▲"},DT_RIGHT,ACCENT);
                    r.right-=16
                }
                if r.right>r.left{text(dc,r,&wide(&label),align|DT_NOPREFIX,TEXT)}
            }
        }
        _=>{
            let mut label=[0u16;256];GetWindowTextW(h,label.as_mut_ptr(),256);
            let pressed=kind!=21&&SendMessageW(h,BM_GETSTATE,0,0)&4!=0;
            block(dc,area,if pressed{HOVER}else{FIELD});
            outline(dc,&area,if focus{ACCENT}else{EDGE});
            if kind==21{
                area.left+=8;area.right-=8;
                text(dc,area,"▾",DT_RIGHT,MUTED);area.right-=18;
                text(dc,area,&wide(&label),DT_LEFT|DT_NOPREFIX,TEXT)
            }else{text(dc,area,&wide(&label),DT_CENTER|DT_NOPREFIX,TEXT)}
        }
    }
    RestoreDC(dc,saved);
}
// Keep the native hit testing, column resizing, keyboard navigation and accessibility.
unsafe extern "system" fn subclass(h:HWND,m:u32,a:usize,b:isize,_id:usize,kind:usize)->isize{
    if kind==21 && m==WM_PRINTCLIENT && mode()==Mode::Light && a!=0{
        let dc=a as HDC;let saved=SaveDC(dc);
        DefSubclassProc(h,m,a,b);
        let mut r=RECT::default();GetClientRect(h,&mut r);
        let mut buf=[0u16;256];GetWindowTextW(h,buf.as_mut_ptr(),256);
        r.left+=5;r.right-=24;r.top+=3;r.bottom-=3;
        let f=SendMessageW(h,WM_GETFONT,0,0) as HFONT;
        if !f.is_null(){SelectObject(dc,f);}
        block(dc,r,GetSysColor(COLOR_WINDOW));
        text(dc,r,&wide(&buf),DT_LEFT|DT_NOPREFIX,GetSysColor(COLOR_WINDOWTEXT));
        RestoreDC(dc,saved);return 0
    }
    if dark(){
        match m{
            WM_ERASEBKGND=>return 1,
            WM_PRINTCLIENT if a!=0=>{draw_control(h,a as HDC,kind);return 0}
            WM_PAINT=>{
                let mut ps=PAINTSTRUCT::default();
                let dc=BeginPaint(h,&mut ps);
                draw_control(h,dc,kind);
                EndPaint(h,&ps);return 0
            }
            WM_SETFOCUS|WM_KILLFOCUS|WM_LBUTTONUP|WM_LBUTTONDOWN|CB_SETCURSEL=>{
                InvalidateRect(h,null(),0);
            }
            _=>{}
        }
    }
    DefSubclassProc(h,m,a,b)
}
pub unsafe fn style_menu(menu:HMENU,bar:bool){
    if menu.is_null(){return}
    let brush=if dark(){MENU_BRUSH.with(|m|{
        if m.get().is_null(){m.set(CreateSolidBrush(BASE))}
        m.get()
    })}else{null_mut()};
    let info=MENUINFO{cbSize:size_of::<MENUINFO>() as _,fMask:MIM_BACKGROUND,hbrBack:brush,..Default::default()};
    SetMenuInfo(menu,&info);
    for pos in 0..GetMenuItemCount(menu){
        let sub=GetSubMenu(menu,pos);
        if !sub.is_null(){style_menu(sub,false)}
        let mut item=MENUITEMINFOW{cbSize:size_of::<MENUITEMINFOW>() as _,fMask:MIIM_FTYPE,..Default::default()};
        if GetMenuItemInfoW(menu,pos as _,1,&mut item)==0||item.fType&MFT_SEPARATOR!=0{continue}
        item.fMask|=MIIM_DATA;
        item.fType=if dark(){item.fType|MFT_OWNERDRAW}else{item.fType&!MFT_OWNERDRAW};
        item.dwItemData=(pos as usize)|if bar{0x10000}else{0};
        SetMenuItemInfoW(menu,pos as _,1,&item);
    }
}
pub unsafe fn measure_menu(item:&mut MEASUREITEMSTRUCT){
    let bar=item.itemData&0x10000!=0;
    item.itemHeight=if bar{24}else{26};
    item.itemWidth=if bar{[36,51,60,42].get(item.itemData&65535).copied().unwrap_or(65)}else{247};
}
pub unsafe fn draw_menu(item:&DRAWITEMSTRUCT){
    let bar=item.itemData&0x10000!=0;
    let mut r=item.rcItem;
    let dc=item.hDC;
    let saved=SaveDC(dc);
    let mut label=[0u16;256];
    let mut mi=MENUITEMINFOW{cbSize:size_of::<MENUITEMINFOW>() as _,fMask:MIIM_STRING,dwTypeData:label.as_mut_ptr(),cch:256,..Default::default()};
    GetMenuItemInfoW(item.hwndItem as HMENU,(item.itemData&65535) as _,1,&mut mi);
    let s=wide(&label);let mut parts=s.split('\t');
    let active=item.itemState&(ODS_HOTLIGHT|ODS_SELECTED)!=0;
    block(dc,r,if active{HOVER}else{BASE});
    let prefix=if item.itemState&ODS_NOACCEL!=0{DT_HIDEPREFIX}else{0};
    if !bar{r.left+=22;r.right-=12}
    let ink=if item.itemState&(ODS_DISABLED|ODS_GRAYED)!=0{0x9b918a}else{TEXT};
    text(dc,r,parts.next().unwrap_or(""),prefix|if bar{DT_CENTER}else{DT_LEFT},ink);
    if let Some(key)=parts.next(){text(dc,r,key,DT_RIGHT,MUTED)}
    RestoreDC(dc,saved);
}


#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn app_preference(){
        assert_eq!(preference(false,Some(0)),Mode::Dark);
        assert_eq!(preference(false,Some(1)),Mode::Light);
        assert_eq!(preference(false,None),Mode::Light);
        assert_eq!(preference(true,Some(0)),Mode::Contrast);
        assert_eq!(preference(true,Some(1)),Mode::Contrast);
    }
    fn brightness(c:u32)->f64{
        let channel=|shift:u32|{
            let x=((c>>shift)&255) as f64/255.;
            if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)}
        };
        0.2126*channel(0)+0.7152*channel(8)+0.0722*channel(16)
    }
    #[test]fn contrast(){
        for m in [Mode::Light,Mode::Dark]{
            ACTIVE.with(|v|v.set(m));
            let fg=if dark(){TEXT}else{0x362517};
            for c in COLORS.into_iter().chain([0xffffff,0x000000,0xececec]){
                let (a,b)=(brightness(fg),brightness(tint(c)));
                assert!((a.max(b)+0.05)/(a.min(b)+0.05)>4.5);
            }
        }
        ACTIVE.with(|v|v.set(Mode::Light));
    }
}
#[cfg(test)]
pub unsafe fn verify_switch(h:HWND){
    let list=GetDlgItem(h,40);
    let initial=mode();
    let before=view(|v|(v.tab,v.filter.clone(),v.len()));
    let data=view(|v|v.data.snap.pages.as_ptr());
    for m in [Mode::Light,Mode::Dark,Mode::Contrast,Mode::Light,Mode::Dark,initial]{
        TEST_MODE.with(|c|c.set(Some(m)));
        SendMessageW(h,WM_SETTINGCHANGE,0,0);
        SendMessageW(h,WM_TIMER,3,0);
        assert_eq!(mode(),m);
        let bg=SendMessageW(list,LVM_GETBKCOLOR,0,0) as u32;
        let fg=SendMessageW(list,LVM_GETTEXTCOLOR,0,0) as u32;
        assert_eq!(bg,match m{Mode::Light=>0xffffff,Mode::Dark=>SURFACE,Mode::Contrast=>GetSysColor(COLOR_WINDOW)});
        assert_ne!(fg,bg);
        assert_eq!(before,view(|v|(v.tab,v.filter.clone(),v.len())));
        assert_eq!(data,view(|v|v.data.snap.pages.as_ptr()));
        let mut buf=[0u16;80];
        let mut info=MENUITEMINFOW{cbSize:size_of::<MENUITEMINFOW>() as _,fMask:MIIM_STRING|MIIM_FTYPE,dwTypeData:buf.as_mut_ptr(),cch:80,..Default::default()};
        assert_ne!(GetMenuItemInfoW(GetMenu(h),0,1,&mut info),0);
        assert_eq!(wide(&buf),"&File");assert_eq!(info.fType&MFT_OWNERDRAW!=0,m==Mode::Dark);
        if dark(){
            let dc=GetDC(h);
            let mem=CreateCompatibleDC(dc);
            let bitmap=CreateCompatibleBitmap(dc,1200,120);
            let old=SelectObject(mem,bitmap);
            for (window,expected) in [(SendMessageW(list,LVM_GETHEADER,0,0) as HWND,FIELD),
                                       (GetDlgItem(h,24),FIELD),(GetDlgItem(h,21),FIELD)]{
                SendMessageW(window,WM_PRINTCLIENT,mem as _,PRF_CLIENT as _);
                let mut rc=RECT::default();GetClientRect(window,&mut rc);
                let x=4;
                assert_eq!(GetPixel(mem,x,4),expected,"control {}",GetDlgCtrlID(window));
            }
            SelectObject(mem,old);DeleteObject(bitmap);DeleteDC(mem);ReleaseDC(h,dc);
        }
    }
    TEST_MODE.with(|c|c.set(None));
}

