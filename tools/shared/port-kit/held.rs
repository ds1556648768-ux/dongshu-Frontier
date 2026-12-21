//! HLD1 scale track only. Age is measured from actual particle birth,
//! excluding delay. Lifetime expiry belongs to the particle owner.
pub struct Held<'a>{
    pub delay:u32,pub life:u32,pub period:u32,pub proportional:bool,
    pub index:u32,pub random:[f32;3], runs:&'a [u8],
}
fn word(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().unwrap())}
fn vec3(b:&[u8],i:usize)->[f32;3]{core::array::from_fn(|k|f32::from_bits(word(b,i+4*k)))}
impl<'a> Held<'a>{
    pub fn read(b:&'a [u8])->Option<Self>{
        let runs=b.get(40..)?;
        if &b[..4]!=b"HLD1" || runs.len()!=16usize.checked_mul(word(b,16) as usize)? ||
            word(b,20)>1 || word(b,8)==0 || word(b,12)==0{return None}
        let mut sum=0u32;
        for r in runs.chunks_exact(16){
            let n=word(r,0);
            if n==0{return None}
            sum=sum.checked_add(n)?;
        }
        if sum!=word(b,12){return None}
        Some(Self{delay:word(b,4),life:word(b,8),period:sum,proportional:word(b,20)==1,
            index:word(b,24),random:vec3(b,28),runs})
    }
    /// Preserve GU's (minimum,width) convention. Use the SAME random draw
    /// per axis throughout this particle's lifetime, including all cycles.
    pub fn range(&self,age:u32)->[[f32;2];3]{
        let mut t=age%self.period;
        for r in self.runs.chunks_exact(16){
            let n=word(r,0);
            if t<n{
                let values=vec3(r,4);
                return core::array::from_fn(|i|{
                    let v=values[i];
                    let spread=if self.proportional{v*self.random[i]}else{self.random[i]};
                    [v-spread,2.*spread]
                })
            }
            t-=n;
        }
        unreachable!()
    }
}
