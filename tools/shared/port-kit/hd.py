from common import *
import hashlib,subprocess,tempfile

def direct_tables(raw,slots):
    # Independent readback of source weights. Rust lowers via the team Script codec.
    ptr=struct.unpack_from('<I',raw,36)[0]
    result=[]
    for slot in slots:
        p=struct.unpack_from('<I',raw,ptr+4*slot)[0]
        def take(n):
            nonlocal p
            data=raw[p:p+n]
            p+=n
            check(len(data)==n,'short selector')
            return data
        check(take(3)==b'\x83\x00\x04','direct five-band root')
        bands=[]
        for b in range(1,6):
            check(take(4)==bytes([0x83,b,0x80,0]),'weight block')
            band=[]
            for i in range(1,take(1)[0]+1):
                a,k,w,x,y,m=take(6)
                check((a,k,x,y)==(0x80,i,0x82,3),'source case')
                band.append((w,m))
            check(take(2)==b'\x80\xff' and sum(w for w,m in band)==32,'weight total')
            bands.append(band)
        check(take(4)==b'\x83\xff\xff\x01','direct return')
        result.append(dict(slot=slot,states=[dict(state=0,five_bands_in_original_order=bands)]))
    return result

def build(c,out):
    data=c if 'direct_slots' in c else read(GU/c['tables'])
    source=Path(c['source'])
    check(hashlib.sha256(source.read_bytes()).hexdigest()==data['source_sha256'],'EMD version')
    tables=direct_tables(source.read_bytes(),c['direct_slots']) if 'direct_slots' in c else data['families'][c['family']]['emd_selectors']
    routes=read(GU/c['routes'])['macro_routes'] if c.get('routes') else []
    with tempfile.TemporaryDirectory(dir=out) as td:
        d=Path(td)
        def put(name,items):
            (d/name).write_text(' '.join(map(str,items)),encoding='utf8')
        put('source.path',[source])
        put('tables',[s['slot'] for s in tables])
        put('limits',c['limits'])
        if c.get('dtt'): (d/'dtt.input').write_bytes((GU/c['dtt']).read_bytes())
        put('queries',[c['valid_query'],c['target'],*[v for pair in c['angle_queries'].items() for v in pair]])
        (d/'traces').write_text('\n'.join(c['traces']))
        put('handlers',[' '.join(map(str,[*r['action'],r['slot']]))+'\n' for r in c['bindings']])
        macros=[]
        for row in routes:
            code=b''.join(bytes.fromhex(x['raw']) for x in row['source_steps'])+b'\xff\x02'
            check(len(code)==row['encoded_length'],'source leaf length')
            macros.append(' '.join(map(str,[row['macro'],*code])))
        (d/'macros').write_text('\n'.join(macros))
        subprocess.run([GU/'toolchain/build-stage/release/gu-port-kit.exe','hd',d],check=True)
        lines=[r.split() for r in (d/'bindings.txt').read_text().splitlines()]
        compiled={int(r[1]) for r in lines if r[0]=='leaf'}
        mapping={(int(r[1]),int(r[2])):int(r[4]) for r in lines if r[0]=='state'}
        unpaired={(int(r[1]),int(r[2])) for r in lines if r[0]=='needs_dtt'}
        states=[]
        rs=['pub static STATES:&[State]=&[']
        for table in tables:
            slot=table['slot']
            for row in table['states']:
                key=row['state']
                stem=f'{slot}-{key}'
                bands=row[c.get('bands_field','five_bands_in_original_order')]
                expected=bytes(m for band in bands for w,m in band for _ in range(w))
                actual=(d/(stem+'.tickets')).read_bytes()
                order=(d/(stem+'.order')).read_bytes()
                check(expected==actual and bytes(dict.fromkeys(expected))==order,stem)
                missing=sorted(set(actual)-compiled)
                state=mapping.get((slot,key))
                needs=(slot,key) in unpaired
                check((state is None)==(bool(missing) or needs),stem)
                if needs or c.get('dtt'):
                    body=(d/(stem+'.selector')).read_bytes()
                    check(body.startswith(bytes([17,0,c['target'],119,0,c['target'],0])) and body.endswith(b'\x77\xff\x11\xff'),'exact target guard')
                states.append(dict(table=slot,key=key,main=state,needs_dtt=needs,missing=missing,order=list(order)))
                value='None' if state is None else f'Some({state})'
                rs.append(f'State{{table:{slot},key:{key},main:{value},tickets:include_bytes!("{stem}.tickets")}},')
        rs.append('];')
        rs.append('pub static LEAVES:&[(u8,&[u8])]=&[')
        rs.extend(f'({i},include_bytes!("leaf-{i}.bin")),' for i in sorted(compiled))
        rs.append('];')
        rs.append('pub const VALID:u8='+str(c['valid_query'])+';')
        if c['opening']: rs.append('pub const OPEN:u16='+str(c['opening']['motion'])+';')
        if unpaired or c.get('dtt'):
            check(len(c['limits'])==4,'exact distance threshold count')
            weights=struct.pack('<4f',*c['limits'])
            (d/'thresholds.bin').write_bytes(weights)
            if c.get('dtt'):
                base=(d/'dtt.input').read_bytes()
                actual=(d/'paired.dtt').read_bytes()
                at=332+base[8]
                check(actual[10]==1 and actual[at:at+32]==weights*2 and actual[at+16:]==base[at:],'paired DTT profile')
            rs.append('pub const DISTANCES:[f32;4]='+str([float(v) for v in c['limits']])+';')
        rs.append('pub static YAW:&[(u8,u16)]=&[')
        angles={}
        for deg,id in c['angle_queries'].items():
            threshold=(int(deg)*65536+180)//360
            check(0<threshold<=32768,'angle range')
            angles[deg]=threshold
            rs.append(f'({id},{threshold}),')
        rs.append('];')
        rs.append('pub static ACTIONS:&[(u8,(u8,u8),&[u16])]=&[')
        for b in c['bindings']:
            rs.append(f"({b['slot']},{tuple(b['action'])},&{b['clips']}),")
        rs.append('];')
        for i in compiled:
            emitted=(d/f'leaf-{i}.bin').read_bytes()
            check(emitted[-1]==255 and len(emitted)>1,'empty leaf')
            if emitted.startswith(bytes([0x6f,0,c['valid_query'],0x6f,1,1,0x6f])):
                check(emitted[-3:]==bytes([0x6f,255,255]),'target guard')
        (d/'generated.rs').write_text('\n'.join(rs))
        save(d/'map.json',dict(states=states,angles=angles,bindings=c['bindings'],compiled=sorted(compiled),
                              enabled=False,limits=c['limits'],opening=c['opening']))
        # Publish a distinct generation, so a partial state never inherits an older EMC.
        result=d/'generated'
        result.mkdir()
        for p in list(d.iterdir()):
            if p.suffix in ('.rs','.json','.tickets','.order','.selector','.bin','.dtt','.emc','.txt'):
                p.rename(result/p.name)
        dest=out/'generated'
        if dest.exists():
            dest.rename(d/'previous')
        try:
            result.rename(dest)
        except OSError:
            if (d/'previous').exists(): (d/'previous').rename(dest)
            raise
        print(len(states),'states',len(mapping),'complete',sorted(compiled),angles)
        if c['opening']: print([r for r in states if r['key']==c['opening']['key']][:1])

if __name__=='__main__':
    run(build)
