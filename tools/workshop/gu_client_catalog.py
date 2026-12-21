"""GU 1.4 client catalogue. Read native files, write new comparison overlays; never modify source."""
from __future__ import annotations
import argparse, hashlib, json, os, re, struct, tempfile, zlib
from collections import Counter, defaultdict
from copy import deepcopy
from dataclasses import dataclass, field
from pathlib import Path
import gu_workshop_weapondata as weapondata
import gu_quest_monster_stats as queststats
import gu_monster_mount as mounting
import gu_quest_player_cap as playercap

EXT, GMD, REM = 0x1BBFD18E, 0x242BB29A, 0x5B3C302D
KINDS = ['item', 'quest', 'weapon', 'armor']
STEPS = {0:(33,15),1:(33,15),2:(33,15),3:(33,15),4:(32,100),6:(32,100),7:(33,15),8:(34,17),9:(34,16),10:(33,31),11:(34,17),12:(33,16),13:(34,15),14:(34,17)}
NAME = {'item':'道具','weapon':'武器','armor':'防具','quest':'任务'}
PART = ['头','胸','手','腰','脚']
def h(b):return hashlib.sha256(b).hexdigest()
def u(b,o,f):return struct.unpack_from('<'+f,b,o)[0]
def rowcount(b,step):
    if len(b)<8 or (c:=u(b,4,'I'))>500000 or len(b)!=8+c*step:raise ValueError('未知定长表版本或长度')
    return c
def gmd(b):
    if b[:8]!=b'GMD\0\x02\x03\x01\0' or len(b)<41 or u(b,28,'I')!=0 or u(b,20,'I')!=0: raise ValueError('不支持的 GMD 版本或键表')
    s=41+u(b,36,'I');count=u(b,24,'I')
    if s>len(b) or b[s-1]!=0 or s+u(b,32,'I')!=len(b) or b[-1:]!=b'\0': raise ValueError('GMD 长度不一致')
    v=b[s:-1].split(b'\0')
    if len(v)!=count: raise ValueError('GMD 文本条数不一致')
    return b[:s],v
def pack_gmd(prefix,vals):
    raw=b'\0'.join(vals)+b'\0';pre=bytearray(prefix);struct.pack_into('<I',pre,32,len(raw));return bytes(pre)+raw
def arcent(b):
    if len(b)<12 or b[:6]!=b'ARC\0\x11\0':raise ValueError('未知 ARC 版本')
    n=u(b,6,'H');off=12+80*n
    if off>len(b):raise ValueError('ARC 目录越界')
    out={}
    for i in range(n):
        k,t,l,f,s=struct.unpack_from('<64s4I',b,12+80*i);k=k.split(b'\0')[0].decode('ascii');key=(k,t)
        if s<off or s+l>len(b) or key in out:raise ValueError('ARC 条目重叠目录、缺失或名称重复')
        out[key]=(f,b[s:s+l])
    return out
def unpack(e):
    flag,b=e;n=flag&0x1fffffff
    if len(b)!=n or b.startswith(b'\x78'):
        try: raw=zlib.decompress(b)
        except zlib.error:
            if len(b)!=n:raise
            raw=b
    else:raw=b
    if len(raw)!=n:raise ValueError('ARC 条目大小不一致')
    return raw
def rearc(b,replacements):
    es=arcent(b);head=12+80*len(es);out=bytearray(b[:head]);out.extend(bytes(-head%32768))
    for i,(k,(flag,packed)) in enumerate(es.items()):
        if k in replacements:
            val=replacements[k];flag=(flag&0xe0000000)|len(val);packed=zlib.compress(val)
        struct.pack_into('<III',out,12+80*i+68,len(packed),flag,len(out));out.extend(packed)
    fresh=arcent(out)
    for k,v in es.items():
        if k in replacements:
            if unpack(fresh[k])!=replacements[k]:raise ValueError('ARC 目标回读不一致')
        elif v!=fresh[k]:raise ValueError('ARC 未编辑资源发生变化')
    return bytes(out)

