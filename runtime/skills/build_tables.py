"""Build only the independent GU 1.4.0 RomFS overlay from pristine local files."""
import os, struct, sys
from pathlib import Path
HOME = Path(__file__).resolve().parent
sys.path.insert(0, str(HOME.parent/'equipment_workshop'))
from tool_activity import job
GAME = HOME.parent/'MHGU-1.4-Test/Windows-MHGURecomp'
BASE = GAME/'data/romfs/nativeNX'
OUT = HOME/'dist/2-frontier-skills/romfs/nativeNX'
# Tree names, first threshold, first active ID, active effect.
SKILLS = [
    ('闪转',10,333,'会心率提高30%。超出100%的部分\r\n转化为攻击力。'),
    ('巧击',15,334,'以无敌时间避开攻击后，\r\n短时间内攻击力提高20。'),
    ('巧流',15,335,'以无敌时间避开攻击后，\r\n恢复10点斩味。'),
    ('雌伏',10,336,'成功格挡时攻击力提高5，最多25。\r\n被击飞时清空。'),
    ('吸血',10,337,'攻击命中时有20%几率回复体力，\r\n同时提高攻击力。'),
    ('缠雷',10,339,'蓄满后物理肉质+5，强化移动与回避，\r\n加快收刀，免疫毒、麻痹和睡眠。'),
    ('不退',10,340,'攻击、会心各+100，正会心倍率1.5。\r\n软化肉质，附匠和火场怪力，毅力无效。')]
def write(path,blob):
    p=OUT/path
    p.parent.mkdir(parents=True,exist_ok=True)
    p.write_bytes(blob)

def extend(name,width,count,rows):
    path=Path('table')/name
    b=(BASE/path).read_bytes()
    if len(b)!=8+width*count or struct.unpack_from('<I',b,4)[0]!=count or any(len(r)!=width for r in rows):
        raise ValueError(name)
    write(path,b[:4]+struct.pack('<I',count+len(rows))+b[8:]+b''.join(rows))

def messages(lang,name,first,entries,source=None):
    path=Path(lang)/'table'/f'{name}_{lang}.gmd'
    b=(BASE/path).read_bytes() if source is None else source
    labels,n,hashsize,size=struct.unpack_from('<4I',b,20)
    fields=b[-size:-1].split(b'\0')
    if labels or hashsize or len(fields)!=n or b[-1]!=0:
        raise ValueError(path)
    if name=='itemData':
        if n!=5982 or any(fields[i].lower()!=b'dummy' for i in range(first*2,2*(first+len(entries)),2)):
            raise ValueError(f'Occupied decoration IDs in {path}')
    elif n!=2*first:
        raise ValueError(path)
    texts=[s.encode('utf-8') for pair in entries for s in pair]
    fields[2*first:2*first+len(texts)]=texts
    body=b'\0'.join(fields)+b'\0'
    header=bytearray(b[:-size])
    struct.pack_into('<I',header,24,len(fields))
    struct.pack_into('<I',header,32,len(body))
    if source is None:write(path,header+body)
    return header+body


def overlay_arc(rel,changes):
    import zlib
    src=(BASE/rel).read_bytes()
    assert src[:6]==b'ARC\x00\x11\x00'
    count=struct.unpack_from('<H',src,6)[0]
    offsets=range(12,12+count*80,80)
    out=bytearray(src[:min(struct.unpack_from('<I',src,p+76)[0] for p in offsets)])
    found=set()
    for p in offsets:
        tag,clen,flags,start=struct.unpack_from('<64s4xIII',src,p)
        key=tag.split(b'\0')[0].decode().replace('\\','/')
        payload=src[start:start+clen]
        if key in changes:
            old=zlib.decompress(payload)
            new=changes[key](old)
            payload=zlib.compress(new)
            flags=(flags&0xe0000000)|len(new)
            found.add(key)
        struct.pack_into('<III',out,p+68,len(payload),flags,len(out))
        out.extend(payload)
    if found!=changes.keys():raise ValueError((rel,found))
    write(rel,out)

