//! GU 1.4.0 native skill controls. Keep GU's numeric columns, layout and
//! navigation. Only fill names/details rejected by the two literal ID bounds.
use super::*;
type Two=unsafe extern "C" fn(u32,u32)->u32;
type Three=unsafe extern "C" fn(u32,u32,u32)->u32;
type Four=unsafe extern "C" fn(u32,u32,u32,u32)->u32;
type Six=unsafe extern "C" fn(u32,u32,u32,u32,u32,u32)->u32;
unsafe fn cursor(p:u32)->u32 {
    let get:unsafe extern "C" fn(u32)->u32=core::mem::transmute(read::<u32>(read(p,0),56));
    get(p)
}
unsafe fn first(panel:u32)->Option<u32>{
    let page=read::<u32>(panel,84);
    if page==0 {return Some(0);}
    let n=cursor(page).checked_sub(if read::<u8>(panel,89)!=0 {3}else{0})?;
    (n<8).then(||n*10)
}
unsafe fn message(resource:u32,index:u32)->u32 {
    let get:Two=core::mem::transmute(addr(0xb84114));
    get(read(addr(resource),0),index)
}
unsafe fn name(panel:u32,group:u32,part:u32,text:u32){
    let set:Four=core::mem::transmute(addr(0x56ea08));
    set(panel,group,part,text);
}
#[forge::hook(offset=0x631830)]
unsafe fn list(panel:u32,mode:u32,interactive:u32,eq:u32,other:u32)->u32{
    let prev=read::<u32>(panel,80);
    let selected=if prev!=0 {read::<u8>(prev,13) as u32}else{0};
    let r=original!(panel,mode,interactive,eq,other);
    if eq==0 {return r;}
    let rows=read::<u32>(eq,396);
    let Some(start)=first(panel) else {return r;};
    if rows==0 {return r;}
    let mut count=0;
    let mut custom=0;
    for i in 0..10.min(77-start) {
        let tree=read::<u16>(rows,6+12*(start+i)) as u32;
        if tree==0 || tree==206 {break;}
        count+=1;
        if (u32::from(points::FIRST_TREE)..=u32::from(points::LAST_TREE)).contains(&tree) {
            custom+=1;
            name(panel,42,read(addr(0x16390fc),4*i),message(0x1896c28,tree*2));
        }
    }
    // 6314C8 already counted all IDs except 0 and 206. GU resets its cursor
    // to a single row when its own label loop printed no names.
    let c=read::<u32>(panel,80);
    if custom!=0 && custom==count && interactive==1 && c!=0 {
        let reset:Four=core::mem::transmute(addr(0x54edec));
        let select:Two=core::mem::transmute(read::<u32>(read(c,0),60));
        reset(c,count,1,0);
        select(c,selected.min(count-1));
        let layout=read::<u32>(panel,36);
        let show:Three=core::mem::transmute(addr(0x54533c));
        let refresh:Two=core::mem::transmute(addr(0x545ac0));
        show(layout,0x61,1);
        refresh(layout,0x61);
    }
    r
}
#[forge::hook(offset=0x6321bc)]
unsafe fn details(panel:u32)->u32 {
    // Original sets the heading and hides unused threshold rows.
    let r=original!(panel);
    if read::<u8>(panel,120+1284)&8==0 {return r;}
    let rows=read::<u32>(panel,120+396);
    let c=read::<u32>(panel,80);
    if rows==0 || c==0 {return r;}
    let Some(start)=first(panel) else {return r;};
    let i=cursor(c);
    if i>=10 || start+i>=77 {return r;}
    let tree=read::<u16>(rows,6+12*(start+i)) as u32;
    if !(u32::from(points::FIRST_TREE)..=u32::from(points::LAST_TREE)).contains(&tree) {return r;}
    name(panel,61,1,message(0x1896c28,tree*2));
    name(panel,61,2,message(0x1896c28,tree*2+1));
    let get:Two=core::mem::transmute(addr(0x4cf018));
    let mgr=read::<u32>(addr(0x1896c20),0);
    let row=get(read(mgr,316),tree);
    if row==0 {return r;}
    let color:Two=core::mem::transmute(addr(0x560e90));
    let tint:Four=core::mem::transmute(addr(0x56e6fc));
    let show:Four=core::mem::transmute(addr(0x56e530));
    let number:Six=core::mem::transmute(addr(0x56fde0));
    let palette=read(addr(0x1899458),0);
    let green=color(palette,10);
    if tree==u32::from(points::CHEER_TREE) {
        // Both signed paths share native effect 332, so deduplicating by
        // effect ID would hide one of the two equip thresholds.
        for (slot,label,threshold,tint_color) in [
            (0,c"赤魂",c"+10",green),
            (1,c"青魂",c"-10",color(palette,3)),
        ] {
            let part=read::<u32>(addr(0x1639174),8*slot);
            let value=read::<u32>(addr(0x1639178),8*slot);
            name(panel,61,part,label.as_ptr() as u32);
            name(panel,61,value,threshold.as_ptr() as u32);
            tint(panel,61,part,tint_color);
            tint(panel,61,value,tint_color);
            show(panel,61,part,1);
            show(panel,61,value,1);
        }
        return r;
    }
    if tree==u32::from(points::LION_TREE) {
        let part=read::<u32>(addr(0x1639174),0);
        let value=read::<u32>(addr(0x1639178),0);
        let tint_color=if lion::active(panel+120) {green}else{color(palette,0)};
        name(panel,61,part,message(0x1896c28,2*tree));
        number(panel,61,value,10,0,0);
        tint(panel,61,part,tint_color);
        tint(panel,61,value,tint_color);
        show(panel,61,part,1);
        show(panel,61,value,1);
        return r;
    }
    let mut slot=0;
    for k in (0..4).rev(){
        let skill=read::<u16>(row,16+2*k) as u32;
        if !points::registered_effect(skill) || (k>0 && read::<u16>(row,14+2*k) as u32==skill) {continue;}
        let part=read::<u32>(addr(0x1639174),8*slot);
        let value=read::<u32>(addr(0x1639178),8*slot);
        name(panel,61,part,message(0x1896c24,2*skill));
        number(panel,61,value,10+5*k,0,0);
        tint(panel,61,part,green);
        tint(panel,61,value,green);
        show(panel,61,value,1);
        slot+=1;
    }
    r
}
// Draw the plugin-owned activation in the next unused original widget.
// GU itself only renders ten skill names and never receives a synthetic ID.
#[forge::hook(offset=0x6307c4)]
unsafe fn active_list(panel:u32,eq:u32,interactive:u32,other:u32)->u32 {
    let c=read::<u32>(panel,84);
    let selected=if c==0 {0}else{cursor(c)};
    let result=original!(panel,eq,interactive,other);
    if eq==0 || !lion::active(eq) {return result;}
    let rows=read::<u32>(eq,396);
    if rows==0 {return result;}
    let Some(count)=(0..10).find(|i|read::<u16>(rows,928+2*i)==0) else {return result;};
    let show:Four=core::mem::transmute(addr(0x56e530));
    let tint:Four=core::mem::transmute(addr(0x56e6fc));
    let color:Two=core::mem::transmute(addr(0x560e90));
    let number:Six=core::mem::transmute(addr(0x56fde0));
    let layout_show:Three=core::mem::transmute(addr(0x54533c));
    let layout=read(panel,36);
    let tree=u32::from(points::LION_TREE);
    let part=read::<u32>(addr(0x16390d4),4*count);
    name(panel,0x16,part,message(0x1896c28,2*tree));
    tint(panel,0x16,part,color(read(addr(0x1899458),0),0));
    show(panel,0x16,part,1);
    number(panel,0x16,13,count+1,0,0);
    let c=read::<u32>(panel,84);
    if interactive==1 && c!=0 {
        let reset:Four=core::mem::transmute(addr(0x54edec));
        let select:Two=core::mem::transmute(read::<u32>(read(c,0),60));
        reset(c,count+1,1,0);
        select(c,selected.min(count));
        layout_show(layout,0x21,1);
        layout_show(layout,0x60,1);
        if selected>=count {
            for index in 0..2 {
                show(panel,0x14,index+1,1);
                name(panel,0x14,index+1,message(0x1896c28,2*tree+index));
            }
        }
    }
    result
}

// 57F468 supplies the displayed cEquip, including a separate instance
// for a preview. GU 585910 and SDK stat_page both print the weapon-level
// attack into part 2. Only alter that number, never the shared record.
#[forge::hook(offset=0x56fde0)]
unsafe fn detail_number(panel:u32,group:u32,part:u32,value:u32,mode:u32,style:u32)->u32 {
    let mut shown=value;
    if part==2 && matches!(group,2|4) && mode==0 && style==0 &&
        read::<u32>(panel,0)==addr(0x176e344) && read::<u32>(panel,80)&0x8000!=0 {
        let eq=read::<u32>(panel,184);
        if eq!=0 && value>0 && read::<i16>(eq,336) as u32==value && points::resolve(eq+4) {
            // Use the same group-A input as E23C8, excluding items and buffs.
            shown=weapon_stat_value(eq+4) as u32;
        }
    }
    original!(panel,group,part,shown,mode,style)
}

pub fn install(base:u32){
    forge::install_hook!(base,detail_number);
    forge::install_hook!(base,active_list);
    forge::install_hook!(base,list);
    forge::install_hook!(base,details);
}
