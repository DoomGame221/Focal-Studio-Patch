import sys,re,io,glob,os
sys.stdout.reconfigure(encoding='utf-8',errors='replace')
LOG=sys.argv[1]
# openers from the .org: id -> reserved cells (5.0 for a player name)
opens={}
for p in glob.glob("UTF/decompiled_go/SEEN*.org"):
    sc=os.path.basename(p)[:-4]
    txt=io.open(p,encoding='utf-8',errors='replace').read().split('\n')
    real={}
    for i,l in enumerate(txt):
        m=re.match(r'^#res<(\d{4})>\s*$',l.strip())
        if not m: continue
        nxt=[x.strip() for x in txt[i+1:i+4]]
        if not nxt: continue
        if re.search(r'farcall(_with)? \(9820, 4\d\)', nxt[0]): real[m.group(1)]=5.0
        else:
            w=re.search(r"\(9820, 3, special<1>\('([^']*)'\)\)", nxt[0])
            if w: real[m.group(1)]=len(w.group(1))*0.5
            elif nxt[0].startswith('timeExC'):
                rest=[x for x in nxt[1:] if not x.startswith('{- kidoku')]
                if rest and rest[0].startswith('#res<'): real[m.group(1)]=0.0
    if real: opens[sc]=real
pend=[]; cur=None; buf=[]; scenes={}
def close():
    global cur,buf
    if cur: pend.append((cur,buf))
    cur=None; buf=[]
for line in io.open(LOG,encoding='utf-8',errors='replace'):
    line=line.rstrip('\n')
    m=re.match(r'^<(\d{4})>\s*$',line)
    mm=re.match(r'^\s*\[ *([\d.]+)\] (.*?)\s*$',line)
    mc=re.search(r'Compiling .*?(SEEN\d+)\.utf',line)
    if m: close(); cur=m.group(1)
    elif mm and cur is not None: buf.append((float(mm.group(1)),mm.group(2)))
    elif mc: close(); scenes[mc.group(1)]=pend; pend=[]
close()
allw=[w for v in scenes.values() for _,b in v for w,_ in b]
print("scenes:",len(scenes),"| widest line:",max(allw),"cells")
bad1=[(s,k) for s,v in scenes.items() for k,b in v if len(b)>3]
print("slots needing a 4th line:",bad1)
bad2=[]; bad3=[]
for s,v in scenes.items():
    idx={k:b for k,b in v}
    for k,b in v:
        r=opens.get(s,{}).get(k)
        if r is None or not b: continue
        if b[-1][0]+r>37.5: bad2.append((s,k,b[-1][0],r))
        nxt=f"{int(k)+1:04d}"
        if nxt in idx and len(b)+len(idx[nxt])-1>3:
            bad3.append((s,k,len(b),len(idx[nxt])))
print("openers overflowing once the splice lands:",bad2)
print("opener+continuation pairs over the 3-line window:",bad3)
