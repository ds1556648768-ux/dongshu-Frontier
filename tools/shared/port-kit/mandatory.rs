// Include the generated source contract in the quest host. One object per live quest.
// A receipt is issued by the trusted native objective owner only, never by a reward callback.
pub struct Progress {
    epoch:u64, birth:u64, done:[bool;GOALS.len()], submitted:bool,
}
impl Progress {
    pub fn new(epoch:u64,birth:u64)->Option<Self>{
        (epoch!=0 && birth!=0).then_some(Self{epoch,birth,done:[false;GOALS.len()],submitted:false})
    }
    pub fn verdict(&mut self,epoch:u64,birth:u64,slot:usize,goal:[u32;3],completed:bool)->bool{
        if !completed || self.submitted || self.epoch!=epoch || self.birth!=birth ||
            GOALS.get(slot)!=Some(&goal) || self.done[slot]{return false}
        self.done[slot]=true;
        true
    }
    pub fn settle(&mut self,epoch:u64,submit:impl FnOnce()->bool)->bool{
        if epoch!=self.epoch || self.submitted || !self.done.iter().all(|x|*x){return false}
        self.submitted=submit();
        self.submitted
    }
}

impl Progress{
    // HD 10AB4877..488F. Baseline minus live HP. Do not sum hit amounts.
    pub fn damage(&mut self,q:u64,b:u64,base:u32,hp:u32,num:u32,den:u32){
        if num==0 || den==0 || hp>=base{return}
        let actual=u64::from(base-hp)*u64::from(num);
        for (i,g) in GOALS.iter().enumerate().skip(1){
            if g[0]==0x8004 && actual>=u64::from(g[2])*100*u64::from(den){
                self.verdict(q,b,i,*g,true);
            }
        }
    }
    pub fn conditions(&self)->[bool;3]{self.done}
    pub(crate) fn reserve(&mut self,q:u64)->bool{self.settle(q,||true)}
    pub(crate) fn retry(&mut self){self.submitted=false}
}
