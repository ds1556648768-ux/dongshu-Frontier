//! Local reflection of guarded monster body and native projectile contacts.
use super::*;
use alloc::collections::BTreeMap;
use mhgu_sdk::combat::collision::hurt::{Contact,HurtScene,Monster,MonsterSpawn};

#[derive(Clone,Copy)]
pub struct Incoming {
    hunter:u32,
    cursor:u8,
    serial:u16,
    spawn:MonsterSpawn,
    point:[f32;3],
    remote:bool,
}

#[derive(Clone,Copy)]
pub(crate) struct Projectile {
    shot:u32,
    root:u32,
    spawn:MonsterSpawn,
    origin:[f32;3],
}
static PROJECTILES:Shared<BTreeMap<u32,Projectile>>=Shared::new(BTreeMap::new());

pub unsafe fn projectile_launch(shot:u32)->Option<Projectile> {
    if shot==0 || !mhgu_sdk::service::on_game_thread() {return None;}
    let h=local();
    if h==0 || (motion(h)==0 && !provocation::enabled(h)) {return None;}
    let root=read::<u32>(shot,12);
    let scene=HurtScene::from_raw(h)?;
    let owner=scene.monsters().find(|m|m.character().actor_address()==root && m.locally_owned())?;
    Some(Projectile{shot,root,spawn:owner.spawn(),origin:[0.;3]})
}

pub unsafe fn projectile_created(source:u32,mut launch:Projectile) {
    if source!=0 && read::<u32>(source,4972)==launch.shot {
        launch.origin=read(source,64);
        PROJECTILES.with(|p|{p.insert(source,launch);});
    }
}

// 4A2790 successfully built the same raw slot from this live descriptor.
// This also sees native special emitters that bypass the normal spawn hook.
pub unsafe fn projectile_contact(source:u32,hit:u32,shot:u32) {
    if shot==0 || read::<u8>(hit,109)!=2 || read::<u8>(hit,16)!=2 || read::<u8>(hit,110)!=1 {return;}
    let root=read::<u32>(shot,12);
    if root==0 || read::<u32>(hit,112)!=root {return;}
    let Some(mut launch)=projectile_launch(shot) else {return;};
    let origin=read::<[f32;3]>(source,64);
    if !origin.into_iter().all(f32::is_finite) {return;}
    launch.origin=origin;
    PROJECTILES.with(|p|{
        if !p.get(&source).is_some_and(|old|old.shot==shot && old.root==root && old.spawn==launch.spawn) {
            p.insert(source,launch);
        }
    });
}

pub fn projectile_release(source:u32) {PROJECTILES.with(|p|{p.remove(&source);});}

static PENDING:Shared<Option<Incoming>>=Shared::new(None);
static DEFENSE:Shared<Option<Incoming>>=Shared::new(None);

pub fn clear(){
    PROJECTILES.with(|p|p.clear());
    PENDING.with(|slot|*slot=None);
    DEFENSE.with(|slot|*slot=None);
}

unsafe fn cursor_matches(h:u32,cursor:u8,serial:u16)->bool {
    cursor<20 && read::<u8>(h,12768)!=0 &&
        read::<u16>(h,12778+2*u32::from((cursor+19)%20))==serial
}

unsafe fn motion(h:u32)->u16 {
    let eq=read::<u32>(h,5060);
    if eq==0 {return 0;}
    for (&effect,amount) in points::REFLECTION_EFFECTS.iter().zip([20,30,40]).rev() {
        if points::has(eq+4,effect) {return amount;}
    }
    0
}

unsafe fn incoming(h:u32,hit:u32,point:[f32;3])->Option<(MonsterSpawn,[f32;3],bool)> {
    if read::<u8>(hit,109)!=2 {return None;}
    match read::<u8>(hit,16) {
        1=>{
            let spawn=MonsterSpawn::from_owned_damage_target(h,read(hit,12))?;
            // Native body HDE and SDK attached contacts carry the owner-motion
            // clock flag. A rooted independent world HDE supplies the same
            // genuine monster in +12 but has its impact separate from it.
            Some((spawn,point,read::<u32>(hit,48)&0x10==0))
        }
        2 if read::<u8>(hit,110)==1=>{
            let source=read::<u32>(hit,12);
            if !matches!(hit.wrapping_sub(source),5032|5216) {return None;}
            let root=read::<u32>(hit,112);
            let shot=read::<u32>(source,4972);
            if let Some(launch)=PROJECTILES.with(|p|p.get(&source).copied()) {
                if root!=launch.root || shot!=launch.shot || read::<u32>(shot,12)!=root {return None;}
                let now=MonsterSpawn::from_owned_damage_target(h,root)?;
                return (now==launch.spawn).then_some((now,launch.origin,true));
            }
            // The SDK swept HDS uses one slot of the unmodified 43B3F8
            // base shell. It has no shot descriptor and is queued only with
            // the real, still-live monster root in the raw contact's +112.
            let area=hunter::area(h);
            if hit.wrapping_sub(source)!=5032 || shot!=0 || read::<u32>(source,0)!=addr(0x175b268) ||
                read::<u32>(source,4996)!=0 || read::<u8>(source,4180)!=area || read::<u8>(hit,7)!=area {return None;}
            let spawn=MonsterSpawn::from_owned_damage_target(h,root)?;
            Some((spawn,point,true))
        }
        _=>None,
    }
}

