"""GU v203: five 13-byte boss records, with separate indexes into resident NAN rows.
See mhgu-resource/src/quest.rs, tools/frontier_quest.py, verify_port.py and the
GU 1.4 routines 37539C, 57740, BAAAC, C04D8 and C0528.
"""
import math, re, struct, zlib
from decimal import Decimal, InvalidOperation
from pathlib import Path
from tkinter import ttk
from gu_monster_names import display_name
from gu_monster_mount import mount_end

NAN_PATH='loc/arc/resident.arc'
NAN_NAME=r'enemy\resident\em_nando_tbl'
NAN_TYPE=1661917115
DTT_TYPE=1223207977
PATTERNS=(NAN_PATH,'arc/enemy/em*.arc','enemy/dt_tune/*_dttune.*','enemy/data/*_dttune.*','enemy/resident/em_nando_tbl.*','loc/quest/questLink/questLink_*.qdl')
NAMES=('hp','attack','defense')
CAPTIONS=('初始血量','基础攻击倍率','承伤与耐性')
QDL=0x00E0BB1C
BOSS_SET=0x2553701D
KEY=re.compile(r'boss([1-5])\.(hp|attack|defense)_rank$')

def table_load(cat,arcent,unpack):
    cat.quest_nan=()
    cat.quest_base_cache={}
    cat.quest_mount_cache={}
    if NAN_PATH not in cat.files:return
    entries=arcent(cat.get(NAN_PATH))
    raw=unpack(entries[NAN_NAME,NAN_TYPE])
    if raw[:8]!=b'NAN\0\x01\x25\x08\x14' or len(raw)<16:
        raise ValueError('不支持的任务怪物难度表头')
    n=struct.unpack_from('<I',raw,8)[0]
    if not 1<=n<=256 or len(raw)!=16+32*n:raise ValueError('不支持的任务怪物难度表长度')
    loose=[cat.get(path) for path in cat.files if path.startswith('enemy/resident/em_nando_tbl.')]
    if 'enemy/resident/em_nando_tbl' in getattr(cat,'_quest_conflicts',set()) or any(b!=raw for b in loose):
        raise ValueError('独立难度表与 resident 不一致；暂不允许写入强度。')
    tbl=tuple(struct.unpack_from('<8f',raw,16+32*i) for i in range(n))
    if any(not math.isfinite(v) or v<=0 for a in tbl for v in a):raise ValueError('难度表含无效倍率')
    cat.quest_nan=tbl

def f32(v):
    return struct.unpack('<f',struct.pack('<f',v))[0]
def initial_hp(base,rate):
    return int(f32(f32(base)*rate))

def item_base(cat,tag):
    # Read just the DTT member, not every texture in the monster ARC.
    if tag in cat.quest_base_cache:return cat.quest_base_cache[tag]
    result=None
    path=cat.files.get('arc/enemy/'+tag+'.arc')
    if path:
        try:
            with path.open('rb') as f:
                h=f.read(12)
                if h[:6]!=b'ARC\0\x11\0':raise ValueError('ARC')
                count=struct.unpack_from('<H',h,6)[0]
                names={rf'enemy\dt_tune\{tag}_dttune',rf'enemy\data\{tag}_dttune'}
                alias=presets().get('dtt',{}).get(tag)
                if alias:names.add(alias)
                members=[]
                for _ in range(count):
                    s,t,stored,flags,offset=struct.unpack('<64s4I',f.read(80))
                    if t==DTT_TYPE and s.partition(b'\0')[0].decode('ascii') in names:
                        members.append((stored,flags,offset,(s.partition(b'\0')[0].decode('ascii'),t)))
                if len(members)!=1:raise ValueError('DTT member')
                size,flags,offset,member=members[0];n=flags&0x1fffffff
                if offset<12+80*count or not 60<=n<=2**20 or size>2**20:raise ValueError('DTT bounds')
                f.seek(offset);data=f.read(size)
                if len(data)!=size:raise ValueError('truncated DTT')
                if len(data)!=n or data[:1]==b'\x78':data=zlib.decompress(data)
                if len(data)!=n or data[:8]!=struct.pack('<4sI',b'DTT\0',20160620):raise ValueError('DTT layout')
                bases={x.replace('\\','/') for x in names}
                if bases & getattr(cat,'_quest_conflicts',set()):raise ValueError('overlap DTT')
                loose=False
                for p in cat.files:
                    if p.rsplit('.',1)[0] in bases:
                        loose=True
                        if cat.files[p].read_bytes()!=data:raise ValueError('DTT override')
                hp=struct.unpack_from('<i',data,56)[0]
                if hp>0:result=hp
                mount_end(data)
                cat.quest_mount_cache[tag]=(member,data[42],loose)
        except (OSError,ValueError,struct.error,zlib.error):pass
    cat.quest_base_cache[tag]=result
    return result

