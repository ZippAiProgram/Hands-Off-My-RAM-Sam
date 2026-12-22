// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! Original H-shaped memory chip. Build with rustc --edition 2021 qa/icon.rs.
use std::{fs,io};
fn main()->io::Result<()>{
    let sizes=[16u32,20,24,32,48,64,128,256];
    let mut directory=vec![0u8,0,1,0,sizes.len() as u8,0];
    let mut data=Vec::new();
    for n in sizes {
        let start=data.len();
        let stride=n.div_ceil(32)*4;
        for v in [40,n,2*n,0x00200001,0,4*n*n,0,0,0,0] {
            data.extend(v.to_le_bytes());
        }
        let mut mask=vec![0u8;(stride*n) as usize];
        for row in 0..n {
            for col in 0..n {
                let mut rgba=[0u32;4];
                for a in 0..4 {for b in 0..4 {
                    let x=(col*4+a) as f32*8.0/n as f32+1.0/n as f32;
                    let y=((n-1-row)*4+b) as f32*8.0/n as f32+1.0/n as f32;
                    let dx=(x-16.).abs();let dy=(y-16.).abs();
                    let edge=(dx-8.).max(0.).powi(2)+(dy-8.).max(0.).powi(2);
                    let c=if dy<15. && dy>=11. && dx<9. && (dx-3.).abs()%6.0<1.6 {
                        [83,203,255]
                    }else if edge>20.25 {continue}
                    else if dx<8. && dy<7. && (dx>4. || dy<1.75) {
                        if x>20. {[255,214,106]}else{[90,243,210]}
                    }else if edge>12.25 {[54,111,147]}else{[17,36,61]};
                    for k in 0..3{rgba[k]+=c[k]}
                    rgba[3]+=1;
                }}
                let count=rgba[3];
                if count==0 {mask[(row*stride+col/8) as usize]|=128>>(col%8);}
                for k in [2,1,0]{data.push((rgba[k]/count.max(1)) as u8)}
                data.push(((count*255+8)/16) as u8);
            }
        }
        data.extend(mask);
        directory.extend([n as u8,n as u8,0,0,1,0,32,0]);
        directory.extend(((data.len()-start) as u32).to_le_bytes());
        directory.extend(((6+sizes.len()*16+start) as u32).to_le_bytes());
    }
    directory.extend(data);fs::write("homrs.ico",directory)
}