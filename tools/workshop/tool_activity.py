"""Shared job records for local workshop tools (portable, atomic, one file per run)."""
from contextlib import contextmanager
from contextvars import ContextVar
from datetime import datetime
import json
import os
from pathlib import Path
import subprocess
import threading
import sys
import time
from uuid import uuid4

ROOT = Path(__file__).resolve().parent
JOBS = ROOT/'cache/tool_activity'
active = ContextVar('workshop_job',default=None)


class Job:
    def __init__(self,tool,task,total,caller):
        JOBS.mkdir(parents=True,exist_ok=True)
        self.lock=threading.Lock()
        self.stop=threading.Event()
        self.path=JOBS/(uuid4().hex+'.json')
        self.data=dict(tool=tool,task=task,caller=caller or os.environ.get('WORKSHOP_CALLER') or '未声明',
                       parent_job=os.getenv('WORKSHOP_PARENT_JOB'),pid=os.getpid(),started=time.time(),state='运行中',total=total,done=0)
        self.update()
        self.thread=threading.Thread(target=self.watch,daemon=True)
        self.thread.start()

    def watch(self):
        if os.name!='nt':return
        from tool_activity_windows import processes,stats
        old={};last=time.monotonic()
        while not self.stop.is_set():
            rows=processes();group={os.getpid()};todo=list(group)
            while todo:
                parent=todo.pop()
                for pid,row in rows.items():
                    if row['parent']==parent and pid not in group:group.add(pid);todo.append(pid)
            samples=[(p,stats(p)) for p in group]
            cpu={(p,s['created']):s['cpu'] for p,s in samples if 'cpu' in s}
            mem=sum(s.get('rss',0) for _,s in samples)
            tick=time.monotonic()
            delta=sum(max(0,v-old[k]) for k,v in cpu.items() if k in old)
            fields=dict(rss=mem,peak_rss=max(mem,self.data.get('peak_rss',0)))
            if old and tick>last:
                fields['cpu_pct']=round(delta*100/((tick-last)*(os.cpu_count() or 1)),1)
            self.update(**fields)
            old,last=cpu,tick
            self.stop.wait(3)

    def update(self,done=None,**extra):
        with self.lock:
            self.data.update(extra,updated=time.time())
            if done is not None:self.data['done']=done
            tmp=self.path.with_suffix('.tmp')
            tmp.write_text(json.dumps(self.data,ensure_ascii=False),encoding='utf-8')
            tmp.replace(self.path)


@contextmanager
def job(tool,task,total=None,caller=None):
    # When invoked by the wrapper, the child's own instrumented entry is authoritative.
    item=Job(tool,task,total,caller)
    token=active.set(item)
    try:
        yield item
    except BaseException as error:
        item.update(state='已中断' if isinstance(error,KeyboardInterrupt) else '失败',ended=time.time(),error=str(error)[:400])
        raise
    else:
        item.update(done=item.data['total'],state='完成',ended=time.time())
    finally:
        item.stop.set();item.thread.join()
        active.reset(token)


def progress(done,**extra):
    current=active.get()
    if current:current.update(done,**extra)


def run():
    import argparse
    parser=argparse.ArgumentParser(description='跟踪现有工坊工具，命令放在 -- 后')
    parser.add_argument('--caller',required=True)
    parser.add_argument('--task',required=True)
    parser.add_argument('command',nargs=argparse.REMAINDER)
    args=parser.parse_args()
    command=args.command
    if command[:1]==['--']:command=command[1:]
    if not command:parser.error('缺少命令')
    script=next((c for c in command if Path(c).suffix.lower() in ('.py','.cmd','.ps1')),command[0])
    env=dict(os.environ,WORKSHOP_CALLER=args.caller)
    with job(str(Path(script)),args.task,caller=args.caller) as item:
        process=subprocess.Popen(command,env=dict(env,WORKSHOP_PARENT_JOB=item.path.stem))
        item.update(child=process.pid)
        code=process.wait()
        if code: raise SystemExit(code)


if __name__=='__main__':
    run()
