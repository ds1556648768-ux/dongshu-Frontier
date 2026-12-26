//! Abnormal Status Pursuit for local weapon contacts with known origin.
use super::*;
use alloc::collections::BTreeMap;
use mhgu_sdk::combat::melee::BLADE_CONTACT_OFFSETS;

#[derive(Clone,Copy)]
struct Blade {
    hunter:u32,
    equip:u32,
    serial:u16,
    status:u8,
}
static BLADES:Shared<[Option<Blade>;2]>=Shared::new([None;2]);

#[derive(Clone,Copy)]
enum Origin { Projectile(u32), World, NativeFollowup(u32) }

#[derive(Clone,Copy)]
struct ContactOrigin {
    hunter:u32,
    source:u32,
    shape:u32,
    serial:u16,
    status:u8,
    origin:Origin,
}

static CONTACTS:Shared<BTreeMap<u32,ContactOrigin>>=Shared::new(BTreeMap::new());

pub fn clear(){
    BLADES.with(|blades|*blades=[None;2]);
    CONTACTS.with(|contacts|contacts.clear());
}

fn expire(hit:u32){
    if mhgu_sdk::service::on_game_thread() {
        CONTACTS.with(|contacts|{contacts.remove(&hit);});
    }
}

// Both GU projectile slots and SDK ContactPool use these native lifetime
// entries. Erase provenance before the native address is reused or released.
#[forge::hook(offset=0x1687a8)]
unsafe fn init_contact(hit:u32)->u32 {
    expire(hit);
    breakthrough::forget(hit);
    original!(hit)
}

#[forge::hook(offset=0x1688c8)]
unsafe fn destroy_contact(hit:u32)->u32 {
    expire(hit);
    breakthrough::forget(hit);
    original!(hit)
}

unsafe fn remember(h:u32,hit:u32,status:u8,origin:Origin){
    if (status==0 && !matches!(origin,Origin::NativeFollowup(_))) || read::<u8>(hit,5)==0 {return;}
    let record=ContactOrigin{hunter:h,source:read(hit,12),shape:read(hit,132),
        serial:read(hit,52),status,origin};
    CONTACTS.with(|contacts|{contacts.insert(hit,record);});
}

unsafe fn weapon_status(h:u32,secondary:u32)->u8 {
    if read::<u32>(h,5060)==0 {return 0;}
    let stat:unsafe extern "C" fn(u32,u32)->i32=
        core::mem::transmute(read::<u32>(read::<u32>(h,0),348));
    if stat(h,2+secondary)<=0 {return 0;}
    match stat(h,17+secondary) {6=>2,7=>4,8=>1,_=>0}
}

unsafe fn built_status(hit:u32)->u8 {
    if read::<u16>(hit,80)==0 {return 0;}
    match read::<u32>(hit,72)&7 {s @ (1|2|4)=>s as u8,_=>0}
}

fn hand(h:u32,hit:u32)->Option<usize> {
    BLADE_CONTACT_OFFSETS.iter().position(|&offset|offset==hit.wrapping_sub(h))
}

#[forge::hook(offset=0x2b76cc)]
unsafe fn blade_init(h:u32,hit:u32,row:u32,modifiers:u32)->u32 {
    expire(hit);
    if mhgu_sdk::service::on_game_thread() && local()==h && let Some(i)=hand(h,hit) {
        BLADES.with(|blades|blades[i]=None);
    }
    original!(h,hit,row,modifiers)
}

// This runs only after GU's 2ACFB8 weapon-attribute call. Re-read the same
// type/value inputs so an unsuccessful status roll does not lose eligibility.
extern "C" fn record(h:u32,hit:u32,modifiers:u32)->u32 {
    if h!=0 && mhgu_sdk::service::on_game_thread() && local()==h {
        unsafe {
            let eq=read::<u32>(h,5060);
            let status=weapon_status(h,u32::from(modifiers&0x2000!=0));
            if let Some(i)=hand(h,hit) {
                if status!=0 {
                    let serial=read(hit,52);
                    BLADES.with(|blades|blades[i]=Some(Blade{hunter:h,equip:eq,serial,status}));
                }
            } else if read::<u8>(hit,16)==0 && read::<u32>(hit,12)==h &&
                read::<u32>(hit,48)&0x0a00_0000==0x0a00_0000 {
                // SDK world strike passes through this same actual attribute
                // branch. FixedDamage uses modifiers=0 and never arrives here.
                remember(h,hit,status,Origin::World);
            }
        }
    }
    addr(0x2b7858)
}

