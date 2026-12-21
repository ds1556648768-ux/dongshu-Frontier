//! Product coefficients are mechanism data read from the original table.
//! Only mapped local direct hits with already scaled elemental contribution.
use crate::contact_api::Contact;
include!("wear_table.rs");
pub fn apply(c:&Contact,remaining:&mut [u16;2])->bool{
    if c.outcome!=1 || c.source_category!=1 || c.gu_part>=8 ||
       !c.physical.is_finite() || !c.elemental.is_finite() ||
       c.physical<0. || c.elemental<0. {return false}
    let channel=match c.element_channel{
        0 if c.elemental==0.=>0,16=>1,32=>2,64=>3,128=>4,512=>5,_=>return false
    };
    let total=c.physical+c.elemental;
    if total>=32768.{return false}
    let base=(total as i16) as f32;
    let mut next=*remaining;
    for i in 0..2{
        let factor=PART[i][c.gu_part as usize]*ELEMENT[i][channel]*MULT;
        let loss=base*factor;
        if !(0.0..32768.).contains(&loss){return false}
        next[i]=next[i].saturating_sub(loss as u16);
    }
    *remaining=next;
    // Never synthesize side clearing or grade changes from exhaustion.
    !next.contains(&0)
}