def pack_resident():
    def table(path):
        def change(old):
            if old!=(BASE/path).read_bytes():raise ValueError(path)
            return (OUT/path).read_bytes()
        return change
    overlay_arc('loc/arc/resident.arc',{
        'table/decoData':table('table/decoData.deco'),
        'table/skillTypeData':table('table/skillTypeData.skt'),
        'table/skillData':table('table/skillData.skd')})
    overlay_arc('arc/facility/blacksmith.arc',{'table/decoCreate':table('table/decoCreate.dcd')})

def build(task, jewel_count=None, extra_tiers=None):
    extra_tiers = extra_tiers or {}
    if jewel_count is None:
        jewel_count = len(SKILLS)
    # 206 and 328 are GU sentinels. Give each an empty descriptor and text pair.
    trees=[bytes(19)]*4
    effect_ids=[skill for _,_,skill,_ in SKILLS]
    effect_ids.extend(skill for tiers in extra_tiers.values() for _,skill,*_ in tiers)
    active=[bytes(18) for _ in range(max(effect_ids)-327)]
    jewels, recipes=[],[]
    tree_text=[('','')]*4
    active_text=[('','')]*len(active)
    item_text=[]
    for i,(name,need,skill,desc) in enumerate(SKILLS):
        tree=210+i
        item=2889+i
        tiers=extra_tiers.get(tree, ())
        if tree==214:
            tiers=((20,338,"吸血+1","吸血+2",desc.replace("20%","30%")), )
        thresholds=[0 if p<need else next((effect for minimum,effect,*_ in reversed(tiers) if p>=minimum),skill) for p in (10,15,20,25)]
        trees.append(struct.pack('<IB7H',tree,0,0,0,0,*thresholds))
        tree_text.append((name,desc if tree!=214 else '攻击命中时有几率回复体力并提高攻击力。\r\n达到20点后提高发动几率。'))
        flags=bytes(0 if tree==212 and j>=11 else 1 for j in range(14))
        active[skill-328]=struct.pack('<I',skill)+flags
        active_text[skill-328]=(tiers[0][2] if tiers else name,desc)
        for _,effect,_,label,text in tiers:
            active[effect-328]=struct.pack('<I',effect)+flags
            active_text[effect-328]=(label,text)
        if i >= jewel_count:
            continue
        points=10 if tree==216 else 2
        jewels.append(struct.pack('<BBbBb',1,tree,points,0,0))
        # Single recipe, same layout as Grinder Jwl 1. Waterlight Jewel + Iron Ore.
        recipes.append(struct.pack('<HHHBHB6x',item,2,339,1,318,1))
        item_text.append((name+'珠【1】',name+f'技能点 +{points}。\r\n占用1个镶嵌孔。'))
    extend('skillTypeData.skt',19,206,trees)
    extend('skillData.skd',18,328,active)
    extend('decoData.deco',5,251,jewels)
    extend('decoCreate.dcd',16,275,recipes)
    pack_resident()
    task.update(1,detail='独立技能、珠子和配方')
    for i,lang in enumerate(('chS','chT','eng','fre','ger','ita','spa')):
        messages(lang,'skillTypeData',206,tree_text)
        messages(lang,'skillData',328,active_text)
        messages(lang,'itemData',2889,item_text)
        overlay_arc(f'{lang}/arc/resident_{lang}.arc',{
            f'{lang}/table/{n}_{lang}':lambda data,n=n,j=j,t=t:messages(lang,n,j,t,data)
            for n,j,t in [('skillTypeData',206,tree_text),('skillData',328,active_text),('itemData',2889,item_text)]})
        task.update(i+2,detail=lang)

if __name__=='__main__':
    with job('GU 边境技能','构建独立技能树和专属珠',8,caller=os.getenv('WORKSHOP_CALLER','Codex')) as task:
        build(task)