unsafe extern "C" fn enqueue(
    manager:u32,hit:u32,h:u32,reaction:u32,point:*const [f32;3],direction:u32,
)->u32 {
    let real=h!=0 && hit!=0 && !point.is_null() && mhgu_sdk::service::on_game_thread() && local()==h;
    let previous=if real {read::<u8>(h,12776)}else{20};
    let queue:unsafe extern "C" fn(u32,u32,u32,u32,*const [f32;3],u32)->u32=
        core::mem::transmute(addr(0x178b00));
    queue(manager,hit,h,reaction,point,direction);
    if previous<20 {
        let cursor=read::<u8>(h,12776);
        let serial=read(hit,52);
        if cursor==(previous+1)%20 && cursor_matches(h,cursor,serial) {
            PENDING.with(|slot|*slot=None);
            cheer::queued(h,hit,cursor,serial);
            let reflect=motion(h)>0;
            let provoke=provocation::enabled(h);
            let source=if reflect || provoke {incoming(h,hit,point.read_unaligned())}else{None};
            provocation::queued(h,cursor,serial,source.map(|(spawn,_,_)|spawn).filter(|_|provoke));
            if reflect && let Some((spawn,point,remote))=source {
                let value=Incoming{hunter:h,cursor,serial,spawn,point,remote};
                PENDING.with(|slot|*slot=Some(value));
            }
        }
    }
    addr(0x16bea4)
}

#[unsafe(naked)]
unsafe extern "C" fn queued(){
    core::arch::naked_asm!(
        "ldr ip,[sp]","push {{r4,lr}}","ldr lr,[sp,#12]","sub sp,sp,#8",
        "str ip,[sp]","str lr,[sp,#4]","bl {enqueue}","add sp,sp,#8",
        "mov ip,r0","pop {{r4,lr}}","ldrb r0,[r8,#1]","bx ip",
        enqueue=sym enqueue
    );
}

pub fn before(h:u32,serial:u32){
    let incoming=PENDING.with(|slot|slot.take());
    let matching=incoming.filter(|entry|entry.hunter==h && u32::from(entry.serial)==serial && unsafe {
        read::<u8>(h,12776)==entry.cursor && cursor_matches(h,entry.cursor,entry.serial)
    });
    DEFENSE.with(|slot|*slot=matching);
}

pub fn after(h:u32,serial:u32,guarded:bool)->Option<Incoming>{
    let incoming=DEFENSE.with(|slot|slot.take())
        .filter(|entry|entry.hunter==h && u32::from(entry.serial)==serial);
    if guarded {
        if let Some(entry)=incoming {unsafe {retaliate(h,entry);}}
        None
    } else {incoming}
}

impl Incoming {
    pub fn same_contact(&self,other:&Self)->bool {
        self.hunter==other.hunter && self.cursor==other.cursor && self.serial==other.serial && self.spawn==other.spawn
    }

    pub unsafe fn reflect(self,h:u32) {retaliate(h,self);}
}

unsafe fn projectile_part(scene:&HurtScene,monster:&Monster,rows:u32,origin:[f32;3])->Option<(u8,u8)> {
    let spawn=monster.spawn();
    (0..u8::MAX).map(|index|(index,rows+44*u32::from(index)))
        .take_while(|&(_,row)|read::<u16>(row,0)!=u16::MAX)
        .filter_map(|(index,row)|{
            let part=read::<u8>(row,8);
            if part>=8 {return None;}
            let contact=Contact{set_id:spawn.set_id,revision:spawn.revision,row:index,
                part:read(row,12),offset:[0.;3]};
            let target=scene.resolve_contact(contact).filter(|t|t.spawn()==spawn)?;
            let p=scene.position(&target)?;
            let distance=(0..3).map(|axis|{let delta=p[axis]-origin[axis];delta*delta}).sum::<f32>();
            distance.is_finite().then_some((part,read(row,6),distance))
        })
        .min_by(|a,b|a.2.total_cmp(&b.2)).map(|(part,zone,_)|(part,zone))
}

unsafe fn retaliate(h:u32,entry:Incoming) {
    let amount=motion(h);
    if amount==0 {return;}
    let Some(scene)=HurtScene::from_raw(h) else {return;};
    let Some(monster)=scene.find_spawn(entry.spawn).filter(|m|m.locally_owned()) else {return;};
    let rows:unsafe extern "C" fn(u32)->u32=core::mem::transmute(addr(0x710b0));
    let zone:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(addr(0xbab60));
    let monster_addr=monster.character().actor_address();
    let row=rows(monster_addr);
    if row==0 {return;}
    let (part,zone_id)=if entry.remote {
        let Some(pair)=projectile_part(&scene,&monster,row,entry.point) else {return;};
        pair
    }else{
        let mut center=monster.character().position();
        center[1]+=30.;
        let Some(target)=scene.sweep(entry.point,center,25.).filter(|t|t.spawn()==entry.spawn)
            else {return;};
        let selected=row+44*u32::from(target.contact().row);
        (read::<u8>(selected,8),read::<u8>(selected,6))
    };
    if part>=8 {return;}
    let hitzone=zone(monster_addr,u32::from(zone_id));
    if hitzone==0 {return;}
    let physical=u32::from(read::<u8>(hitzone,0).max(read::<u8>(hitzone,1)));
    let eq=read::<u32>(h,5060);
    if eq==0 {return;}
    let raw=read::<i16>(eq,830);
    if raw<=0 || physical==0 {return;}
    let damage=(u32::from(raw as u16)*u32::from(amount)*physical/10000).max(1);
    monster.queue_part_hit(part,damage.min(u32::from(i16::MAX as u16)) as u16);
}

pub fn install(base:u32){
    unsafe {
        forge::sys::hook::forge_hook_create((base+0x16be9c) as _,queued as _,core::ptr::null_mut());
    }
}
