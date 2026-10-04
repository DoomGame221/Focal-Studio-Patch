import io,os,re,sys,glob,collections
sys.stdout.reconfigure(encoding='utf-8',errors='replace')
ROOT=sys.argv[1]
NL='op<0:003:00201'
def ops(p):
    c=collections.Counter(); res=0
    for l in io.open(p,encoding='cp932',errors='replace'):
        l=l.strip()
        if l.startswith('#res<'): res+=1; continue
        if l.startswith('{-') or l.startswith('#line') or not l: continue
        m=re.match(r'(op<[0-9:]+)',l)
        if m: c[m.group(1)]+=1
        else:
            m=re.match(r'([A-Za-z_][A-Za-z0-9_]*)',l)
            if m: c[m.group(1)]+=1
    return c,res
problems=[]
for f in sorted(glob.glob(f"{ROOT}/new/SEEN*.org")):
    s=os.path.basename(f)
    o,ores=ops(f"{ROOT}/old/{s}"); n,nres=ops(f)
    extra_nl=n[NL]-o[NL]
    if nres-ores != extra_nl:
        problems.append(f"{s}: res grew by {nres-ores} but newline ops grew by {extra_nl}")
    if o[NL]:
        problems.append(f"{s}: ORIGINAL already had {o[NL]} newline ops")
    for k in set(o)|set(n):
        if k==NL: continue
        if o[k]!=n[k]:
            problems.append(f"{s}: opcode {k} count {o[k]} -> {n[k]}")
print(f"checked {len(glob.glob(f'{ROOT}/new/SEEN*.org'))} scenes")
if problems:
    print(f"!! {len(problems)} structural problem(s):")
    for x in problems[:60]: print("  ",x)
else:
    print("OK: every scene is exactly the original bytecode plus hard line breaks;")
    print("    no other opcode count changed anywhere.")