#[unsafe(naked)]
unsafe extern "C" fn attribute_record(){
    core::arch::naked_asm!(
        "push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "mov r0,r7","mov r1,r6","mov r2,r4","bl {record}","mov ip,r0",
        "vpop {{d0-d7}}","pop {{r0-r4,lr}}",
        "ldr r0,[sp,#0x10]","ldr r1,[sp,#0x14]","bx ip",
        record=sym record
    );
}

unsafe fn blade_status(h:u32,eq:u32,hit:u32,i:usize)->u8 {
    if read::<u32>(hit,48)&0x20==0 {return 0;}
    let Some(blade)=BLADES.with(|blades|blades[i]) else {return 0;};
    if blade.hunter==h && blade.equip==eq && blade.serial==read::<u16>(hit,52) {blade.status}
    else {0}
}

// All native projectile contact slots are initialized through 4A2790. A
// failed initializer leaves the old contact active, so clear on success only.
#[forge::hook(offset=0x4a2790)]
unsafe fn projectile_init(source:u32,slot:u32,row:u32,shape:u32,mode:u32,flags:u32,serial:u32)->u32 {
    let result=original!(source,slot,row,shape,mode,flags,serial);
    if result==0x15a1 && slot<2 && mhgu_sdk::service::on_game_thread() {
        let hit=source+5032+184*slot;
        expire(hit);
        breakthrough::finalize_projectile(hit,source);
        let shot=read::<u32>(source,4972);
        reflection::projectile_contact(source,hit,shot);
        if shot!=0 && read::<u32>(shot,4)==42 {
            let h=read::<u32>(shot,12);
            if h!=0 && local()==h && read::<u32>(hit,112)==h {
                remember(h,hit,built_status(hit),Origin::Projectile(shot));
            }
        }
    }
    result
}

#[forge::hook(offset=0x4792fc)]
unsafe fn arrow_coating(source:u32)->u32 {
    bow_consumption::coating_source(source);
    let result=original!(source);
    if mhgu_sdk::service::on_game_thread() {
        let hit=source+5032;
        expire(hit);
        let shot=read::<u32>(source,4972);
        if shot!=0 && read::<u32>(shot,4)==52 {
            let h=read::<u32>(shot,12);
            let coating=match read::<u32>(shot,28) {5=>2,6=>4,7=>1,_=>0};
            if h!=0 && local()==h && read::<u32>(hit,112)==h && built_status(hit)==coating {
                remember(h,hit,coating,Origin::Projectile(shot));
            }
        }
    }
    result
}

// 2B8120 calls 2ACFB8 unconditionally at 2B8158. Its optional shot seed
// selects the native random roll only. The weapon type and strength are
// the same live vtable inputs that GU reads at this contact's construction.
#[forge::hook(offset=0x2b8120)]
unsafe fn native_followup(h:u32,hit:u32,seeded:u32,seed:u32,step:u32)->u32 {
    let result=original!(h,hit,seeded,seed,step);
    expire(hit);
    if h!=0 && mhgu_sdk::service::on_game_thread() && local()==h &&
        read::<u8>(hit,16)==2 && read::<u32>(hit,112)==h {
        let source=read::<u32>(hit,12);
        if source!=0 && matches!(hit.wrapping_sub(source),5032|5216) {
            let shot=read::<u32>(source,4972);
            if shot!=0 {
                let status=weapon_status(h,u32::from(read::<u32>(hit,48)&0x100000!=0));
                remember(h,hit,status,Origin::NativeFollowup(shot));
            }
        }
    }
    result
}

unsafe fn current_origin(h:u32,hit:u32)->Option<ContactOrigin> {
    CONTACTS.with(|contacts|contacts.get(&hit).copied()).filter(|sender|
        sender.hunter==h && sender.serial==read::<u16>(hit,52) &&
        sender.source==read::<u32>(hit,12) && sender.shape==read::<u32>(hit,132))
}

unsafe fn additional_status(h:u32,hit:u32)->u8 {
    let Some(sender)=current_origin(h,hit) else {return 0;};
    let flags=read::<u32>(hit,48);
    let valid=match sender.origin {
        Origin::World=>sender.source==h && read::<u8>(hit,16)==0 && flags&0x20!=0,
        Origin::Projectile(shot)|Origin::NativeFollowup(shot)=>{
            let physical=if matches!(sender.origin,Origin::Projectile(_)) {1}else{0x20};
            sender.source!=0 && read::<u8>(hit,16)==2 && read::<u8>(hit,110)==0 &&
                read::<u32>(hit,112)==h && read::<u32>(sender.source,4972)==shot && flags&physical!=0
        }
    };
    if valid {sender.status}else{0}
}

