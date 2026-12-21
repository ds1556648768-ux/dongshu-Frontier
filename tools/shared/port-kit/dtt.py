"""Build model-independent candidate DTTs; no target rank is inferred."""
from common import *
from hashlib import sha256
import hd, subprocess

def build(c,out):
    manifest=GU/c['manifest']
    src=read(manifest)
    profile=read(ROOT/c['profile'])
    profile.update(c.get('selector',{}))
    emd=Path(profile['source'])
    vita=GU/c['vita']
    for file,key in ((emd,'emd_sha256'),(vita,'elf_sha256')):
        check(sha256(file.read_bytes()).hexdigest()==src[key],key)
    check(profile['limits']==src['distances']['xyz_thresholds'] and
          profile['direct_slots']==src['distances']['selector_tables'],'selector identity')
    def data(name):return (manifest.parent/name).read_bytes()
    zones=data('hitzones.source-order.bin')
    perception=data('perception.bin')
    limits=data('thresholds.bin')
    check(len(zones)==160 and len(perception)==32 and limits==struct.pack('<4f',*profile['limits']),'fragments')
    raw=emd.read_bytes()
    word=lambda pos:struct.unpack_from('<I',raw,pos)[0]
    sid=src['source_species']
    groups=src['rank_equivalence']
    ranks=[r for group in groups for r in group['ranks']]
    check(len(ranks)==len(set(ranks)) and all(0<=r<12 for r in ranks),'rank membership')
    for group in groups:
        for rank in group['ranks']:
            start=word(word(16)+rank*4)+sid*80
            check(sha256(raw[start:start+80]).hexdigest()==group['ailment_sha256'],'ailment record')
    subprocess.run([GU/'toolchain/build-stage/release/senyu-dtt.exe','--emd',emd,'--vita',vita,
                    '--manifest',manifest,'--output',out],check=True)
    rows=[]
    for i,g in enumerate(groups):
        dtt=out/f'group-{i}.dtt'
        plain=dtt.read_bytes()
        check(plain[:4]==b'DTT\0' and struct.unpack_from('<i',plain,56)[0]==src['base_hp'],'HP')
        check([struct.unpack_from('<h',plain,60+j*10)[0] for j in range(8)]==
              [max(v,0) for v in g['stagger'][:8]],'stagger')
        start=140+plain[8]
        check(plain[start:start+208]==zones+perception+limits,'source order')
        folder=out/f'group-{i}'
        folder.mkdir(exist_ok=True)
        hd.build(dict(profile,dtt=str(dtt)),folder)
        paired=(folder/'generated/paired.dtt').read_bytes()
        check(paired[start+192:start+224]==limits*2 and paired[start+208:]==plain[start+192:],'paired')
        rows.append(dict(ranks=g['ranks'],plain=dtt.name,paired=f'{folder.name}/generated/paired.dtt',
                         sha256=sha256(paired).hexdigest(),size=len(paired)))
    result=dict(source_species=sid,task=src.get('quest'),source_manifest=str(manifest),source_sha256=sha256(manifest.read_bytes()).hexdigest(),
        groups=rows,quest_emd_rank=src.get('quest_emd_rank'),selected=None,
        source_bank_order=src['hitzones']['original_ids'],cut_part=src.get('cut_part'),used_parts=src.get('used_parts'),
        confirmed_bank_consumer=src['hitzones']['original_selection_consumers_verified'],installed=False)
    save(out/'readback.json',result)
    print(rows)

if __name__=='__main__': run(build)
