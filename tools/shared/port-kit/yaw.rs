fn yaw_query(id:u8, relative:Option<u16>,valid:u8,yaw:&[(u8,u16)])->Option<i32>{
    if id==valid {return Some(i32::from(relative.is_some()))}
    let &(_,threshold)=yaw.iter().find(|v|v.0==id)?;
    Some(match relative {
        None=>0,
        Some(d) if d.min(d.wrapping_neg())>=threshold=>1,
        Some(_)=>2,
    })
}
fn resolve_leaf(mut code:&[u8], relative:Option<u16>,after_turn:bool,valid:u8,yaw:&[(u8,u16)])->Option<(u8,bool)>{
    let angle=relative?;
    // The EMC guard wraps the entire conditional and its continuation.
    if code.starts_with(&[0x6f,0,valid,0x6f,1,1,0x6f]){
        code=code.get(6..)?.strip_suffix(&[0x6f,255,255])?;
    }
    if let [0x6f,0,q,0x6f,1,1,0,3,turn,0x6f,255,rest @ ..]=code{
        if !after_turn && yaw_query(*q,Some(angle),valid,yaw)?==1{return Some((*turn,true))}
        code=rest;
    } else if after_turn{return None}
    match code {
        [0,3,slot,255]|[0,3,slot]=>Some((*slot,false)),
        [0x6f,0,v,0x6f,1,1,0x6c,0,0,0,hi,0,3,left,0x6c,2,0,3,right,0x6c,255,0x6f,255] | [0x6f,0,v,0x6f,1,1,0x6c,0,0,0,hi,0,3,left,0x6c,2,0,3,right,0x6c,255,0x6f,255,255]
            if *v==valid=>Some((if angle<=u16::from(*hi)<<8{*left}else{*right},false)),
        _=>None
    }
}