pub(crate) unsafe fn direct_projectile(h:u32,hit:u32)->Option<(u32,u32)> {
    if current_origin(h,hit).is_some_and(|c|matches!(c.origin,Origin::NativeFollowup(_)|Origin::World)) {return None;}
    if read::<u8>(hit,16)!=2 || read::<u8>(hit,110)!=0 || read::<u32>(hit,112)!=h ||
        read::<u32>(hit,48)&0x8001!=1 {return None;}
    let source=read::<u32>(hit,12);
    if source==0 || !matches!(hit.wrapping_sub(source),5032|5216) {return None;}
    let shot=read::<u32>(source,4972);
    (shot!=0 && read::<u32>(shot,12)==h).then_some((source,shot))
}

pub(crate) unsafe fn direct_contact(h:u32,hit:u32,weapon:batch1::Weapon)->bool {
    use batch1::Weapon;
    if current_origin(h,hit).is_some_and(|c|matches!(c.origin,Origin::NativeFollowup(_)|Origin::World)) {return false;}
    let flags=read::<u32>(hit,48);
    if flags&0x8000!=0 {return false;}
    if read::<u8>(hit,16)==0 {
        return read::<u32>(hit,12)==h && flags&0x20!=0 &&
            BLADE_CONTACT_OFFSETS.contains(&hit.wrapping_sub(h));
    }
    let Some((_,shot))=direct_projectile(h,hit) else {return false;};
    matches!((read::<u32>(shot,4),weapon),
        (42,Weapon::Native(4|6))|(52,Weapon::Native(10)))
}

unsafe fn applies(h:u32,hit:u32,target:u32)->bool {
    if h==0 || target==0 || hit==0 || !mhgu_sdk::service::on_game_thread() || local()!=h ||
        read::<u8>(hit,109)!=1 {return false;}
    let eq=read::<u32>(h,5060);
    if eq==0 || !points::has(eq+4,points::STATUS_PURSUIT_EFFECT) {return false;}
    let status=if let Some(i)=hand(h,hit) {blade_status(h,eq,hit,i)}
        else {additional_status(h,hit)};
    if status==0 {return false;}
    let state=read::<u32>(target,5160);
    if state==0 || read::<u8>(state,24072)&status==0 {return false;}
    if status==1 {
        // The part damage queue 9D6F8 consumes its own first-hit bit.
        // 9DD40 consumes a separate, earlier credit bit for the same contact.
        let asleep:unsafe extern "C" fn(u32,u32)->u32=core::mem::transmute(addr(0x81c6c));
        return read::<u32>(state,1248)&1==0 && read::<u8>(state,1156)!=74 && asleep(target,1)!=0;
    }
    true
}

extern "C" fn physical(h:u32,hit:u32,target:u32,bits:u32,resume:u32)->u64 {
    let mut value=f32::from_bits(bits);
    if value>0. && unsafe {applies(h,hit,target)} {value*=1.12;}
    (u64::from(addr(resume))<<32)|u64::from(value.to_bits())
}

#[unsafe(naked)]
unsafe extern "C" fn normal(){
    core::arch::naked_asm!(
        "push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "movw r4,#0x7500","movt r4,#0x17","push {{r4,r5}}",
        "mov r0,r5","mov r1,r6","mov r2,sb","vmov r3,s16","bl {physical}",
        "vmov s16,r0","mov ip,r1","add sp,sp,#8",
        "vpop {{d0-d7}}","pop {{r0-r4,lr}}",
        "vadd.f32 s0,s20,s16","vmov.f32 s4,#1.","bx ip",
        physical=sym physical
    );
}

#[unsafe(naked)]
unsafe extern "C" fn alternate(){
    core::arch::naked_asm!(
        "vmul.f32 s18,s16,s0","push {{r0-r4,lr}}","vpush {{d0-d7}}",
        "movw r4,#0x3fa0","movt r4,#0x17","push {{r4,r5}}",
        "mov r0,fp","mov r1,r6","mov r2,sb","vmov r3,s18","bl {physical}",
        "vmov s18,r0","mov ip,r1","add sp,sp,#8",
        "vpop {{d0-d7}}","pop {{r0-r4,lr}}",
        "vadd.f32 s0,s20,s18","bx ip",
        physical=sym physical
    );
}

pub fn install(base:u32) {
    forge::install_hook!(base,init_contact);
    forge::install_hook!(base,destroy_contact);
    forge::install_hook!(base,blade_init);
    forge::install_hook!(base,projectile_init);
    forge::install_hook!(base,arrow_coating);
    forge::install_hook!(base,native_followup);
    unsafe {
        use forge::sys::hook::forge_hook_create;
        forge_hook_create((base+0x2b7850) as _,attribute_record as _,core::ptr::null_mut());
        forge_hook_create((base+0x1774f8) as _,normal as _,core::ptr::null_mut());
        forge_hook_create((base+0x173f98) as _,alternate as _,core::ptr::null_mut());
    }
}
