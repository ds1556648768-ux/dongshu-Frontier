//! Royal hunter aid through GU's native A-button gather interaction.
use mhgu_sdk::{
    gather::{GatherDropRow, GatherKind, GatherNodeHandle, GatherNodeSpec},
    hunter::Hunter,
    sync::Shared,
    weapon::style::{action, input::{Pad, PadButton}},
};

// Original 0x648 table +28, same world coordinates used by the frozen room.
pub(super) const RADIUS: f32 = 80.0;
const HEIGHT: f32 = 160.0;
// The SDK requires a terminated table when allocating a node. The private
// node's settlement is intercepted before GU can read the table or award loot.
static DROPS: [GatherDropRow; 2] = [GatherDropRow::new(100, 1, 0), GatherDropRow::END];

#[derive(Clone, Copy)]
pub(super) struct Target {
    pub slot: u8,
    pub actor: u32,
    pub episode: u32,
    pub position: [f32; 3],
}

impl Target {
    fn same_episode(self, other: Self) -> bool {
        (self.slot, self.actor, self.episode) == (other.slot, other.actor, other.episode)
    }

    pub(super) fn in_reach(self, position: [f32; 3]) -> bool {
        // 319278 tests a horizontal cylinder with a half-open height interval.
        let [x, y, z] = position;
        let [a, b, c] = self.position;
        let dx = x - a;
        let dz = z - c;
        y >= b - HEIGHT / 2.0 && y < b + HEIGHT / 2.0 && dx * dx + dz * dz <= RADIUS * RADIUS
    }
}

#[derive(Clone, Copy)]
struct Node {
    target: Target,
    handle: GatherNodeHandle,
    completed: bool,
}

#[derive(Clone, Copy)]
struct Attempt {
    node: Node,
}

#[derive(Default)]
struct State {
    actor: u32,
    nodes: [Option<Node>; 4],
    attempt: Option<Attempt>,
    completion: Option<Target>,
}

static STATE: Shared<Option<State>> = Shared::new(None);

/// The process owns one set of local interaction nodes for the two royal quests.
#[derive(Default)]
pub(super) struct Aid;

impl Aid {
    pub(super) fn clear(&mut self) {
        if let Some(state) = STATE.with(Option::take) {
            for node in state.nodes.into_iter().flatten() {
                node.handle.unregister();
            }
        }
    }

    pub(super) fn pressing(local:Hunter<'_>)->Option<Target>{
        let actor=local.actor_address();
        if !matches!(local.current_action(),(1,83|84)) || !unsafe{Pad::sample(actor)}.held(PadButton::A){
            return None
        }
        STATE.with(|state|{
            let s=state.as_ref().filter(|s|s.actor==actor)?;
            let attempt=s.attempt?;
            let node=s.nodes[attempt.node.target.slot as usize]?;
            (node.handle==attempt.node.handle && node.target.same_episode(attempt.node.target) && node.handle.is_active()
                && !node.completed && node.target.in_reach(local.character().position())).then_some(node.target)
        })
    }

    /// Supply the current live defeat episodes and their fixed down positions.
    /// Call on the game thread in the royal arena. Call clear on leaving it.
    pub(super) unsafe fn update(
        &mut self,
        local: Hunter<'_>,
        candidates: &[Target],
    ) -> Option<Target> {
        if !local.is_quest() || !unsafe { local.is_alive() } || local.area() != 1 || is_prowler(local) {
            self.clear();
            return None;
        }
        let actor = local.actor_address();
        if clips(actor).is_none(){self.clear();return None}
        if STATE.with(|state| state.as_ref().is_some_and(|s| s.actor != actor)) {
            self.clear();
        }
        STATE.with(|state| {
            let s = state.get_or_insert_with(|| State { actor, ..State::default() });
            for (slot, entry) in s.nodes.iter_mut().enumerate() {
                let target = candidates.iter().copied().find(|target| {
                    usize::from(target.slot) == slot && target.actor != 0 && target.actor != actor
                });
                if let Some(old) = *entry {
                    if target.is_some_and(|target| old.target.same_episode(target)
                        && old.target.in_reach(target.position))
                        && (old.completed || old.handle.is_active())
                    {
                        continue;
                    }
                    old.handle.unregister();
                    *entry = None;
                }
                if let Some(target) = target {
                    let spec = GatherNodeSpec {
                        area: local.area(),
                        position: target.position,
                        radius: RADIUS,
                        height: HEIGHT,
                        count: 1,
                        lifetime_frames: -1.0,
                        kind: GatherKind::Carve,
                        drops: &DROPS,
                    };
                    *entry = GatherNodeHandle::spawn(&spec)
                        .map(|handle| Node { target, handle, completed: false });
                }
            }
            s.completion.take().filter(|receipt| {
                candidates.iter().any(|target| receipt.same_episode(*target))
            })
        })
    }
}

