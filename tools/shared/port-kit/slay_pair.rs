/// One per live quest. Use the unique actor generation, never the species as identity.
#[derive(Default)]
pub struct Progress {
    actors:[u64;2],
    killed:u8,
    damage_met:bool,
    claimed:u8,
}
impl Progress {
    pub fn spawn(&mut self,set:&str,species:u16,actor:u64)->bool {
        let Some(i)=SETS.iter().position(|s|*s==set) else{return false};
        if species!=SPECIES || actor==0 || self.actors.contains(&actor) || self.actors[i]!=0{return false}
        self.actors[i]=actor;
        true
    }
    /// Invoke only on actual slay settlement, never on capture or destruction.
    pub fn slay(&mut self,actor:u64)->bool {
        let Some(i)=self.actors.iter().position(|&a|a!=0 && a==actor) else{return false};
        if self.killed & (1<<i)!=0{return false}
        self.killed|=1<<i;
        true
    }
    pub fn count(&self)->u32{self.killed.count_ones()}
    pub fn complete(&self)->bool{self.killed==3}
    /// Accept only a successful original 0x8004 verdict. No heuristic HP unit conversion.
    pub fn damage_verdict(&mut self,actor:u64,target:u16){
        if actor!=0 && self.actors.contains(&actor) && target==DAMAGE_TARGET{self.damage_met=true}
    }
    pub fn conditions(&self)->[bool;2]{[self.count()>=1,self.damage_met]}
    /// Call only during authorized payout. Lane zero stays native. Retry failed grants.
    pub fn pay_subs(&mut self,mut grant:impl FnMut(&str)->bool){
        for (i,met) in self.conditions().into_iter().enumerate(){
            if met && READY[i+1] && self.claimed&(1<<i)==0 && grant(REM[i+1]){
                self.claimed|=1<<i;
            }
        }
    }
}