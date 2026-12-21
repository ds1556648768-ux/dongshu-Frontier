"""GU 1.4 DTT 20160620. Monster-side mounting, independent of weapon hit data."""
import struct

def mount_end(d):
    """57740 consumes inverted optional flags, including 42 -> tune+176.
    Compute the boundary from both ends before removing a variable section.
    """
    if len(d)<240 or d[:8]!=struct.pack('<4sI',b'DTT\0',20160620) or max(d[18:53])>1:
        raise ValueError('未识别的怪物 DTT')
    def span(i,*widths):
        return sum(w for j,w in enumerate(widths,i) if not d[j])
    p=56+4+80+d[8]+80+span(18,80)+32*d[9]+16*d[10]+12*d[11]
    if not d[19]:p+=span(20,16,28)
    if not d[22]:
        if not d[23]:p+=span(24,16,32,40)
        if not d[27]:p+=span(28,16,32,32)
        if not d[31]:p+=span(32,16,32)
    p+=span(34,124,4)+2*bool(d[12])
    for _ in range(d[13]):
        if p+6>len(d):raise ValueError('DTT 变长表截断')
        p+=6+2*struct.unpack_from('<I',d,p)[0]
    p+=4*d[14]+span(36,16,12,12,12,12,12,12)
    tail=20+span(52,128)+36*(d[16]+d[17])+span(50,144,12)+24*d[15]
    if not d[45]:tail+=span(46,6,6,6,6)
    tail+=span(43,12,14)
    if p+tail!=len(d):raise ValueError('DTT 骑乘段边界不一致')
    return p

def disable_mount(data):
    end=mount_end(data)
    if data[42]:return data
    # A3490 and A3528 treat absent tune+176 as unsupported. Preserve
    # the adjacent +172 row, including its separate aerial reaction.
    out=data[:42]+b'\1'+data[43:end-12]+data[end:]
    if mount_end(out)!=end-12 or out[:42]+data[42:43]+out[43:end-12]+data[end-12:end]+out[end-12:]!=data:
        raise ValueError('禁骑修改超出 DTT 骑乘段')
    return out

def expose_mount(cat,row,Place,stats):
    for i in range(1,6):
        prefix=f'boss{i}.'
        tag=row.data.get(prefix+'tag')
        if not tag:continue
        species=row.data[prefix+'species_id']
        if tag!=f'em{species%256:03}_{species//256:02}':continue
        stats.item_base(cat,tag)
        entry=cat.quest_mount_cache.get(tag)
        if not entry:continue
        member,disabled,loose=entry
        key=prefix+'mount_disabled'
        if disabled or loose:
            row.expose(key,disabled)
            if loose:row.notes.append(tag+' 存在散装 DTT，禁止单独修改归档。')
        else:
            row.expose(key,0,Place('arc/enemy/'+tag+'.arc','no_mount',42,'B',0,1,member))

