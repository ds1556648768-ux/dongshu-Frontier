use alloc::{collections::BTreeMap,ffi::CString,format};
use mhgu_sdk::quest::{QuestManager, is_valid_custom_quest_id};
use serde::Deserialize;

#[derive(Clone,Copy,Deserialize)]
enum Source {
    Frontier, Explorer, #[serde(rename="4G")] FourG, Online,
    Sunbreak, Original, Other,
}
impl Source {
    const fn row(self) -> usize {
        match self {Self::Frontier=>1,Self::Explorer=>2,Self::FourG=>3,
            Self::Online=>4,Self::Sunbreak=>5,Self::Original=>6,Self::Other=>7}
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {quest_id:u32,source:Source}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {version:u32,quests:alloc::vec::Vec<Entry>}

pub(super) fn load() -> BTreeMap<u32,usize> {
    // The team SDK's shared QuestManager read_romfs uses the current QST5
    // service (QST4 compatibility in SDK), bounded to 1 MiB by its provider.
    let Some(manager)=QuestManager::current() else {return BTreeMap::new()};
    let path=c"nativeNX/gu-quest-manager/quest-categories.json";
    let bytes=match manager.read_romfs(path) {
        Ok(Some(raw))=>raw,
        Ok(None)=>return BTreeMap::new(),
        Err(_)=>{forge::log::prelude::warn!("GUI quest categories unavailable");return BTreeMap::new()},
    };
    let Ok(config)=serde_json::from_slice::<Config>(&bytes) else {
        forge::log::prelude::warn!("GUI quest categories malformed; use legacy groups");return BTreeMap::new()
    };
    if config.version!=1 || config.quests.len()>16384 {
        forge::log::prelude::warn!("GUI quest categories version/size invalid");return BTreeMap::new()
    }
    let mut map=BTreeMap::new();
    for e in config.quests {
        if !is_valid_custom_quest_id(e.quest_id) || map.insert(e.quest_id,e.source.row()).is_some() {
            forge::log::prelude::warn!("GUI quest categories invalid/duplicate ID {}; use legacy groups",e.quest_id);
            return BTreeMap::new()
        }
    }
    forge::log::prelude::info!("GUI quest categories loaded {} explicit source rows",map.len());
    map
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {source:Source}

fn read_declaration(manager:&QuestManager,path:&str)->Option<usize>{
    let path=CString::new(path).ok()?;
    match manager.read_romfs(&path){
        Ok(Some(raw)) if raw.len()<=1024 => match serde_json::from_slice::<Declaration>(&raw){
            Ok(d)=>Some(d.source.row()),
            Err(_)=>{forge::log::prelude::warn!("GUI quest category invalid {:?}",path);None}
        },
        Ok(Some(_))|Err(_)=>{forge::log::prelude::warn!("GUI quest category unreadable {:?}",path);None},
        Ok(None)=>None,
    }
}

/// Called only for actual visible registered custom quests, once per menu.
/// Player aggregate override (if present) wins; otherwise direct author
/// metadata wins over the manager-generated missing-file fallback.
pub(super) fn resolve(id:u32,map:&mut BTreeMap<u32,usize>,fallback:usize) {
    if map.contains_key(&id){return}
    let value=QuestManager::current().and_then(|manager|
        read_declaration(&manager,&format!("nativeNX/table/quest-category/{id}.json"))
        .or_else(||read_declaration(&manager,&format!("nativeNX/gu-quest-manager/generated/{id}.json")))
    );
    map.insert(id,value.unwrap_or(fallback));
}
