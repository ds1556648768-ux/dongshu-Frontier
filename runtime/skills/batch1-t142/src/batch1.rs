//! T142, batch A rules. Native/cust weapon identities are not interchangeable.

#[derive(Clone,Copy,PartialEq,Eq)]
pub enum Weapon { Native(u8), Custom(u16) }

pub const RESOLVE_ATTACK:i32=50;
pub const DODGE_ATTACK:i16=40;
pub const THUNDER_DURATION:f32=60. * 60.;

pub fn affinity(before:i16,resolve:bool,flash:bool,hunger:bool,assault:i16)->(i16,i16) {
    let raw=before.saturating_add(if resolve {60}else{0}).saturating_add(if flash {30}else{0})
        .saturating_add(if hunger {50}else{0}).saturating_add(assault);
    (raw.min(100),if flash {raw.saturating_sub(100).max(0)}else{0})
}
pub fn overflow(excess:i16)->i16 {
    (libm::sqrtf(excess.max(0) as f32)*3.) as i16
}

pub const fn dodge_duration(w:Option<Weapon>)->f32 {
    let seconds=match w {
        Some(Weapon::Native(1|11)|Weapon::Custom(17))=>14,
        Some(Weapon::Native(4))=>24,
        _=>19
    };
    60. * seconds as f32
}
pub fn decay(remaining:f32,scene_frames:f32)->f32 {
    if scene_frames.is_finite() && scene_frames>0. {(remaining-scene_frames).max(0.)}else{remaining}
}
pub const fn flow(w:Option<Weapon>)->Option<u16> {
    match w {
        Some(Weapon::Native(7))=>Some(5),
        Some(Weapon::Native(1))=>Some(8),
        Some(Weapon::Native(11))=>Some(12),
        Some(Weapon::Native(9))=>Some(10),
        Some(Weapon::Native(2))=>Some(4),
        Some(Weapon::Custom(17))=>Some(3),
        Some(Weapon::Native(0|3|8|12..=14)|Weapon::Custom(16|18))=>Some(6),
        _=>None,
    }
}
pub const fn ordinary_guard(w:Option<Weapon>)->bool {
    matches!(w,Some(Weapon::Native(0|1|3|9|14)|Weapon::Custom(16|17)))
}
pub const fn guard_add(before:i16,precise:bool)->i16 {
    let n=before+if precise {16}else{8};
    if n>40 {40}else{n}
}
pub const fn blood_add(before:i16)->i16 {
    let n=before+3;
    if n>30 {30}else{n}
}
pub const fn phys_zone(resolve:bool,thunder:bool)->u8 {
    (if resolve {3}else{0})+(if thunder {5}else{0})
}
pub const fn resolve_element(weapon:Option<u8>)->u8 {
    match weapon {
        Some(0..=3|7|12)=>8,
        Some(4|10)=>3,
        _=>5,
    }
}
