from common import *
from host import replace
import subprocess,shutil

def prepare(source,layer,curve,life):
    r=bytes.fromhex(source['emitter'])
    d=bytes.fromhex(source['definition'])
    check(not source['wide'] and layer['pulse'] and curve['proportional'] and
          not layer['repeat_movement'] and layer['window'] is None and
          layer['movement']==layer['camera_depth']==[[0,[0,0,0]]] and
          not layer['uv'] and len(layer['rotation'])==1 and layer['rotation'][0][0]==0,
          'only static short meshes with paired scale and linear UV')
    check(source['scale_period']%2==life%2==layer['delay']%2==0 and
          all(t%2==0 for t,_ in layer['color']) and 0<life//2<=65535,'non-integral or out of range ticks')
    keys=curve['keys']
    check(all(a[1]==b[1] for a,b in zip(keys[::2],keys[1::2])),'not a paired hold')
    flags,=struct.unpack_from('<I',d)
    emitter,=struct.unpack_from('<I',r,84)
    check(d[22]<=3 and not struct.unpack_from('<H',d,10)[0],'animated UV or mesh')
    uv=[0.,0.]
    for i in range(2):
        if d[22] in (1,2+i):
            period,=struct.unpack_from('<i',d,24+4*i)
            check(period!=0 and source['time_scale']>0,'UV clock')
            uv[i]=1./(period*source['time_scale'])
    def vec(offset):return list(struct.unpack_from('<3f',r,offset))
    return dict(index=layer['index'],mesh=layer['mesh'],ticks=life//2,wait=layer['delay']//2,
                count=struct.unpack_from('<H',r,88)[0],scale=[[t//2,v] for t,v in keys[::2]],
                rotation=layer['rotation'],rotation_range=vec(36),position=vec(0),spread=vec(12),
                random=curve['random'],soft=struct.unpack_from('<f',d,40)[0],shared=bool(emitter&2),
                flags=flags,draw_flags=(emitter>>2)&3|(64 if flags&32 else 0),blend=d[21],
                color=[[t//2,v] for t,v in layer['color']],uv_speed=uv)

def inspect(out,row,source):
    path=out/f"layer-{row['index']}.efl"
    b=path.read_bytes()
    def word(i):return struct.unpack_from('<I',b,i)[0]
    def short(i):return struct.unpack_from('<H',b,i)[0]
    def f(x):return struct.unpack('<f',struct.pack('<f',x))[0]
    check(b[:4]==b'EFL\0' and word(8)==len(b)-48 and word(12)==0x41f00000,'EFL header')
    model=48+(word(52)>>8)
    life=48+(word(56)>>8)
    joint=48+word(64)
    check(b[52]==5 and b[56]==18 and word(life+4)==row['ticks'] and word(joint+100)==row['wait'],'life / birth')
    check(b[model+116:model+119]==b'FZR' and b[model+119]&128,'draw marker')
    table=model+short(model+306)
    check(word(table)==0x40000000|len(row['scale']) and len(row['scale'])<=255,'loop count')
    data=[]
    for i,(t,xyz) in enumerate(row['scale']):
        p=table+4+i*28
        check(word(p)==t==i,'tick')
        expected=[]
        for x,y in zip(xyz,row['random']):
            r=f(f(x)*f(y))
            expected.extend((f(f(x)-r),f(2*r)))
        check(b[p+4:p+28]==struct.pack('<6f',*expected),'randomized scale')
        data.append(b[p+4:p+28])
    check(data[0]==data[-1],'seam')
    for frame,values in source['keys']:
        low_width=[]
        for value,spread in zip(values,source['random']):
            delta=f(f(value)*f(spread))
            low_width.extend([f(f(value)-delta),f(delta+delta)])
        check(data[frame//2]==struct.pack('<6f',*low_width),f'source frame {frame}')
    check(len(source['keys'])==2*len(data)-1,'clock')
    color=model+short(model+66)
    check(word(color)==len(row['color'])|512,'alpha count')
    for i,(t,v) in enumerate(row['color']):
        p=color+4+i*12
        check(word(p)==t and b[p+4:p+12]==bytes(v)*2,'alpha envelope')
    return dict(file=path.name,bytes=len(b),fps=30,keys=len(data),delay_ticks=word(joint+100),
                life_ticks=word(life+4),cycle_ticks=len(data)-1,paired_samples=2*len(data)-1)

def emit(out,config,layers,originals):
    save(out/'native-input.json',dict(namespace=config['namespace'],layers=layers))
    subprocess.run([GU/'toolchain/build-stage/release/senyu-held.exe',out],check=True)
    stats=[inspect(out,r,originals[r["index"]]) for r in layers]
    save(out/'native-readback.json',dict(layers=stats,requires_single_model_owner=True,registered=False))
    print(stats)