@dataclass(frozen=True)
class Place:
    rel:str
    mode:str
    index:object
    typ:str
    low:int=0
    high:int=0
    member:tuple|None=None
@dataclass
class Row:
    key:str
    kind:str
    name:str
    origin:str
    data:dict=field(default_factory=dict)
    writers:dict=field(default_factory=dict)
    notes:list=field(default_factory=list)
    def expose(self,k,value,*writers):
        self.data[k]=value
        if writers:self.writers[k]=list(writers)

def resolve_client_root(selected):
    """Accept the installed root, its normal launcher, or the retail ROMFS path."""
    path=Path(selected).expanduser().resolve()
    if path.is_file() and path.suffix.casefold() in ('.cmd','.bat','.exe'):
        path=path.parent
    candidates=[path,path/'Windows-MHGURecomp']
    if path.name.casefold()=='nativenx' and path.parent.name.casefold()=='romfs' and path.parent.parent.name.casefold()=='data':
        candidates.insert(0,path.parents[2])
    if path.name.casefold()=='romfs' and path.parent.name.casefold()=='data':
        candidates.insert(0,path.parents[1])
    for root in candidates:
        if (root/'data/romfs/nativeNX').is_dir():
            return root
    raise ValueError('请选择 GU 启动目录或包含 data/romfs/nativeNX 的客户端根目录')

