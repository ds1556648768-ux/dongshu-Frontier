//! Royal-rescue presentation on the native GU quest HUD0.
use alloc::{format, string::String};
use mhgu_sdk::{service::on_game_thread, sync::Shared};

use super::royal_rescue::royal_quest;

const VITAL_WIDGET: u32 = 0x1777d58;
const HUD_ROOT: u32 = 10;
const LABEL_TEMPLATE: u32 = 16; // hud0.gui: pl_name
const BAR_TEMPLATE: u32 = 5; // hud0.gui: vital_gauge
const WIDTH: f32 = 256.;
const TRACK: u32 = 0xe025333d;
const WAIT_COLOR: u32 = 0xff7beed3;
const HELP_COLOR: u32 = 0xff64cfff;

#[derive(Clone, Copy, Default)]
pub struct Snapshot {
    pub wait: Option<Wait>,
    pub help: Option<Help>,
    pub peers: u8,
    pub nearby_medicine: Option<bool>,
    pub notice: Option<Notice>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Wait {
    pub seconds: u8,
    pub percent: u8,
    pub can_return: bool,
    pub assisted: bool,
}

#[derive(Clone, Copy)]
pub struct Help {
    pub presses: u8,
    pub required: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Woke,
    Returned,
    PeerWoke,
    PeerReturned,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Hall {
    Door, Stall(u32), Group(&'static str,u32),
    Buy{name:&'static str,held:u32,cap:u8,qty:u32,price:u32,points:u32},
}
pub fn hall(hint:Option<Hall>){FEED.with(|feed|feed.hall=hint);}

struct Feed {
    hall: Option<Hall>,
    snapshot: Snapshot,
    notice: Option<(Notice, u32)>,
}

static FEED: Shared<Feed> = Shared::new(Feed {
    hall: None,
    snapshot: Snapshot { wait: None, help: None, peers: 0, nearby_medicine: None, notice: None },
    notice: None,
});

pub fn tick(state: Snapshot) {
    FEED.with(|feed| {
        feed.snapshot = state;
        if let Some(notice) = state.notice {
            let base = forge::mem::text_addr();
            let system = read::<u32>(base + 0x2126764, 0);
            let rate = if system != 0 && read::<f32>(system, 56) == 60. { 60 } else { 30 };
            feed.notice = Some((notice, 3 * rate));
        }
    });
}

pub fn clear() {
    FEED.with(|feed| {
        feed.snapshot = Snapshot::default();
        feed.notice = None;
    });
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Label {
    Hall(Hall),
    Controls(&'static str),
    Waiting { seconds: u8, can_return: bool, assisted: bool },
    Helping(u8),
    Nearby(bool),
    Peers(u8),
    Event(Notice),
}

impl Label {
    fn text(self) -> String {
        match self {
            Self::Controls(keys) => String::from(keys),
            Self::Hall(Hall::Door) => String::from("是否进入冰封房间？"),
            Self::Hall(Hall::Stall(points)) => format!("A 点数商店　{points} Gm"),
            Self::Hall(Hall::Group(name,points)) => format!("点数商店　{name}　{points} Gm"),
            Self::Hall(Hall::Buy{name,held,cap,qty,price,points}) => {
                if held>=u32::from(cap){format!("{name}　已满　{points} Gm")}
                else if qty==0 {format!("{name}　{price} Gm　点数不足")}
                else {format!("{name} ×{qty}　{} / {points} Gm　持有 {held}",qty*price)}
            }
            Self::Waiting { seconds, can_return, assisted } => {
                let status = if assisted { "救助中" } else { "失神　等待救助" };
                let button = if can_return { "　按 A 提前回归" } else { "" };
                format!("{status}　剩余 {seconds} 秒{button}")
            }
            Self::Helping(percent) => format!("救助同伴　{percent}%"),
            Self::Nearby(true) => String::from("长按 A 救助同伴　消耗回神药 ×1"),
            Self::Nearby(false) => String::from("缺少回神药　可用回神球救助"),
            Self::Peers(peers) => format!("{peers} 名同伴失神"),
            Self::Event(notice) => String::from(match notice {
                Notice::Woke => "已在原地救醒",
                Notice::Returned => "已回归　任务时间减少 60 秒",
                Notice::PeerWoke => "同伴已救醒",
                Notice::PeerReturned => "同伴已回归　任务时间减少 60 秒",
            }),
        }
    }
}

#[derive(Clone, Copy)]
struct View {
    main: Option<Label>,
    secondary: Option<Label>,
    progress: Option<(u8, u32)>,
}

impl View {
    fn sample(visible: bool) -> Self {
        if !visible {
            return Self { main: None, secondary: None, progress: None };
        }
        FEED.with(|feed| {
            if let Some(page)=feed.hall {
                let keys=match page {
                    Hall::Door=>Some("A 进入　B 取消"),
                    Hall::Stall(_)=>None,
                    Hall::Group(..)=>Some("A 选择　X 下一类　B 退出"),
                    Hall::Buy{..}=>Some("A 购买　X 下一件　B 返回"),
                };
                return Self{main:Some(Label::Hall(page)),secondary:keys.map(Label::Controls),progress:None};
            }
            let s = feed.snapshot;
            let peers = s.nearby_medicine.filter(|_|s.help.is_none()).map(Label::Nearby)
                .or_else(||(s.peers != 0).then_some(Label::Peers(s.peers)));
            let (main, progress) = if let Some(w) = s.wait {
                (
                    Some(Label::Waiting {
                        seconds: w.seconds,
                        can_return: w.can_return,
                        assisted: w.assisted,
                    }),
                    Some((w.percent.min(100), WAIT_COLOR)),
                )
            } else if let Some(h) = s.help {
                let percent = (100 * u16::from(h.presses) / u16::from(h.required.max(1)))
                    .min(100) as u8;
                (Some(Label::Helping(percent)), Some((percent, HELP_COLOR)))
            } else {
                (None, None)
            };
            let event = feed.notice.map(|(event, remaining)| {
                feed.notice = (remaining > 1).then_some((event, remaining - 1));
                Label::Event(event)
            });
            Self {
                main: main.or(event).or(peers),
                secondary: if main.is_some() { event.or(peers) } else { event.and(peers) },
                progress,
            }
        })
    }
}

fn read<T: Copy>(address: u32, offset: u32) -> T {
    unsafe { ((address + offset) as *const T).read_unaligned() }
}

fn write(address: u32, offset: u32, value: u32) {
    unsafe { ((address + offset) as *mut u32).write_unaligned(value) }
}

macro_rules! gu {
    ($offset:literal, $($arg:expr),+ $(,)?) => {{
        let function = core::mem::transmute::<u32, unsafe extern "C" fn($(gu!(@type $arg)),+) -> u32>(
            forge::mem::text_addr() + $offset,
        );
        function($($arg),+)
    }};
    (@type $_arg:expr) => { u32 };
}

fn status_layout(layout: u32) -> bool {
    let count = read::<u32>(layout, 608);
    let widgets = read::<u32>(layout, 620);
    widgets != 0 && count <= 96 && (0..count).any(|i| {
        let widget = read::<u32>(widgets, 4 * i);
        widget != 0 && read::<u32>(widget, 0) == forge::mem::text_addr() + VITAL_WIDGET
    })
}

fn group_node(layout: u32, index: u32) -> u32 {
    let stock = read::<u32>(layout, 664);
    if index < stock {
        if read::<u32>(layout, 248) == 0 {
            return 0;
        }
    } else if index - stock >= read::<u32>(layout, 648) || read::<u32>(layout, 660) == 0 {
        return 0;
    }
    unsafe { gu!(0x544fe8, layout, index) }
}

#[derive(Clone, Copy)]
struct Group {
    index: u32,
    node: u32,
}

impl Group {
    fn obtain(
        slot: &mut Option<Self>,
        layout: u32,
        root: u32,
        template: u32,
        needed: bool,
    ) -> Option<Self> {
        if slot.is_some_and(|g| group_node(layout, g.index) != g.node || read::<u32>(g.node, 104) != root) {
            *slot = None;
        }
        if slot.is_none() && needed {
            let allocator = forge::mem::text_addr() + 0x2123290;
            let index = unsafe { gu!(0x54501c, layout, u32::MAX, template, HUD_ROOT, allocator) };
            if index >= read::<u32>(layout, 664) {
                let node = group_node(layout, index);
                if node != 0 && read::<u32>(node, 104) == root {
                    *slot = Some(Self { index, node });
                }
            }
        }
        *slot
    }

    fn child(self, template: u32, count: u32, index: u32, classes: &[u32]) -> Option<u32> {
        if read::<u32>(self.node, 212) != template || unsafe { gu!(0xa38ffc, self.node) } != count {
            return None;
        }
        let members = read::<u32>(self.node, 216);
        if members == 0 {
            return None;
        }
        let child = read::<u32>(members, 4 * index);
        (child != 0 && classes.contains(&read::<u32>(child, 0).wrapping_sub(forge::mem::text_addr())))
            .then_some(child)
    }

    fn position(self, layout: u32, xy: [f32; 2]) {
        unsafe { gu!(0x545bcc, layout, self.index, xy.as_ptr() as u32) };
    }

    fn visible(self, layout: u32, visible: bool) {
        unsafe { gu!(0x54533c, layout, self.index, u32::from(visible)) };
    }
}

fn align(node: u32, kind: u32) {
    let flags = read::<u32>(node, 160);
    if flags & 15 != kind {
        write(node, 160, (flags & !15) | kind);
        write(node, 84, read::<u32>(node, 84) | 0x20000);
    }
}

struct Line {
    group: Option<Group>,
    painted: Option<(u32, Label)>,
}

impl Line {
    const fn new() -> Self {
        Self { group: None, painted: None }
    }

    fn paint(&mut self, layout: u32, root: u32, y: f32, label: Option<Label>) {
        let Some(group) = Group::obtain(&mut self.group, layout, root, LABEL_TEMPLATE, label.is_some())
        else { return };
        let text = label.and_then(|label| {
            Some((label, group.child(LABEL_TEMPLATE, 2, 1, &[0x178fdc8, 0x178fe58])?))
        });
        if let Some((label, message)) = text {
            if self.painted != Some((message, label)) {
                let text = label.text();
                let corner = [0.0_f32, 0.0];
                align(message, 1);
                group.position(layout, [640., y]);
                unsafe {
                    gu!(0x545d60, layout, group.index, 1, corner.as_ptr() as u32);
                    gu!(0xa537d0, message, text.as_ptr() as u32, text.len() as u32);
                }
                if matches!(label,Label::Hall(_)){
                    forge::log::prelude::info!("GU ICE132 HUD write {}",text);
                }
                self.painted = Some((message, label));
            }
        }
        group.visible(layout, text.is_some());
    }
}

fn rect(layout: u32, group: Group, part: u32, node: u32, x: f32, width: f32, color: u32) {
    let corner = [x, 0.];
    let size = [width, 8.];
    align(node, 0);
    unsafe {
        gu!(0x545d60, layout, group.index, part, corner.as_ptr() as u32);
        gu!(0xa4e214, node, size.as_ptr() as u32);
        gu!(0xa4e074, node, &color as *const u32 as u32);
    }
}

struct Panel {
    identity: (u32, u32, u32),
    main: Line,
    secondary: Line,
    bar: Option<Group>,
}

impl Panel {
    const fn new(identity: (u32, u32, u32)) -> Self {
        Self { identity, main: Line::new(), secondary: Line::new(), bar: None }
    }

    fn paint(&mut self, layout: u32, root: u32, asset: u32, view: View) {
        if self.identity != (layout, root, asset) {
            *self = Self::new((layout, root, asset));
        }
        self.main.paint(layout, root, 496., view.main);
        self.secondary.paint(layout, root, 551., view.secondary);
        let Some(bar) = Group::obtain(&mut self.bar, layout, root, BAR_TEMPLATE, view.progress.is_some())
        else { return };
        let track = view.progress.and_then(|(percent, color)| {
            let classes = [0x178fc48, 0x176c744];
            let front = bar.child(BAR_TEMPLATE, 3, 1, &classes)?;
            let back = bar.child(BAR_TEMPLATE, 3, 2, &classes)?;
            Some((percent, color, front, back))
        });
        if let Some((percent, color, front, back)) = track {
            let filled = WIDTH * f32::from(percent) / 100.;
            bar.position(layout, [640. - WIDTH / 2., 525.]);
            rect(layout, bar, 1, front, 0., filled, color);
            rect(layout, bar, 2, back, filled, WIDTH - filled, TRACK);
        }
        bar.visible(layout, track.is_some());
    }
}

static PANEL: Shared<Panel> = Shared::new(Panel::new((0, 0, 0)));

// 544CC8 calls this after the native HUD widgets update and before the
// resource animation tree advances. Keep SDK and weapon HUD hooks independent.
#[forge::hook(offset = 0x544358)]
unsafe fn update(layout: u32) -> u32 {
    if on_game_thread() && status_layout(layout) {
        let root = group_node(layout, HUD_ROOT);
        let asset = read::<u32>(layout, 240);
        if root != 0 && asset != 0 {
            let visible = read::<u32>(root, 84) & 3 == 3
                && royal_quest(forge::mem::text_addr()) != 0
                && unsafe { gu!(0x666380, 0) } != 0;
            let view = View::sample(visible);
            PANEL.with(|panel| panel.paint(layout, root, asset, view));
        }
    }
    original!(layout)
}

pub fn install() {
    forge::install_hook!(forge::mem::text_addr(), update);
}
