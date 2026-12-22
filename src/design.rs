// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! HOMRS navigation and counters. All artwork is drawn by the app or from resource 101.
use super::*;
pub const VIEWS:[&str;7]=["Overview","Processes","Priorities","Page explorer","Address ranges","File usage","File pages"];
pub const FIRST:usize=200;
const WIDTH:i32=178;
const fn rgb(n:u32)->u32{((n&255)<<16)|(n&0xff00)|((n>>16)&255)}
pub const COLORS:[u32;24]=[
 rgb(0x488bdd),rgb(0x35b9aa),rgb(0x9775ce),rgb(0xe4a053),
 rgb(0x75b9c9),rgb(0xe47778),rgb(0x7d92ac),rgb(0x279685),
 rgb(0x5971bf),rgb(0xb0598f),rgb(0x85915c),rgb(0xefbd73),
 rgb(0x759dca),rgb(0x9887b1),rgb(0xc9745f),rgb(0x749997),
 rgb(0x447fd6),rgb(0x18ad99),rgb(0xed9b45),rgb(0xc96a81),
 rgb(0xa185db),rgb(0x9ec5de),rgb(0x82c98b),rgb(0xda535e)];
fn rect(x:i32,y:i32,r:i32,b:i32)->RECT{RECT{left:x,top:y,right:r,bottom:b}}
fn nav_y(i:i32,height:i32)->i32{
 let pitch=((height-152)/7).clamp(29,40);
 82+i*pitch+if i>=5{50}else if i>=3{25}else{0}
}
fn amount(pages:u64)->String{
 if pages==0{return "0 KiB".into()}
 if pages<256{return format!("{} KiB",pages*4)}
 if pages<262144{return format!("{:.1} MiB",pages as f64/256.)}
 format!("{:.2} GiB",pages as f64/262144.)
}
unsafe fn label(dc:HDC,r:RECT,s:&str,font:HFONT,c:u32,flags:u32){
 let mut bounds=r;
 if !font.is_null(){SelectObject(dc,font);}
 SetTextColor(dc,c);SetBkMode(dc,TRANSPARENT as _);
 DrawTextW(dc,w(s).as_mut_ptr(),-1,&mut bounds,DT_NOPREFIX|DT_SINGLELINE|DT_VCENTER|DT_END_ELLIPSIS|flags);
}
pub unsafe fn font(size:i32,weight:i32)->HFONT{
 CreateFontW(-size,0,0,0,weight,0,0,0,1,0,0,5,0,w("Segoe UI").as_ptr())
}
fn contrast()->bool{theme::mode()==theme::Mode::Contrast}
unsafe fn rail()->u32{if contrast(){GetSysColor(COLOR_WINDOW)}else{rgb(0x11253a)}}
unsafe fn fg()->u32{if contrast(){GetSysColor(COLOR_WINDOWTEXT)}else if theme::dark(){rgb(0xeff5fa)}else{rgb(0x142d44)}}
unsafe fn muted()->u32{if contrast(){fg()}else if theme::dark(){rgb(0xb0c3d6)}else{rgb(0x536579)}}
pub unsafe fn layout(h:HWND){
 if GetDlgItem(h,40).is_null(){return}
 let mut r=RECT::default();GetClientRect(h,&mut r);
 let (a,b)=(r.right,r.bottom);
 let place=|id,x,y,width:i32,height:i32|{MoveWindow(GetDlgItem(h,id),x,y,width.max(1),height.max(1),1);};
 for i in 0..7{
   place(FIRST as i32+i,9,nav_y(i,b),WIDTH-18,((b-152)/7).clamp(29,40)-3);
 }
 let x=WIDTH+20;let end=a-20;
 let (tab,bars,limited)=view(|v|(v.tab,v.tab==0&&!v.data.snap.pages.is_empty(),v.data.snap.pages.is_empty()&&matches!(v.tab,0|3|5|6)));
 let top=if tab==0{152}else{102};
 let left=x+if bars{18}else{0};
 place(40,left,top,end-left,b-top-43);
 place(21,x,59,157,330);place(23,x+167,59,end-x-253,26);place(24,end-77,58,77,28);
 place(104,end-116,13,116,32);
 place(106,end-178,b-35,178,28);
 ShowWindow(GetDlgItem(h,106),if limited && access::can_elevate(){SW_SHOWNA}else{SW_HIDE});
 place(30,x,b-30,end-x-if limited&&access::can_elevate(){188}else{0},22);
 InvalidateRect(h,null(),1);
 for id in FIRST..FIRST+7 {InvalidateRect(GetDlgItem(h,id as _),null(),1);}
}
pub unsafe fn button(item:&DRAWITEMSTRUCT){
 let dc=item.hDC;let saved=SaveDC(dc);let r=item.rcItem;
 let id=item.CtlID as usize;
 let (selected,font,bold)=ui(|s|(s.view.tab,s.font,s.bold));
 let nav=id!=104;let on=nav&&id==FIRST+selected;
 let down=item.itemState&ODS_SELECTED!=0;
 let hot=on||down||!nav;
 let (bg,ink,mark)=if contrast(){
  let c=if hot{GetSysColor(COLOR_HIGHLIGHTTEXT)}else{fg()};
  (if hot{GetSysColor(COLOR_HIGHLIGHT)}else{rail()},c,c)
 }else if !nav{
  (if down{rgb(0x20766e)}else{rgb(0x64e5c7)},if down{0xffffff}else{rgb(0x102e34)},0)
 }else if hot{(rgb(0x20435a),0xffffff,rgb(0x60edce))}
 else{(rail(),rgb(0xd0dfed),rgb(0x89a6bf))};
 block(dc,r,bg);
 if nav{
  let i=id-FIRST;
  if on{block(dc,rect(0,0,3,r.bottom),mark);}
  // Each navigation mark is built from simple strokes.
  let cy=r.bottom/2;
  let stroke=|x,y,w,h|block(dc,rect(13+x,cy-7+y,13+x+w,cy-7+y+h),mark);
  match i{
   0=>{for (x,y) in [(0,0),(8,0),(0,8),(8,8)]{stroke(x,y,6,6)}}
   1=>{for (x,y) in [(0,6),(5,0),(10,3)]{stroke(x,y,3,14-y)}}
   2=>{for j in 0..3{stroke(0,1+j*5,14-j*4,2)}}
   3=>{for j in 0..3{for k in 0..3{stroke(j*5,k*5,3,3)}}}
   4=>{stroke(0,2,2,10);stroke(12,2,2,10);stroke(3,6,8,2)}
   5=>{stroke(0,1,6,3);stroke(0,4,14,2);stroke(0,6,2,7);stroke(12,6,2,7);stroke(2,11,10,2)}
   _=>{stroke(2,0,10,2);stroke(2,2,2,12);stroke(10,2,2,12);stroke(4,12,6,2);stroke(5,5,4,1);stroke(5,8,4,1)}
  }
  label(dc,rect(38,0,r.right-4,r.bottom),VIEWS[i],if on{bold}else{font},ink,DT_LEFT);
 }else{label(dc,r,"Refresh   F5",bold,ink,DT_CENTER)}
 if item.itemState&ODS_FOCUS!=0{DrawFocusRect(dc,&rect(3,2,r.right-3,r.bottom-2));}
 RestoreDC(dc,saved);
}
unsafe fn chart(dc:HDC,bounds:RECT,values:&[u64],colors:&[u32],vertical:bool){
 let sum=values.iter().sum::<u64>();if sum==0{return}
 let pixels=if vertical{bounds.bottom-bounds.top}else{bounds.right-bounds.left};
 let mut used=0;let mut prev=0;
 for (&n,&color) in values.iter().zip(colors){
  used+=n;let end=((used as u128*pixels.max(0) as u128)/sum as u128) as i32;
  if end>prev{
   block(dc,if vertical{RECT{top:bounds.top+prev,bottom:bounds.top+end,..bounds}}
     else{RECT{left:bounds.left+prev,right:bounds.left+end,..bounds}},color);
  }
  prev=end;
 }
}
pub unsafe fn draw(h:HWND,dc:HDC){
 let mut r=RECT::default();GetClientRect(h,&mut r);
 let (end,b)=(r.right-20,r.bottom);
 let saved=SaveDC(dc);
 let (tab,font,bold,title,colors,bars,full,types,snapshot,waiting)=ui(|s|{
  let d=&s.view.data;
  (s.view.tab,s.font,s.bold,s.title,s.colors,d.bars,!d.snap.pages.is_empty(),
   d.snap.matrix.map(|row|row.iter().sum::<u64>()),d.status.starts_with("Saved  |"),d.status.is_empty())
 });
 let white=if contrast(){fg()}else{0xffffff};
 let secondary=if contrast(){fg()}else{rgb(0x97b5cf)};
 block(dc,rect(0,0,WIDTH,b),rail());
 let icon=LoadImageW(GetModuleHandleW(null()),101usize as *const u16,IMAGE_ICON,32,32,LR_SHARED);
 if !icon.is_null(){DrawIconEx(dc,16,13,icon,32,32,0,null_mut(),DI_NORMAL);}
 label(dc,rect(58,8,WIDTH-3,49),"HOMRS",title,white,DT_LEFT);
 for (i,s) in [(0,"SYSTEM"),(3,"MEMORY"),(5,"FILES")]{
  let y=nav_y(i,b);label(dc,rect(21,y-24,WIDTH-6,y-2),s,bold,secondary,DT_LEFT);
 }
 if b>480{
  block(dc,rect(19,b-52,WIDTH-19,b-51),if contrast(){fg()}else{rgb(0x35526b)});
  label(dc,rect(20,b-44,WIDTH,b-9),env!("CARGO_PKG_VERSION"),font,secondary,DT_LEFT);
 }
 let x=WIDTH+20;
 label(dc,rect(x,6,end-265,50),VIEWS[tab],title,fg(),DT_LEFT);
 let mode=if snapshot{"Saved snapshot"}else if access::win32_only(){"Win32 only"}else if full{"Live pages"}else if waiting{"Waiting"}else{"Limited access"};
 label(dc,rect(end-265,8,end-132,50),mode,bold,muted(),DT_RIGHT);
 if tab==0{
  let total=bars.iter().sum::<u64>();
  let cells=[(if full{"Active"}else{"Other in use"},bars[0],16),("Standby",bars[1],17),("All modified",bars[2]+bars[3],18),("Free + zeroed",bars[5]+bars[6],21)];
  for (i,(name,n,k)) in cells.into_iter().enumerate(){
    let left=x+(end-x)*i as i32/4;let right=x+(end-x)*(i+1) as i32/4;
    if total!=0&&!contrast(){
     block(dc,rect(left,98,left+8,106),colors[k]);
     if i>=2{block(dc,rect(left+4,98,left+8,106),colors[k+1]);}
    }
    let txt=if total==0{"—".to_string()}else if i==1{kb(n*4)}else{amount(n)};
    if end-x>=908{
     label(dc,rect(left+13,90,right-6,114),&format!("{name}  {txt}"),bold,fg(),DT_LEFT);
    }else{
     label(dc,rect(left+13,91,right-3,110),name,font,muted(),DT_LEFT);
     label(dc,rect(left+13,108,right-3,126),&txt,bold,fg(),DT_LEFT);
    }
  }
  let y=if end-x>=908{122}else{131};
  if !contrast(){
    chart(dc,rect(x,y,end,y+9),&bars,&colors[16..],false);
    if full{chart(dc,rect(x,152,x+9,b-43),&types,&colors[..16],true);}
  }
 }
 RestoreDC(dc,saved);
}
#[cfg(test)]
mod tests{
 use super::*;
 #[test]fn sidebar_fits(){
  for b in 360..1300{
   let ht=((b-152)/7).clamp(29,40)-3;
   assert!(nav_y(6,b)+ht<b);
   for i in 0..6{assert!(nav_y(i,b)+ht<=nav_y(i+1,b))}
  }
 }
 #[test]fn units(){assert_eq!(amount(0),"0 KiB");assert_eq!(amount(3),"12 KiB");assert_eq!(amount(256),"1.0 MiB");assert_eq!(amount(262144),"1.00 GiB");}
}

