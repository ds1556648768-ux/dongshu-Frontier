//! Pure checks used by the resident runtime and host-only contract examples.

pub(crate) fn fresh<T:PartialEq>(expected:&T,reported:&T,epoch:u64,last:u64)->bool{
    expected==reported && epoch!=0 && epoch>last
}

// 1 damage, 2 guard/chip, 3 evade, 4 explicitly accepted non-damage, 5 reject.
// No inference from HP alone. No unclassified native guard outcome.
pub(crate) fn observed(verdict:u8,before:i16,after:i16,guard:bool,evade:f32,
        claimed_reason:u16,allowed_reason:u16)->bool {
    if before<=0 || after<0 || after>before || !evade.is_finite(){return false}
    match verdict{
        1=>!guard && evade<=0. && before>after && claimed_reason==0,
        2=>claimed_reason==0, // native guard receipt incl. in-place, zero or positive chip
        3|5=>!guard && before==after && claimed_reason==0,
        4=>!guard && evade<=0. && before==after &&
           allowed_reason!=0 && claimed_reason==allowed_reason,
        _=>false,
    }
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct FreezeClock{pub remaining:u16,pressed:u8}
impl FreezeClock{
    pub const fn new()->Self{Self{remaining:240,pressed:0}}
    pub fn step(&mut self,qualified:u8){
        let n=u16::from(qualified)+u16::from(self.pressed);
        self.pressed=(n%10) as u8;
        self.remaining=self.remaining.saturating_sub(1+5*(n/10));
    }
}

pub(crate) fn can_enter(outcome:u8,hp:i16,qualified:bool,ground_route:bool,
                         action_available:bool)->bool{
    matches!(outcome,1|4) && hp>0 && qualified && ground_route && action_available
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Playback{Hold,Recover,Finish,Interrupt}
pub(crate) fn playback(recovery:bool,remaining:u16,same_current:bool,ended:bool)->Playback{
    if !same_current{return Playback::Interrupt}
    if recovery{
        if ended{Playback::Finish}else{Playback::Hold}
    }else if ended{Playback::Interrupt}
    else if remaining==0{Playback::Recover}
    else{Playback::Hold}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn pending_replay_and_same_serial_different_shell(){
        // quest, hunter, life, owner, owner-epoch, shell, attack epoch, serial, pending slot, row
        let expected=(4u32,17u32,55u32,8u32,9u32,303u64,2u64,93u16,7u8,19u16);
        assert!(fresh(&expected,&expected,4,3));
        assert!(!fresh(&expected,&expected,4,4));
        for wrong in [
            (3,17,55,8,9,303,2,93,7,19),(4,18,55,8,9,303,2,93,7,19),
            (4,17,56,8,9,303,2,93,7,19),(4,17,55,7,9,303,2,93,7,19),
            (4,17,55,8,10,303,2,93,7,19),(4,17,55,8,9,304,2,93,7,20),
            (4,17,55,8,9,303,3,93,7,19),(4,17,55,8,9,303,2,93,8,19),
        ]{assert!(!fresh(&expected,&wrong,4,3));}
    }
    #[test]fn frozen_and_recovery_clips_are_authoritative(){
        use Playback::*;
        assert_eq!(playback(false,240,true,false),Hold);
        assert_eq!(playback(false,0,true,false),Recover);
        assert_eq!(playback(false,240,true,true),Interrupt); // invalid ended freeze loop
        assert_eq!(playback(false,0,false,true),Interrupt);
        assert_eq!(playback(true,0,true,false),Hold);
        assert_eq!(playback(true,0,true,true),Finish);
        assert_eq!(playback(true,0,false,true),Interrupt);
    }
    #[test]fn guard_chip_zero_chip_and_evade_different_from_damage(){
        assert!(observed(1,100,84,false,0.,0,0));
        assert!(!observed(1,100,84,true,0.,0,0));
        assert!(!observed(1,100,84,false,3.,0,0));
        assert!(observed(2,100,95,true,0.,0,0));
        assert!(observed(2,100,100,false,0.,0,0)); // authoritative in-place guard
        assert!(observed(3,100,100,false,3.,0,0));
        assert!(!observed(1,100,100,false,0.,0,0));
    }
    #[test]fn non_damage_requires_explicit_matching_reason(){
        assert!(observed(4,100,100,false,0.,7,7));
        for args in [(0,0),(0,7),(6,7),(7,0)]{
            assert!(!observed(4,100,100,false,0.,args.0,args.1));
        }
        assert!(!observed(4,100,100,true,0.,7,7));
    }
    #[test]fn genuine_living_ground_effect_only(){
        assert!(can_enter(1,70,true,true,true));
        assert!(can_enter(4,70,true,true,true));
        for verdict in [0,2,3,5]{assert!(!can_enter(verdict,70,true,true,true));}
        assert!(!can_enter(1,0,true,true,true));
        assert!(!can_enter(1,70,false,true,true));
        assert!(!can_enter(1,70,true,false,true));
        assert!(!can_enter(1,70,true,true,false));
    }
    #[test]fn freeze_time_and_confirmed_input(){
        let mut c=FreezeClock::new();
        for _ in 0..9{c.step(1);}
        assert_eq!(c.remaining,231);
        c.step(1);
        assert_eq!(c.remaining,225);
        let mut c=FreezeClock::new();
        for _ in 0..239{c.step(0);}
        assert_eq!(c.remaining,1);c.step(0);assert_eq!(c.remaining,0);
    }
}
