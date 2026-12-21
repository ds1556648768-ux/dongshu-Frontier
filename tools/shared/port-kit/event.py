from common import *
from frontier_quest import members
from hashlib import sha256

def sis(p,key):
    b,=[u() for n,k,_,_,u in members(p.read_bytes()) if k==0x065375d5 and n==key]
    check(b[:8]==b'SIS\0\x06\0\0\0','SIS version')
    off=28+28*struct.unpack_from('<I',b,24)[0]
    n=struct.unpack_from('<I',b,off)[0]
    moves=[b[off+4+i*28+17] for i in range(n)]
    off+=4+28*n
    n=struct.unpack_from('<I',b,off)[0]
    arrives=[struct.unpack_from('<3fBBH',b,off+8+i*20) for i in range(n)]
    return moves,arrives

def generate(c,out,src):
    r=c['event']
    proof=read(out/'projection.json')
    start=proof['starts'][r['source']]
    m=c['map']
    a,b=r['from'],r['to']
    check(start['required_map']==m and start['player_start_area']==a and a!=b and
          0<=a<len(proof['areas']) and 0<=b<len(proof['areas']),'event origin')
    base=GU/c['input']
    info=read(base/'static-readback.json')
    for area in info['areas']:
        i=area['area']
        p=base/f'native-files/arc/stage/m{m:02}d/a{i:02}.arc'
        check(sha256(p.read_bytes()).hexdigest()==area['visual_sha256'],'area visual')
    details=[]
    for row in info['area_detail_ui']['produced']:
        path=base/row['file']
        check(sha256(path.read_bytes()).hexdigest()==row['sha256'],'detail ARC')
        if row['area']==b:details.append(Path(row['file']).relative_to('native-detail-ui').as_posix())
    check(len(details)==len(c['languages']),'destination detail coverage')
    path=base/c['common_sis']
    def key(i):
        tag=f'm{m:02}a{i:02}d'
        return f'stage\\m{m:02}d\\{tag}\\{tag}-info'
    moves,_=sis(path,key(a))
    _,arrivals=sis(path,key(b))
    check(b not in moves,'event is also ordinary gate')
    dest,=[row for row in arrivals if row[4]==a]
    check(dest==(*r['hunter'],0,a,r['yaw']),'SIS destination')
    carrier=GU/r['carrier']
    check(sis(carrier,r['carrier_key'])==([b],[]),'event carrier')
    check(0<=r['threshold']<=100 and all(len(r[k])==3 for k in ('hunter','actor')),'event rule')
    rule='pub const ROUTE:Rule=Rule{phase:%d,percent:%d,from:%d,to:%d,terminal:%d,hunter:%s,yaw:%d,actor:%s,next_phase:%d};'%(
        r['phase'],r['threshold'],a,b,r['terminal_clip'],list(map(float,r['hunter'])),r['yaw'],list(map(float,r['actor'])),r['continuation_phase'])
    (src/'transition.rs').write_text((ROOT/'transition.rs').read_text()+'\n'+rule+'\n')
    save(out/'event.json',dict(rule=r,ordinary_doors=moves,unresolved_gates=start['gate_evidence'],
        arrival=list(dest),detail_paths=details,receipt_codes={'4':'submitted','5':'refused','8':'arrived','9':'identity or state mismatch'}))
    return details+proof['paths']
