"""Native GU 1.4 hunt-party limit from the two EXT requirement slots."""
import struct
OFFSETS=(26,27)
ENCODE={1:47,2:48,3:49,4:0}
DECODE={v:k for k,v in ENCODE.items() if k!=4}
KEY='max_players'

def selector(raw):
    # Branch 0x613954 renders GMD message (48 + native requirement).
    # Only reserve a current cap's slot or an empty one; prefer the second so
    # common HR requirements remain first. Never replace unrelated requirements.
    caps=[i for i in OFFSETS if raw[i] in DECODE]
    if len(caps)==1:return DECODE[raw[caps[0]]],caps[0]
    if caps:return DECODE[raw[caps[-1]]],None
    free=[i for i in reversed(OFFSETS) if raw[i]==0]
    return 4,free[0] if free else None

def expose(c,place):
    for row,b,rel,member,mirrors in c._quest_caps:
        # A colliding quest has no safe catalog row. The manifest is authoritative
        # for new IDs, while the original Hub table uses ID digit 1 + online rank.
        if c.rows.get(row.key) is not row:continue
        ident=int(row.key.split(':')[1])
        reg=row.data.get('registration')
        hub=reg.get('category')=='hub' if isinstance(reg,dict) else (ident//10000)%10==1
        if not hub or b[19] not in (1,3,5):continue
        count,off=selector(b)
        if off is None:
            row.data[KEY]=count
            row.notes.append('两栏承接条件已占用；人数不覆盖现有条件。')
            continue
        writers=[place(rel,'player_cap',off,'B',1,4,member)]
        writers.extend(place(p,'player_cap',off,'B',1,4) for p in mirrors)
        row.expose(KEY,count,*writers)