def expose(cat,row,data,rel,member,mirrors,entries,q,unpack):
    if not getattr(cat,'quest_nan',()):return
    qkey=(rf'loc\quest\questLink\questLink_{q}',QDL)
    if qkey not in entries:return
    link=unpack(entries[qkey]);loose=qkey[0].replace('\\','/')+'.qdl'
    if loose.rsplit('.',1)[0] in getattr(cat,'_quest_conflicts',set()) or (loose in cat.files and cat.get(loose)!=link):return
    if len(link)<108 or (len(link)-8)%20:return
    for slot in range(5):
        off=100+13*slot
        species=struct.unpack_from('<H',data,off)[0]
        if species in (0,0xffff):continue
        leaf=link[12+20*slot:28+20*slot].partition(b'\0')[0].decode('ascii',errors='replace')
        m=re.fullmatch(r'b_m\d+(em(\d{3})_(\d{2}))',leaf)
        if not m or species%256!=int(m[2]) or (rf'quest\boss\setEmMain\{leaf}',BOSS_SET) not in entries:
            continue
        ranks=data[off+5:off+8]
        if any(i>=len(cat.quest_nan) for i in ranks):
            row.notes.append(f'怪物槽 {slot+1} 的难度档越界，保留原字节。');continue
        p=f'boss{slot+1}.'
        row.data[p+'tag']=m[1]
        row.data[p+'species_id']=species
        for j,key in enumerate(NAMES):
            cat.binary(row,p+key+'_rank',data,rel,off+5+j,'B',0,len(cat.quest_nan)-1,member,mirrors)

def rate_text(rate):
    return format(rate,'.7g')
def read_choice(text,column,choices,rates,base,old):
    val=text.strip()
    if val in choices:return choices[val]
    ishp=column==0 and not (val.startswith(('×','x','X')) or val.lower().endswith('x'))
    val=val.lower().removeprefix('×').removeprefix('x').removesuffix('x').strip()
    if ishp:
        if base is None:raise ValueError('没有可靠的基础血量；请选择已有档或输入 ×倍率。')
        try:
            value=int(val)
            if value<1:raise ValueError()
        except ValueError:raise ValueError('请输入正整数血量，或使用 ×倍率。') from None
        mapped=[initial_hp(base,r) for r in rates]
    else:
        try:
            value=Decimal(val)
            if not value.is_finite() or value<=0:raise InvalidOperation
        except InvalidOperation:raise ValueError('请输入正数倍率，如 0.75。') from None
        mapped=[Decimal(rate_text(r)) for r in rates]
    hits=[i for i,v in enumerate(mapped) if v==value]
    if old in hits:return old
    if hits:return hits[0]
    sampled=sorted(set(mapped))
    low=max((v for v in sampled if v<value),default=None)
    high=min((v for v in sampled if v>value),default=None)
    raise ValueError('原表没有这个值；相邻可选：'+' / '.join(str(v) for v in (low,high) if v is not None)+'。未自动取整。')

import json
from functools import lru_cache

@lru_cache(maxsize=1)
def presets():
    return json.loads(Path(__file__).with_name('gu_balance.json').read_text('utf-8-sig'))

