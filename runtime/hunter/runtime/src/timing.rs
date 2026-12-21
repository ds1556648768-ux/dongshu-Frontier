const KEY:u32=u32::from_le_bytes(*b"BRKP");
const DURATION:u16=1800;
const FIRST:u16=150;
const LAST:u16=1798;
const INTERVAL:u16=8;

const fn hp_at(step:u16)->u8{
    if step>=FIRST && step<=LAST && (step-FIRST)%INTERVAL==0{1}else{0}
}
const _:()={
    let mut i=1;
    let mut total=0u16;
    while i<=DURATION {
        total+=hp_at(i) as u16;
        i+=1;
    }
    assert!(total==207 && hp_at(FIRST-1)==0 && hp_at(FIRST)==1);
    assert!(hp_at(LAST)==1 && hp_at(LAST+1)==0 && hp_at(DURATION)==0);
};

