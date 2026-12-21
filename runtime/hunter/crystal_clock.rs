// Called by the hunter status update, never by an animation or monster clock.
extern "C" fn hunter_step(step:&fhr::HunterStep) {
    let current=OWNER.with(|v|v.as_ref().and_then(|o|o.player));
    let Some((life,area))=current.filter(|(p,_)|*p==step.life) else{return};
    match in_hunt() {
        Some(true) if area==step.area => crystal::update(life,&CRYSTAL),
        Some(_) => crystal::clear(life),
        None => (),
    }
}
fn bind_step(id:fhr::Life){
    if !fhr::hunter_clock().is_some_and(|c|(c.bind)(&id,hunter_step)){
        crystal::clear(id);
    }
}