// Generated from status-catalog.json by state_rules.py --rust-contract.
// Only affects the independent FHS1/FHL1 state routes.
pub(super) fn permits(effect:u32,mask:u32,protected:bool)->bool {
    match effect {
        k if k==u32::from_le_bytes(*b"CRYS")=>protected && matches!(mask,0x4000),
        k if k==u32::from_le_bytes(*b"BRKP")=>protected && matches!(mask,0x100000),
        k if k==u32::from_le_bytes(*b"ZNTP")=>protected && matches!(mask,0x2),
        k if k==u32::from_le_bytes(*b"EBLS")=>false,
        k if k==u32::from_le_bytes(*b"ELZF")=>false,
        k if k==u32::from_le_bytes(*b"DURF")=>false,
        k if k==u32::from_le_bytes(*b"ABFZ")=>false,
        k if k==u32::from_le_bytes(*b"MAGN")=>false,
        k if k==u32::from_le_bytes(*b"DARK")=>false,
        k if k==u32::from_le_bytes(*b"ZCPA")=>false,
        k if k==u32::from_le_bytes(*b"ZSLP")=>false,
        k if k==u32::from_le_bytes(*b"ZFIR")=>false,
        k if k==u32::from_le_bytes(*b"ZWTR")=>false,
        k if k==u32::from_le_bytes(*b"ZTHR")=>false,
        k if k==u32::from_le_bytes(*b"ZICE")=>false,
        k if k==u32::from_le_bytes(*b"ZDRG")=>false,
        _=>mask&(0x800000|0x20000|0x2000000)==0,
    }
}
pub(crate) const ABSOLUTE_FREEZE_STEPS:[u16;4]=[300, 240, 150, 60];
pub(crate) const ZENITH_DOSES:i16=50;
pub(crate) const ZENITH_RESIST_PERIOD:u16=2;
pub(crate) const ZENITH_RESIST_DAMAGE:u16=2;
pub(crate) const ZENITH_TIERS:[(u16,u16);4]=[(30,4),(30,6),(26,8),(22,10)];
pub(crate) const DARK_LAYERS:[(u32,u32);2]=[(192,30),(96,30)];
pub(crate) const BLAST_DURATION:u16=180;
pub(crate) const BLAST_EVASION_BUDGET:u8=5;
pub(crate) const BLAST_NATURAL_DAMAGE:u16=50;
pub(crate) const BLAST_CONTACT_DAMAGE:u16=50;
pub(crate) const ZENITH_WARD_DURATION:u16=900;
pub(crate) const FIRE_DURATION:u16=450;
pub(crate) const FIRE_RESISTANCE:i32=55;
pub(crate) const FIRE_CAP_FLOOR:i16=40;
pub(crate) const FIRE_CADENCE:[(u16,i16);4]=[(10,2),(5,2),(3,2),(2,2)];
pub(crate) const WATER_DURATION:u16=2400;
pub(crate) const WATER_RESISTANCE:i32=55;
pub(crate) const THUNDER_DURATION:u16=1800;
pub(crate) const THUNDER_RESISTANCE:i32=55;
pub(crate) const ICE_DURATION:u16=4500;
pub(crate) const ICE_RESISTANCE:i32=55;
pub(crate) const ICE_DRAIN_PERIOD:u16=2;
pub(crate) const ICE_DRAIN_GU:f32=4.0;
pub(crate) const ICE_POST_THAW_GUARD:u16=90;
pub(crate) const DRAGON_DURATION:u16=4500;
pub(crate) const DRAGON_RESISTANCE:i32=55;
pub(crate) const DRAGON_SPECIAL_HP:u16=10;
pub(crate) const HEAVY_SLEEP_DURATION:u16=720;