class Catalog:
    def __init__(self,client,lang='chS',*,extra=None):
        if lang not in ('chS','chT','eng','fre','ger','ita','spa'):raise ValueError('不支持的本地化语言')
        self.client=resolve_client_root(client);self.lang=lang; self.raw={};self.layer={};self.paths={};self.files={};self.issues=[]
        self.all={};self.rows={};self._parts={};self._texts={};self._with_recipes=set()
        base=self.client/'data/romfs/nativeNX'
        layers=[('原版',base)]+[(m.name,m/'romfs/nativeNX') for m in sorted((self.client/'mods').glob('*'),key=lambda p:p.name.casefold()) if m.is_dir() and (m/'romfs/nativeNX').is_dir()]
        patterns=('table/weaponCreateW*.wcd','table/weaponProcessW*.wpd','table/armorCreateA*.acrd','table/itemData.itm',f'{lang}/table/itemData_{lang}.gmd','table/weapon*BaseData.w*d','table/weapon*LevelData.w*d',f'{lang}/table/weapon*MsgData.w*m',f'{lang}/table/weapon*MsgData_{lang}.gmd','table/armorSeriesData.asd',f'{lang}/table/armorSeriesData_{lang}.gmd','loc/arc/quest/q*.arc','loc/quest/questData/questData_*.ext',f'{lang}/quest/questData/questData_*_{lang}.gmd','table/item/**/*.json','table/quest/**/*.json','table/equipment/**/*.json',*weapondata.TABLE_PATTERNS,*queststats.PATTERNS)
        overlaps=set(); duplicate_entries={}
        for layer,r in layers:
            for pat in patterns:
                for f in r.glob(pat):
                    rel=f.relative_to(r).as_posix()
                    if f.resolve().is_relative_to(r.resolve()) and f.is_file():
                        if rel in self.files and self.layer[rel]!='原版' and self.layer[rel]!=layer:
                            overlaps.add(rel)
                            duplicate_entries.setdefault(rel,[(self.layer[rel],rel,self.files[rel])]).append((layer,rel,f))
                        self.files[rel]=f;self.layer[rel]=layer
        if duplicate_entries:
            from gu_workshop_staging import eligible_owned_pairs
            for rel,(owner,_,p) in eligible_owned_pairs(self.client,duplicate_entries).items():
                overlaps.discard(rel);self.files[rel]=p;self.layer[rel]=owner
        for rel in sorted(overlaps):self.files.pop(rel);self.layer.pop(rel);self.issues.append(rel+'：多个模组供应同一路径，未猜测加载顺序。')
        self._quest_conflicts={p.rsplit('.',1)[0] for p in overlaps}
        if extra:
            r=Path(extra)/'romfs/nativeNX'
            for p in r.rglob('*'):
                if p.is_file():
                    rel=p.relative_to(r).as_posix();self.files[rel]=p;self.layer[rel]='导出复查'
        self.quest_nan=();self.quest_base_cache={}
        self.guarded('任务怪物难度表',lambda:queststats.table_load(self,arcent,unpack))
        weapondata.load_tables(self)
        self._quest_caps=[]
        for fn in (self.items,self.weapons,self.armors,self.quests,self.manifests):
            fn()
        playercap.expose(self,Place)
        self._quest_caps.clear()
    def guarded(self,tag,fn):
        try:return fn()
        except (ValueError,KeyError,IndexError,OSError,TypeError,struct.error,zlib.error) as e:
            self.issues.append(f'{tag}：{e}')
    def get(self,rel):
        if rel not in self.raw:self.raw[rel]=self.files[rel].read_bytes()
        return self.raw[rel]
    def strings(self,r):
        if r not in self._texts:self._texts[r]=gmd(self.get(r))[1]
        return self._texts[r]
    def put(self,row):
        if row.key in self.all:
            self.rows.pop(row.key,None); self.issues.append(row.key+'：重复定义，禁止选择或编辑。');return
        self.rows[row.key]=row;self.all[row.key]=row
    def binary(self,row,k,b,rel,o,f,lo,hi,member=None,mirrors=()):
        val=u(b,o,f)
        locs=[Place(rel,'bin',o,f,lo,hi,member)]+[Place(m,'bin',o,f,lo,hi) for m in mirrors]
        row.expose(k,val,*locs)
    def string(self,row,k,s,idx,rel,member=None,mirrors=()):
        val=s[idx].decode('utf-8');row.expose(k,val,Place(rel,'text',idx,'str',member=member),*[Place(m,'text',idx,'str') for m in mirrors])
        if k=='name':row.name=val
    def items(self):
        t='table/itemData.itm';g=f'{self.lang}/table/itemData_{self.lang}.gmd'
        def run():
            b=self.get(t);s=self.strings(g);cnt=rowcount(b,44)
            if cnt!=2991 or len(s)!=cnt*2:raise ValueError('道具编号与文本不一致')
            for i in range(1,cnt):
                o=8+44*i
                if u(b,o,'I')!=i:raise ValueError(f'道具 {i} 表序不匹配')
                row=Row(f'item:{i}', 'item','',self.layer[t]);self.string(row,'name',s,i*2,g);self.string(row,'description',s,i*2+1,g)
                for k,p,f,lo,hi in [('rarity_byte',5,'B',0,11),('max_carry',6,'B',1,99),('icon_type',16,'B',0,255),('icon_color',17,'B',0,255),('sell_price',19,'I',0,2**32-1),('buy_price',23,'I',0,2**32-1)]:self.binary(row,k,b,t,o+p,f,lo,hi)
                self.put(row)
        self.guarded(t,run)
    def weapons(self):
        for w,(bs,ls) in STEPS.items():
            a=f'weapon{w:02}';ext=f'.w{w:02}';t='table/'+a+'BaseData'+ext+'d';lv='table/'+a+'LevelData'+ext+'d';m=f'{self.lang}/table/'+a+'MsgData'+ext+'m';g=f'{self.lang}/table/{a}MsgData_{self.lang}.gmd'
            def run():
                b=self.get(t);c=rowcount(b,bs);msg=self.get(m);s=self.strings(g);l=self.get(lv);lc=rowcount(l,ls)
                if rowcount(msg,4)!=c or len(s)%6:raise ValueError('消息索引数量不匹配')
                levels=defaultdict(list)
                for j in range(lc):
                    o=8+j*ls
                    levels[l[o+4]].append((l[o+5],o))
                for i in range(1,c):
                    o=8+i*bs;num=u(b,o,'I');mi=u(msg,8+i*4,'I')
                    if num!=i or mi*6+5>=len(s):raise ValueError(f'{a}:{i} 表序/消息索引不匹配')
                    row=Row(f'weapon:w{w:02}:{i}','weapon','',self.layer[t]);row.data['weapon_class']=w
                    for j,k in enumerate(('name','description','limit_name','limit_description','ultimate_name','ultimate_description')):self.string(row,k,s,mi*6+j,g)
                    self.binary(row,'rarity_byte',b,t,o+11,'B',0,11);self.binary(row,'price',b,t,o+12,'I',0,2**32-1)
                    row.data['model_id']=u(b,o+4,'H')
                    for lev,pos in levels[i]:
                        attack=6 if w in (4,6,10) else 8;prefix=f'lv{lev}.'
                        for k,p,f,lo,hi in [('attack',attack,'h',0,32767),('defense',attack+2,'B',0,255),('affinity',attack+3,'b',-100,100),('slots',10 if w in (4,6) else (12 if w==10 else ls-1),'B',0,3)]:
                            self.binary(row,prefix+k,l,lv,pos+p,f,lo,hi)
                    self.put(row)
            if t in self.files:self.guarded(t,run)
    def armors(self):
        t='table/armorSeriesData.asd';g=f'{self.lang}/table/armorSeriesData_{self.lang}.gmd'
        def run():
            b=self.get(t);s=self.strings(g);c=rowcount(b,127)
            if len(s)!=10*c:raise ValueError('防具表与文本条数不匹配')
            for i in range(1,c):
                o=8+i*127
                if u(b,o,'I')!=i:raise ValueError('防具系列行号不匹配')
                for j in range(5):
                    if b[o+6+j]!=1:continue
                    row=Row(f'armor:{i}:{j}','armor','',self.layer[t]);row.data.update(series=i,part=PART[j],model_id=u(b,o+11,'H'))
                    self.string(row,'name',s,i*10+j,g);self.string(row,'description',s,i*10+5+j,g)
                    self.binary(row,'series_price',b,t,o+17,'I',0,2**32-1)
                    self.binary(row,'series_rarity_byte',b,t,o+103,'B',0,10)
                    self.binary(row,'series_defense',b,t,o+106,'B',0,255)
                    self.binary(row,'slots',b,t,o+108+j,'B',0,3)
                    row.data['wearable']={'male':bool(b[o+13]),'female':bool(b[o+14]),'blademaster':bool(b[o+15]),'gunner':bool(b[o+16])}
                    row.data['shared_resist_override']=list(b[o+21:o+23])
                    for ix,element in enumerate(('fire','water','thunder','ice','dragon')):
                        self.binary(row,'series_resist_'+element,b,t,o+23+ix,'b',-128,127)
                    for ix in range(5):
                        row.data[f'skill_{ix+1}_type']=u(b,o+28+15*j+2*ix,'H')
                        self.binary(row,f'skill_{ix+1}_points',b,t,o+28+15*j+10+ix,'b',-128,127)
                    row.notes.append('series_price 是全系列共用，不是单部位价格。')
                    self.put(row)
        self.guarded(t,run)
    def quests(self):
        for rel in sorted(self.files):
            if not (m:=re.fullmatch(r'loc/arc/quest/q(\d+)\.arc',rel)):continue
            q=m[1];ident=int(q);row=Row(f'quest:{ident}','quest',q,self.layer[rel])
            def run():
                es=arcent(self.get(rel))
                extkey=(f'loc\\quest\\questData\\questData_{q}',EXT)
                msgkey=(f'{self.lang}\\quest\\questData\\questData_{q}_{self.lang}',GMD)
                if extkey not in es and msgkey not in es and any(k[0].lower().endswith('questlink_'+q) for k in es):
                    row.name=f'任务链接 {q}';row.data.update(record_type='questLink',archive=rel,member_count=len(es))
                    row.notes.append('此包只有任务链接和辅助资源，未包含该编号的任务正文或名称；只读。')
                    self.put(row);return
                for key,typ in ((extkey,'ext'),(msgkey,'gmd')):
                    b=unpack(es[key]); loose=key[0].replace('\\','/')+'.'+typ
                    if loose in self.files and self.get(loose)!=b:raise ValueError(f'ARC 与散文件不一致：{loose}')
                    mir=(loose,) if loose in self.files else ()
                    if typ=='gmd':
                        _,s=gmd(b)
                        if len(s)!=7:raise ValueError('任务文本布局不是7条')
                        for j,k in enumerate(('name','client','description','text3','objective_text','failure_text','sub_text')):self.string(row,k,s,j,rel,key,mirrors=mir)
                    elif u(b,12,'I')==ident and len(b)==369 and struct.unpack_from('<fI',b)==(203.0,1):
                        row.data['map_id']=b[20]
                        self._quest_caps.append((row,b,rel,key,mir))
                        queststats.expose(self,row,b,rel,key,mir,es,q,unpack)
                        for k,o in [('fee',49),('main_z',57),('sub_z',61),('main_hrp',77),('sub_hrp',81)]:self.binary(row,k,b,rel,o,'I',0,2**32-1,key,mir)
                    else:row.notes.append('未知 EXT 版本，数值只读。')
                for k,e in es.items():
                    if k[1]!=REM:continue
                    b=unpack(e)
                    if len(b)==184 and b[:8]==struct.pack('<fI',1.,1) and 1<=b[9]<=39 and u(b,24+4*b[9],'I')==0xff000000:
                        v=[list(struct.unpack_from('<HBB',b,24+4*i)) for i in range(b[9])];lab='reward:'+k[0].rsplit('\\',1)[-1]
                        if sum(x[2] for x in v)==100:row.expose(lab,v,Place(rel,'reward',0,'rewards',member=k))
                        else:row.data[lab]=v
                self.put(row)
            self.guarded(rel,run)
    def manifests(self):
        for rel in sorted(self.files):
            if not rel.startswith('table/') or not rel.endswith('.json'):continue
            def run():
                d=json.loads(self.get(rel));group=rel.split('/')[1];seq=None
                if group=='quest':
                    decl=d if isinstance(d,list) else d.get('quests',[])
                    if not isinstance(decl,list):raise ValueError('任务注册表不是数组')
                    for ix,x in enumerate(decl):
                        key=f"quest:{x['quest_id']}"; row=self.rows.get(key)
                        if not row:
                            if key in self.all:continue
                            row=Row(key,'quest',str(x['quest_id']),self.layer[rel],notes=['仅注册，未读到同号任务 ARC']);self.put(row)
                        if 'registration_file' in row.data:
                            self.rows.pop(key,None);raise ValueError('重复的任务注册 '+key)
                        row.data['registration_file']=rel;row.data['registration']=x
                        cat=x.get('category');base=((ix,) if isinstance(d,list) else ('quests',ix))
                        if x.get('star') is not None and cat in ('hub','village','training','special_permit','arena'):
                            keyname='counter_star';lim={'hub':(1,14),'village':(1,10),'training':(1,3),'special_permit':(1,18),'arena':(0,0)}[cat];row.expose(keyname,x['star'],Place(rel,'json',(*base,'star'),'int',*lim))
                    return
                if group=='item':seq=d.get('items') if isinstance(d,dict) else d;kind='item'
                elif group=='equipment' and '/weapon/' in rel:seq=d.get('equipments');kind='weapon'
                else:return
                if not isinstance(seq,list):raise ValueError('不支持的模组清单')
                parent=() if isinstance(d,list) else (('items',) if kind=='item' else ('equipments',))
                for i,x in enumerate(seq):
                    ident=x['id'];key=f'item:{ident}' if kind=='item' else 'weapon:w%02d:%d'%(d['weapon'],ident);row=Row(key,kind,'',self.layer[rel]);row.data['manifest']=rel
                    for k,v in x.items():
                        base=(*parent,i,k)
                        if k in ('name','description','details'):
                            label=k
                            if isinstance(v,str):row.expose(label,v,Place(rel,'json',base,'str'));row.name=v if k=='name' else row.name
                            elif isinstance(v,dict):
                                lang=next((l for l in (self.lang,'eng','default','chT','jpn') if l in v and isinstance(v[l],str)),None)
                                if lang:
                                    row.expose(label,v[lang],Place(rel,'json',(*base,lang),'str'));row.data[k+'_language']=lang
                                    if k=='name':row.name=v[lang]
                        elif type(v) is int and k in ('rarity','max_carry','sell_price','buy_price','icon_type','icon_color','price'):
                            lim={'rarity':(1,11),'max_carry':(1,99),'icon_type':(0,255),'icon_color':(0,255)}.get(k,(0,2**32-1));row.expose(k,v,Place(rel,'json',base,'int',*lim))
                        elif k=='forge_recipe' and kind=='weapon':
                            row.data[k]=v;self.json_materials(row,'forge',v,rel,base)
                        elif k=='levels' and kind=='weapon':
                            for j,vv in enumerate(v):
                                self.json_materials(row,f'lv{j+1}.upgrade',vv.get('upgrade_recipe'),rel,(*base,j,'upgrade_recipe'))
                                for kk in ['attack','defense','affinity','slots']:
                                    if kk not in vv:continue
                                    lo,hi={'attack':(0,32767),'defense':(0,255),'affinity':(-100,100),'slots':(0,3)}[kk]
                                    row.expose(f'lv{j+1}.{kk}',vv[kk],Place(rel,'json',(*base,j,kk),'int',lo,hi))
                            row.data[k]=v
                        else:row.data[k]=v
                    self.put(row)
            self.guarded(rel,run)
    def json_materials(self,row,label,v,rel,base):
        if not isinstance(v,dict) or not isinstance(v.get('materials'),list):return
        for n,pair in enumerate(v['materials']):
            if not isinstance(pair,list) or len(pair)!=2 or any(type(x) is not int for x in pair):continue
            for j,(key,low,high) in enumerate((('item',1,65535),('count',1,99))):
                row.expose(f'{label}.material{n+1}.{key}',pair[j],Place(rel,'json',(*base,'materials',n,j),'int',low,high))
    def details(self,key):
        row=self.rows[key]
        if row.kind=='quest' and key not in self._with_recipes:
            mounting.expose_mount(self,row,Place,queststats)
            self._with_recipes.add(key)
        if key in self._with_recipes or row.kind not in ('weapon','armor'):return row
        self._with_recipes.add(key)
        if row.kind=='weapon':self.guarded(key,lambda:weapondata.add_weapon_fields(self,row,Place))
        if 'manifest' in row.data:return row
        fields=key.split(':')
        def read(rel,step,offset,stride,group,n,base_type):
            if rel not in self.files:return
            b=self.get(rel)
            if b[:4]!=struct.pack('<f',1.):raise ValueError('配方版本不支持')
            for i in range(rowcount(b,step)):
                o=8+i*step
                if base_type=='armor':
                    aliases=set(struct.unpack_from('<4H',b,o))-{0}
                    if n not in aliases:continue
                    label=f'forge.r{i+1}'
                    if len(aliases)>1:
                        row.data[label+'.shared_series']=sorted(aliases)
                        if not any('共用配方' in note for note in row.notes):row.notes.append('同一部位的共用配方修改会影响标出的全部系列。')
                else:
                    ident,level=(u(b,o+2,'H'),u(b,o,'H')) if group=='forge' else (u(b,o,'H'),u(b,o+2,'H'))
                    if n!=ident:continue
                    label=f'lv{level}.{group}.r{i+1}'
                for j in range(4):
                    a=o+offset+stride*j;item,qty=struct.unpack_from('<HB',b,a)
                    if not item:continue
                    if not 1<=qty<=99 or f'item:{item}' not in self.rows:
                        row.notes.append(f'{label} 材料槽 {j+1} 无法验证，只读。');continue
                    self.binary(row,f'{label}.material{j+1}.item',b,rel,a,'H',1,65535)
                    self.binary(row,f'{label}.material{j+1}.count',b,rel,a+2,'B',1,99)
                    if base_type=='weapon' and group=='forge' and stride==4:
                        mode=b[a+3]
                        if mode in (0,1,2):
                            self.binary(row,f'{label}.material{j+1}.key_mode',b,rel,a+3,'B',0,2)
                        else:
                            row.notes.append(f'{label} 材料槽 {j+1} 的关键素材枚举未识别，保留原值。')
        if row.kind=='weapon':
            w=int(fields[1][1:]);num=int(fields[2])
            for g,fmt,step,off,st in [('forge',f'table/weaponCreateW{w:02}.wcd',38,6,4),('upgrade',f'table/weaponProcessW{w:02}.wpd',32,4,3)]:
                self.guarded(fmt,lambda:read(fmt,step,off,st,g,num,'weapon'))
        else:
            series,part=map(int,fields[1:])
            fmt=f'table/armorCreateA{part:02}.acrd'
            self.guarded(fmt,lambda:read(fmt,42,10,4,'forge',series,'armor'))
        return row
    def ammo_name(self,shell):return weapondata.ammo_name(self,shell)
    def ammo_choices(self,group):return weapondata.ammo_choices(self,group)
    def summary(self):
        return dict(counts=dict(Counter(r.kind for r in self.rows.values())),warnings=self.issues)
    def export(self,edits,out):
        """edits = {catalogue key: {field: value}}. No installation or in-place output."""
        out=Path(out).resolve()
        if out.exists() or out.is_relative_to(self.client) or not out.parent.is_dir():raise ValueError('请选择客户端以外、尚不存在的输出目录')
        edits={k:{f:v for f,v in fields.items() if self.details(k).data.get(f)!=v} for k,fields in edits.items()}
        changes=defaultdict(dict)
        for k,fields in edits.items():
            row=self.rows[k]
            if row.kind=='weapon':weapondata.validate_weapon_fields(row,fields)
            for f,v in fields.items():
                if f not in row.writers:raise ValueError('只读字段：'+f)
                if f=='counter_star' and row.data['registration'].get('category')=='hub' and v in (8,9,10): raise ValueError('集会所星级为 1–7、11–14')
                if '.material' in f and f.endswith('.item') and f'item:{v}' not in self.rows:raise ValueError('配方材料必须是已解析的道具 ID')
                for loc in row.writers[f]:
                    if loc.typ=='str':
                        if not isinstance(v,str) or not v.strip() or '\x00' in v or len(v.encode())>16384:raise ValueError('文本不能为空、包含零字符或过长')
                    elif loc.typ=='rewards':
                        if not isinstance(v,list) or len(v)!=len(row.data[f]) or not all(isinstance(x,list) and len(x)==3 and all(type(y) is int for y in x) and (f'item:{x[0]}' in self.rows) and 1<=x[1]<=99 and 1<=x[2]<=100 for x in v) or sum(x[2] for x in v)!=100:
                            raise ValueError('奖励须保持原条数；每行 [已收录道具ID,1–99数量,1–100权重] 且总权重100')
                    elif type(v) is not int or not loc.low<=v<=loc.high:raise ValueError(f'{f} 超范围 {loc.low}–{loc.high}')
                    if loc in changes[loc.rel] and changes[loc.rel][loc]!=v:raise ValueError('同一物理字段有不同修改')
                    changes[loc.rel][loc]=v
        if not changes:raise ValueError('没有修改')
        def editbytes(b,ls):
            family=next(iter(ls)).mode
            if family=='no_mount':
                if any(v!=1 or loc.mode!='no_mount' for loc,v in ls.items()):
                    raise ValueError('只支持移除已存在的骑乘段')
                return mounting.disable_mount(b)
            if family=='json':
                d=json.loads(b)
                for a,v in ls.items():
                    x=d
                    for s in a.index[:-1]:x=x[s]
                    x[a.index[-1]]=v
                raw=(json.dumps(d,ensure_ascii=False,indent=2)+'\n').encode()
                if json.loads(raw)!=d:raise ValueError('JSON回读失败')
                return raw
            if family=='text':
                prefix,ss=gmd(b)
                for a,v in ls.items():ss[a.index]=v.encode()
                raw=pack_gmd(prefix,ss)
                if gmd(raw)[1]!=ss:raise ValueError('GMD回读失败')
                return raw
            r=bytearray(b)
            for a,v in ls.items():
                if a.mode=='reward':
                    for i,x in enumerate(v):struct.pack_into('<HBB',r,24+4*i,*x)
                elif a.mode=='player_cap':struct.pack_into('<B',r,a.index,playercap.ENCODE[v])
                else:struct.pack_into('<'+a.typ,r,a.index,v)
            return bytes(r)
        # Guard every source used to interpret touched records as well as edited bytes.
        for rel,b in self.raw.items():
            if self.files[rel].read_bytes()!=b:raise ValueError('客户端已改变，请重新扫描：'+rel)
        report={'format':1,'not_installed':True,'language':self.lang,'edits':edits,'files':{}}
        with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
            dest=Path(tmp)/'bundle'
            for rel,ls in changes.items():
                b=self.get(rel)
                if any(a.member for a in ls):
                    es=arcent(b);groups=defaultdict(dict)
                    for a,v in ls.items():groups[a.member][a]=v
                    raw=rearc(b,{k:editbytes(unpack(es[k]),v) for k,v in groups.items()})
                else:raw=editbytes(b,ls)
                p=dest/'romfs/nativeNX'/rel;p.parent.mkdir(parents=True,exist_ok=True);p.write_bytes(raw)
                if p.read_bytes()!=raw:raise ValueError('写入后回读失败')
                report['files'][rel]={'base':self.layer[rel],'base_sha256':h(b),'output_sha256':h(raw)}
            verify=Catalog(self.client,self.lang,extra=dest)
            for key,fs in edits.items():
                for fld,v in fs.items():
                    if verify.details(key).data[fld]!=v:raise ValueError('导出叠加回读失败：'+key+'/'+fld)
            (dest/'catalog-diff.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),'utf-8')
            dest.rename(out)
        return report

def main():
    a=argparse.ArgumentParser();a.add_argument('--client',required=True);a.add_argument('--lang',default='chS');s=a.add_subparsers(dest='cmd',required=True);s.add_parser('summary')
    x=s.add_parser('show');x.add_argument('key')
    x=s.add_parser('find');x.add_argument('text');x.add_argument('--limit',type=int,default=25)
    x=s.add_parser('export');x.add_argument('edits');x.add_argument('out')
    args=a.parse_args();c=Catalog(args.client,args.lang)
    if args.cmd=='summary':r=c.summary()
    elif args.cmd=='show':
        row=c.details(args.key);r={'key':row.key,'source':row.origin,'data':row.data,'editable':list(row.writers),'notes':row.notes}
    elif args.cmd=='find':
        q=args.text.casefold();r=[(k,v.name,v.origin) for k,v in c.rows.items() if q in (k+' '+v.name).casefold()][:args.limit]
    else:r=c.export(json.loads(Path(args.edits).read_bytes()),args.out)
    print(json.dumps(r,ensure_ascii=False,indent=2))
if __name__=='__main__':main()