// GU's equipment runtime uses bit 3 here to distinguish Prowlers.
fn is_prowler(local: Hunter<'_>) -> bool {
    unsafe { ((local.actor_address() + 5068) as *const u8).read_volatile() & 8 != 0 }
}

// 2ED1C4 writes the selected gather handle here after resolving the A command.
fn selected_handle(actor: u32) -> i16 {
    unsafe { ((actor + 12974) as *const i16).read_volatile() }
}


// The GU interaction selects and faces the hunter. Only this private node
// replaces the carve animation with the two layers of MHF pltow.mot.
static BANK:action::MotionBanks<1>=action::MotionBanks::new([cr"player\mot\royal_aid\tower"]);
fn clips(actor:u32)->Option<[u16;3]> {
    if !mhgu_sdk::archive::bind(mhgu_sdk::archive::Route{
        namespace:c"royal_aid",archive:cr"arc\dongshu\royal_aid",dependency:None,
    }){return None}
    unsafe{Some([BANK.encode(actor,0,0)?,BANK.encode(actor,0,1)?,BANK.encode(actor,0,2)?])}
}
fn play(actor:u32,clip:u16)->bool {
    let request=u32::from(clip>>8)*1000+u32::from(clip&255);
    unsafe{action::play_motion(actor,request,0.,2.)==Some(clip)}
}
#[derive(Clone,Copy)]
struct Pose {actor:u32, clips:[u16;3], index:usize, prior:f32, loops:u8}
static POSE:Shared<Option<Pose>>=Shared::new(None);
pub(crate) fn progress(actor:u32)->Option<u8>{
    let p=POSE.with(|s|s.filter(|p|p.actor==actor))?;
    let local=unsafe{Hunter::from_raw(actor)}?;
    let c=local.character();
    if c.packed_motion()!=p.clips[p.index]{return None}
    let frame=c.motion_sample();
    Some(match p.index {
        0=>(frame*20./103.).min(20.) as u8,
        1=>20*(1+p.loops)+(frame*20./121.).min(19.) as u8,
        _=>100,
    })
}
fn finish(actor:u32)->u32 {
    POSE.with(|s|*s=None);
    STATE.with(|s|if let Some(state)=s {state.attempt=None;});
    // GU 2D4BE0, the standing exit of 2D4544.
    let exit:unsafe extern "C" fn(u32,u32,u32,u32,u32)->u32=
        unsafe{core::mem::transmute(forge::mem::text_addr()+0x2b6e94)};
    unsafe{exit(actor,0,4,0,0)}
}

