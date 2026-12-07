#!/usr/bin/env python3
"""Run a command; sample summed RSS of its whole process tree every 0.2s. Prints peak (KiB) to argv[1]."""
import os, subprocess, sys, time
out, cmd = sys.argv[1], sys.argv[2:]
p = subprocess.Popen(cmd)
def tree_rss(root):
    kids = {}
    for pid in os.listdir('/proc'):
        if pid.isdigit():
            try:
                with open(f'/proc/{pid}/stat') as f: ppid = int(f.read().rsplit(')',1)[1].split()[1])
                kids.setdefault(ppid, []).append(int(pid))
            except Exception: pass
    tot, stack = 0, [root]
    while stack:
        q = stack.pop(); stack += kids.get(q, [])
        try:
            with open(f'/proc/{q}/status') as f:
                for l in f:
                    if l.startswith('VmRSS:'): tot += int(l.split()[1])
        except Exception: pass
    return tot
peak = 0
while p.poll() is None:
    peak = max(peak, tree_rss(p.pid)); time.sleep(0.2)
open(out, 'w').write(f"{peak}\n")
import resource
r = resource.getrusage(resource.RUSAGE_CHILDREN)
open(os.path.join(os.path.dirname(out), 'cpu_s.txt'), 'w').write(f"user={r.ru_utime:.1f} sys={r.ru_stime:.1f}\n")
sys.exit(p.returncode)
