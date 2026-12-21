"""Flatten the recorded input to every EFL vector check. No resampling."""
import csv, json, os, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[3]/"MHF cn"/"equipment_workshop"))
from tool_activity import job

def export(root):
    doc=json.loads((root/'curves.json').read_text(encoding='utf8'))
    curves=[]
    with (root/'vector-keys.csv').open('w',encoding='utf-8-sig',newline='') as f:
        out=csv.writer(f)
        out.writerow('bank selector row_offset def_offset layer component status count repeat index tick x y z'.split())
        for event in doc['events']:
            if event['stage']=='source':
                source=event
            elif event['stage']=='layer':
                layer=event['index']
            elif event['stage']=='vector_check':
                keys=event['keys']
                if len(keys)!=event['count']:
                    raise ValueError('incomplete vector record')
                head=[doc['bank'],doc['selector'],source['row_offset'],source['def_offset'],layer,
                      event['component'],event['status'],len(keys),event['repeat']]
                curves.append(head)
                if not keys:
                    out.writerow(head+['']*5)
                for i,(t,xyz) in enumerate(keys):
                    out.writerow([*head,i,t,*xyz])
    print(len(curves),'curves,',sum(r[7] for r in curves),'keys;',doc['encoder_error'])

if __name__=='__main__':
    with job('vector-keys','EFL observations',total=1,caller=os.environ.get('WORKSHOP_CALLER','Codex')) as p:
        export(Path(sys.argv[1]))
        p.update(done=1)