#[forge::hook(offset = 0x2d4544)]
unsafe fn gather_action(actor:u32,variant:u32,crouched:u32,fast:u32)->u32 {
    if variant!=3 || crate::royal_rescue::royal_quest(forge::mem::text_addr())==0 {
        return original!(actor,variant,crouched,fast)
    }
    let phase=unsafe{action::phase(actor)};
    if phase==0 {
        REMOTE.with(|list|for r in list.iter_mut(){
            if r.actor==actor && r.clip==2 {*r=Remote::default();}
        });
    }
    if let Some(index)=REMOTE.with(|list|list.iter().position(|v|v.actor==actor && v.left!=0)){
        if phase==0 {original!(actor,variant,crouched,fast);}
        if let Some(h)=unsafe{Hunter::from_raw(actor)} && let Some(bank)=clips(actor) {
            let c=h.character();
            let target=REMOTE.with(|list|{
                let state=&mut list[index];
                if state.clip==0 && c.packed_motion()==bank[0] && c.motion_ended(){state.clip=1;}
                state.clip
            });
            if c.packed_motion()==bank[target] || play(actor,bank[target]) {return 0}
        }
        if phase==0 {return 0}
    }
    if phase==0 {
        if POSE.with(|s|s.is_some_and(|v|v.actor==actor)){POSE.with(|s|*s=None);}
        let node=STATE.with(|s|{
            let st=s.as_mut().filter(|v|v.actor==actor)?;
            st.attempt=None;
            st.nodes.iter().flatten().copied().find(|v|v.handle.raw()==selected_handle(actor)
                && !v.completed && v.handle.is_active())
        });
        let Some(node)=node else{return original!(actor,variant,crouched,fast)};
        let Some(bank)=clips(actor) else{return finish(actor)};
        // Initialize GU action flags and facing, never advance its loot timer.
        original!(actor,variant,crouched,fast);
        if !play(actor,bank[0]) {return finish(actor)}
        POSE.with(|s|*s=Some(Pose{actor,clips:bank,index:0,prior:0.,loops:0}));
        STATE.with(|s|if let Some(st)=s {st.attempt=Some(Attempt{node});});
        return 0
    }
    let Some(mut p)=POSE.with(|s|s.filter(|p|p.actor==actor)) else{
        return original!(actor,variant,crouched,fast)
    };
    let Some(local)=(unsafe{Hunter::from_raw(actor)}) else{return finish(actor)};
    let c=local.character();
    if c.packed_motion()!=p.clips[p.index] {return finish(actor)}
    if p.index==2 {
        return if c.motion_ended(){finish(actor)}else{0}
    }
    let Some(target)=Aid::pressing(local).filter(|_|unsafe{local.is_alive()}) else{
        return finish(actor)
    };
    if p.index==0 && c.motion_ended(){
        if !play(actor,p.clips[1]) {return finish(actor)}
        p.index=1;
    } else if p.index==1 {
        let frame=c.motion_sample();
        if frame<p.prior {p.loops+=1;}
        p.prior=frame;
        // MHF table 0x648 -> +48 = 5. The entry clip counts once.
        if p.loops>=4 {
            if !play(actor,p.clips[2]) {return finish(actor)}
            p.index=2;
            // Frontier 0:205 starts 2002 and consumes the medicine.
            STATE.with(|s|{
                let Some(st)=s.as_mut() else{return};
                st.attempt=None;
                if let Some(node)=st.nodes[target.slot as usize].as_mut()
                    && node.target.same_episode(target) && !node.completed {
                    node.completed=true;
                    node.handle.set_enabled(false);
                    st.completion=Some(target);
                }
            });
        }
    }
    POSE.with(|s|*s=Some(p));
    0
}

// Peer copies are presentation only. They may not debit inventory or
// complete a rescue on the observer's behalf.
#[derive(Clone,Copy,Default)]
struct Remote {actor:u32, episode:u8, clip:usize, left:u32}
static REMOTE:Shared<[Remote;4]>=Shared::new([Remote{actor:0,episode:0,clip:0,left:0};4]);
pub(super) fn peers(roster:&mhgu_sdk::weapon::style::remote::Roster,
    events:&[Option<crate::royal_net::Event>],rate:u32){
    use crate::royal_net::{PRESS,STOP,AID,BALL};
    REMOTE.with(|list|{
        for (i,r) in list.iter_mut().enumerate(){
            r.left=r.left.saturating_sub(1);
            if r.left==0 || roster.peer(i)!=Some(r.actor) {*r=Remote::default();}
        }
        for e in events.iter().flatten(){
            if roster.peer(e.slot)!=Some(e.actor){continue}
            let r=&mut list[e.slot];
            if e.kind==STOP {
                if r.clip!=2 && r.episode==e.episode {*r=Remote::default();}
            } else if e.kind>=PRESS {
                if r.actor!=e.actor || r.episode!=e.episode {
                    *r=Remote{actor:e.actor,episode:e.episode,..Default::default()};
                }
                if r.clip!=2 {r.left=rate/2;}
            } else if (AID..BALL).contains(&e.kind) && r.episode==e.episode {
                r.clip=2;r.left=rate*4;
            }
        }
    });
}
pub(super) fn reset_pose(){
    POSE.with(|s|*s=None);
    REMOTE.with(|s|*s=[Remote::default();4]);
}
pub(super) fn install(){
    forge::install_hook!(forge::mem::text_addr(),gather_action);
}
