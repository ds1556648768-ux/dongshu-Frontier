"""Integer-time held vectors. Intermediate format, not native GU EFL."""
from common import *
import math,itertools
HEADER=struct.Struct('<4s6I3f')
RUN=struct.Struct('<I3f')

def decode(raw):
    magic,delay,life,period,n,mode,index,*rand=HEADER.unpack_from(raw)
    check(magic==b'HLD1' and period and life and mode in (0,1),'header')
    check(len(raw)==HEADER.size+n*RUN.size,'run count')
    runs=list(RUN.iter_unpack(raw[HEADER.size:]))
    check(all(r[0] for r in runs) and sum(r[0] for r in runs)==period,'period')
    return delay,life,period,mode,index,rand,runs

def build(c,out):
    doc=read(GU/c['input'])
    rows=[]
    native=[]
    originals={}
    source=layer=None
    for e in doc['events']:
        if e['stage']=='source':source=e
        if e['stage']=='layer':layer=e
        if e['stage']!='vector_check' or e['status']=='in_range':continue
        check(e['status']=='overflow' and e['component']=='scale' and e['repeat'] and layer['pulse'],'unsupported vector')
        period=source['scale_period']
        check(period and e['keys']==layer['scale'] and e['count']==len(e['keys'])==period+1,'dense period')
        check([t for t,_ in e['keys']]==list(range(period+1)),'integer samples')
        values=[struct.pack('<3f',*v) for _,v in e['keys']]
        check(values[0]==values[-1] and all(math.isfinite(x) for _,v in e['keys'] for x in v),'closed finite cycle')
        life=math.ceil(source['scaled_life_before_u16'])
        check(0<life<=0xffffffff and layer['fps']==60 and not source['wide'],'clock')
        runs=[struct.pack('<I',len(list(group)))+v for v,group in itertools.groupby(values[:-1])]
        path=out/f"layer-{layer['index']}.hld"
        hdr=HEADER.pack(b'HLD1',layer['delay'],life,period,len(runs),e['proportional'],layer['index'],*e['random'])
        path.write_bytes(hdr+b''.join(runs))
        delay,duration,cycle,mode,index,rand,decoded=decode(path.read_bytes())
        check((delay,duration,cycle,mode,index)==(layer['delay'],life,period,e['proportional'],layer['index']) and
              struct.pack('<3f',*rand)==struct.pack('<3f',*e['random']),'clock/random')
        got=[struct.pack('<3f',*v) for count,*v in decoded for _ in range(count)]
        check(got+[got[0]]==values,'float32 roundtrip')
        holds=sum(a==b for a,b in zip(got[::2],got[1::2]))
        if c.get('namespace'):
            import native_held
            check(doc['repeat_interval'] is None,'repeating parent')
            originals[index]=e
            native.append(native_held.prepare(source,layer,e,life))
        rows.append(dict(file=path.name,index=index,delay=delay,life=duration,old_life=layer['life'],period=cycle,
                         runs=len(decoded),samples=len(values),odd_holds=holds,random=rand,proportional=bool(mode),
                         cycles_and_remainder=list(divmod(duration,cycle)),mismatches=0))
    check(rows,'no overflowing scale')
    if native:native_held.emit(out,c,native,originals)
    else:print(rows)
    save(out/'readback.json',dict(bank=doc['bank'],selector=doc['selector'],layers=rows,native_efl=bool(native),registered=False))

if __name__=='__main__':run(build)