def phase_preview(rule,hp):
    parts=[]
    source=rule.get('max')
    if source:
        parts.append(f'边境 {source:,} HP → 当前 {hp/source:.2%}')
    if 'le' in rule:
        parts.append('剩余 ≤ '+' / '.join(str(hp*v//source) for v in rule['le']))
    if 'le_pct' in rule:
        parts.append('剩余 ≤ '+' / '.join(str(hp*v//100) for v in rule['le_pct']))
    if 'entry_cost' in rule:
        costs=[(hp*n+d-1)//d for n,d in rule['entry_cost']]
        parts.append(f'初段扣 {costs[0]}，后续按每次入形血量再扣 {costs[1]}')
    return '\n'.join(parts)



# GU 1.4 category 2: +12 part, +16 exhaust, +20 KO, +24 mount,
# +28 ordinary status. EXT contains a single shared index for these and defense.
THRESHOLDS=(('硬直',3),('气绝',5),('疲劳',4),('骑乘',6))

def linked_rank(table,tier,mount,old):
    """Select a real row, never mutate resident or synthesize independent ranks."""
    wanted=tier[7:11]
    def score(i):
        r=table[i]
        delta=sum((float(rate_text(r[col]))/goal-1)**2
                  for (_,col),goal in zip(THRESHOLDS,wanted) if mount or col!=6)
        return (abs(float(rate_text(r[2]))-tier[4]),delta,abs(r[7]-table[old][7]),i!=old,i)
    return min(range(len(table)),key=score)

def linked_text(before,after,mount):
    lines=[]
    for label,col in (*THRESHOLDS,('一般异常',7)):
        old,new=before[col],after[col]
        change=f'{(new/old-1)*100:+.1f}%' if old!=new else '不变'
        note='（不参与匹配）' if col==6 and not mount else ''
        lines.append(f'{label}  ×{rate_text(old)} → ×{rate_text(new)}  {change}{note}')
    return '\n'.join(lines)



def preset_form(box,page,row,p,base,table,values):
    cfg=presets()
    options={}
    for t,r in enumerate(cfg['tiers'],1):
        options[f'T{t}  {r[0]}  ×{r[2]}–{r[3]}']=(t,(r[5]+r[6])//2,r[3])
    preferred=''
    for name,t,h,a,q in cfg['targets']:
        label=f'T{t}  {name}  ×{a}'
        options[label]=(t,h,a)
        if q and row.key==f'quest:{q}' and p=='boss1.':preferred=label
    chooser=ttk.Combobox(box,state='readonly',values=tuple(options),width=30,height=14)
    chooser.set('选择预设…')
    chooser.grid(row=1,column=1,sticky='ew',pady=4)
    ttk.Label(box,text='难度预设').grid(row=1,column=0,sticky='w')
    info=ttk.Label(box,wraplength=355,foreground='#205977',justify='left')
    info.grid(row=2,column=0,columnspan=2,sticky='w')
    actual=ttk.Label(box,wraplength=355,justify='left')
    actual.grid(row=7,column=0,columnspan=2,sticky='w',pady=3)
    inputs=[page.inputs[p+n+'_rank'] for n in NAMES]
    origin=row.data[p+'defense_rank']
    key=p+'mount_disabled'
    page.keys.add(key)
    editable=key in row.writers
    if editable:
        modes=('保留原有骑乘','禁止骑乘 · 同物种全部任务')
    elif row.data.get(key)==1:
        modes=('已禁骑 · 原表无骑乘段',)
    else:
        modes=('无法核对 · 保持原样',)
    mount_mode=ttk.Combobox(box,state='readonly' if editable else 'disabled',width=26,values=modes)
    mount_mode.current(values[key] if editable else 0)
    if editable:
        page.inputs[key]=(mount_mode,mount_mode.current,'物种禁骑')
    def mount_active():
        return editable and mount_mode.current()==0
    ttk.Label(box,text='怪物端骑乘').grid(row=6,column=0,sticky='w')
    mount_mode.grid(row=6,column=1,sticky='ew',pady=4)
    def readout(event=None):
        try:
            idx=[read() for _,read,_ in inputs]
            hp,atk,defn=[table[k][j] for j,k in enumerate(idx)]
            life=f'{initial_hp(base,hp):,} HP' if base else f'血量 ×{rate_text(hp)}'
            text=f'任务实际值  {life}  攻 ×{rate_text(atk)}  承伤 ×{rate_text(defn)}'
            if chooser.get() in options:
                t,h,a=options[chooser.get()]
                if not base:text+='\n基础血量未知，血量档保持原选择。'
                elif initial_hp(base,hp)!=h:text+=f'\n血量差 {initial_hp(base,hp)-h:+,}'
                if abs(atk-a)>.00001:text+=f'  攻击差 {atk-a:+.3g}'
                if abs(defn-cfg['tiers'][t-1][4])>.00001:text+='  承伤与目标不同'
            mount=mount_active()
            text+=f'\n联动档 {idx[2]:03} · 原任务 → 当前选择\n'+linked_text(table[origin],table[idx[2]],mount)
            if editable and not mount:text+='\n导出时移除 '+row.data[p+'tag']+' 的骑乘段，影响共用此怪物资源的所有任务。'
            elif not editable and row.data.get(key)!=1:text+='\n骑乘数据未能可靠定位，保持原有能力。'
            rule=cfg.get('source_hp',{}).get(row.key.partition(':')[2])
            if rule and p=='boss1.' and base:
                text+='\n血线预览（需插件支持）\n'+phase_preview(rule,initial_hp(base,hp))
            actual.configure(text=text)
        except ValueError as e:actual.configure(text=str(e))
    def choose(event):
        t,h,a=options[chooser.get()]
        if editable and row.data[p+'tag'] in cfg.get('mount_unverified',[]):
            mount_mode.current(1)
        r=cfg['tiers'][t-1]
        info.configure(text=f'{r[1]} · 参考 {r[11]}\n目标 {h:,} HP  攻 ×{a}  承伤 ×{r[4]}\n联动目标 硬直 ×{r[7]}  气绝 ×{r[8]}  疲劳 ×{r[9]}  骑乘 ×{r[10]}')
        inputs[2][0].current(linked_rank(table,r,mount_active(),origin))
        for j,target in enumerate((h,a)):
            if not j and base is None:continue
            w=inputs[j][0]
            vals=[initial_hp(base,v[j]) if not j else float(rate_text(v[j])) for v in table]
            valid=[k for k,v in enumerate(vals) if j!=1 or v<=target]
            if valid:
                w.current(min(valid,key=lambda k:(abs(vals[k]-target),vals[k],k!=w.current())))
        readout()
    def rematch(event):
        if chooser.get() in options:
            tier=cfg['tiers'][options[chooser.get()][0]-1]
            inputs[2][0].current(linked_rank(table,tier,mount_active(),origin))
        readout()
    mount_mode.bind('<<ComboboxSelected>>',rematch)
    chooser.bind('<<ComboboxSelected>>',choose)
    for w,_,_ in inputs:
        for ev in ('<<ComboboxSelected>>','<KeyRelease>','<FocusOut>'):w.bind(ev,readout,add='+')
    if preferred:
        t,h,a=options[preferred]
        info.configure(text=f'推荐 {preferred} · {h:,} HP · 承伤 ×{cfg["tiers"][t-1][4]}。插件需同步。')
    readout()



def add_form(page,catalog,row,values):
    for i in range(1,6):
        p=f'boss{i}.'
        if p+'tag' not in values:continue
        tag=values[p+'tag'];species=values[p+'species_id']
        # QDL _01/_02 often selects a spawn-set variant, not an actor model variant.
        # Mismatches are still real slots: expose quest rates, never invent a base HP.
        concordant=(tag==f'em{species%256:03}_{species//256:02}')
        base=item_base(catalog,tag) if concordant else None
        name=display_name(catalog,species)
        label=f'怪物 {i}  ·  {name}' if name else f'怪物 {i}  ·  未收录名称（#{species}）'
        box=ttk.LabelFrame(page.form,text=label,padding=(10,6))
        box.pack(fill='x',pady=(0,7));box.columnconfigure(1,weight=1)
        summary='原表档位只作用于本任务的这个槽位。'
        if base is not None:summary+=f'  基础血量 {base:,}。'
        ttk.Label(box,text=summary,foreground='#536575',wraplength=355).grid(row=0,column=0,columnspan=2,sticky='w')
        page.keys.update((p+'tag',p+'species_id'))
        for j,n in enumerate(NAMES):
            key=p+n+'_rank'
            ranks=[data[j] for data in catalog.quest_nan]
            labels={}
            for k,rate in enumerate(ranks):
                label=f'档 {k:03}  ·  ×{rate_text(rate)}'
                if j==0 and base is not None:label+=f'  ·  {initial_hp(base,rate)} HP'
                if j==2:label+='  ·  '+'  '.join(f'{n}{rate_text(catalog.quest_nan[k][col])}' for n,col in THRESHOLDS)
                labels[label]=k
            combo=ttk.Combobox(box,values=tuple(labels),width=24)
            cur=values[key];combo.current(cur)
            caption=CAPTIONS[j] if j or base is not None else '血量倍率'
            ttk.Label(box,text=caption).grid(row=j+3,column=0,sticky='w',padx=(0,8),pady=3)
            combo.grid(row=j+3,column=1,sticky='ew')
            page.keys.add(key)
            page.inputs[key]=(combo,lambda w=combo,c=j,choices=labels,r=ranks,b=base,o=cur:read_choice(w.get(),c,choices,r,b,o),caption)
        preset_form(box,page,row,p,base,catalog.quest_nan,values)
        ttk.Label(box,text='通用档取血量中点，攻击向下取档。先匹配承伤，再匹配耐性。各项共用一档，改档会同步改变一般异常。只写本槽，插件可覆盖气绝和异常。',wraplength=355,foreground='#536575').grid(row=8,column=0,columnspan=2,sticky='w',pady=(4,0))
    if page.inputs and not page.actions.winfo_manager():page.actions.pack(fill='x',pady=(0,6))