// Render a hidden test window with synthetic DEMO.rvy data only.
#[cfg(test)]
pub unsafe fn test_drawing(h:HWND){
 let Some(dir)=std::env::var_os("HOMRS_UI_TEST_DIR") else{return};
 let old_mode=theme::mode();
 let old_data=view(|v|std::mem::replace(&mut v.data,storage::open(&PathBuf::from("DEMO.rvy")).unwrap()));
 let mut resize=RECT::default();GetWindowRect(h,&mut resize);
 for (mode,width,height,name) in [(theme::Mode::Dark,1310,740,"dark"),(theme::Mode::Light,1310,740,"light"),(theme::Mode::Contrast,780,466,"contrast")]{
  theme::apply(h,mode);
  SetWindowPos(h,null_mut(),0,0,width,height,SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE);
  switch(h,0);
  let mut area=RECT::default();GetClientRect(h,&mut area);
  let (a,b)=(area.right,area.bottom);
  let real=GetDC(h);let dc=CreateCompatibleDC(real);
  let mut bmi=BITMAPINFO::default();
  bmi.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:a,biHeight:b,biPlanes:1,biBitCount:32,..Default::default()};
  let mut pixels=null_mut();
  let bmp=CreateDIBSection(real,&bmi,DIB_RGB_COLORS,&mut pixels,null_mut(),0);
  assert!(!pixels.is_null());let old=SelectObject(dc,bmp);
  theme::background(h,dc);draw(h,dc);
  for id in [200,201,202,203,204,205,206,104,21,23,24,30,40]{
   let widget=GetDlgItem(h,id);
   let mut r=RECT::default();GetWindowRect(widget,&mut r);
   MapWindowPoints(null_mut(),h,(&mut r as *mut RECT).cast(),2);
   assert!(r.left>=0 && r.top>=0 && r.right<=a && r.bottom<=b,"id {id} exceeds client area");
   let save=SaveDC(dc);
   SetViewportOrgEx(dc,r.left,r.top,null_mut());
   IntersectClipRect(dc,0,0,r.right-r.left,r.bottom-r.top);
   SendMessageW(widget,WM_PRINT,dc as _,(PRF_CLIENT|PRF_NONCLIENT|PRF_ERASEBKGND|PRF_CHILDREN) as _);
   RestoreDC(dc,save);
  }
  GdiFlush();
  let n=(a*b*4) as u32;
  let mut buffer=Vec::new();buffer.extend(b"BM");buffer.extend((54+n).to_le_bytes());buffer.extend([0;4]);
  for k in [54,40,a as u32,b as u32,0x00200001,0,n,0,0,0,0]{buffer.extend(k.to_le_bytes());}
  buffer.extend_from_slice(std::slice::from_raw_parts(pixels.cast::<u8>(),n as usize));
  let p=PathBuf::from(&dir).join(format!("{name}.bmp"));write_report(&p,&buffer).unwrap();
  SelectObject(dc,old);DeleteObject(bmp);DeleteDC(dc);ReleaseDC(h,real);
 }
 theme::apply(h,old_mode);
 SetWindowPos(h,null_mut(),0,0,resize.right-resize.left,resize.bottom-resize.top,SWP_NOMOVE|SWP_NOZORDER|SWP_NOACTIVATE);
 view(|v|v.data=old_data);switch(h,0);
}
