import re
C=0.8660254
def P(x,y,z): return ((x-y)*C, (x+y)*0.5 - z)
def pts(ps): return " ".join(f"{a:.1f},{b:.1f}" for a,b in (P(*p) for p in ps))
def poly(ps, fill, stroke="#8c8c8c", sw=0.3):
    return f'<polygon points="{pts(ps)}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round"></polygon>'
def box(x0,x1,y0,y1,z0,z1,top="#fdfdfd",front="#efefef",side="#dedede",stroke="#8c8c8c",sw=0.15):
    return [poly([(x0,y0,z1),(x1,y0,z1),(x1,y1,z1),(x0,y1,z1)],top,stroke,sw),
            poly([(x0,y1,z0),(x1,y1,z0),(x1,y1,z1),(x0,y1,z1)],front,stroke,sw),
            poly([(x1,y0,z0),(x1,y1,z0),(x1,y1,z1),(x1,y0,z1)],side,stroke,sw)]
# exploded SB36: width 36, depth 24, height 30.5 carcass (no toe), t=0.75
t=0.75; Wd,Dp,Hh=36,24,30.5; e=7
parts=[] # (key,label,num,boxargs,highlight)
parts.append((0,"Back",5,(t,Wd-t,-e,-e+t,t,Hh-t)))
parts.append((1,"Left side",1,(-e,-e+t,0,Dp,0,Hh)))
parts.append((2,"Bottom",3,(t,Wd-t,0,Dp,-e,-e+t)))
parts.append((3,"Rear stretcher",4,(t,Wd-t,0,4,Hh+e-t,Hh+e)))
parts.append((4,"Front stretcher",4,(t,Wd-t,Dp-4,Dp,Hh+e-t,Hh+e)))
parts.append((5,"Right side",2,(Wd+e-t,Wd+e,0,Dp,0,Hh)))
parts.append((6,"Left door",6,(0,Wd/2-0.06,Dp+e*1.6,Dp+e*1.6+t,0,Hh-6)))
parts.append((7,"Right door",6,(Wd/2+0.06,Wd,Dp+e*1.6,Dp+e*1.6+t,0,Hh-6)))
parts.append((8,"False front",7,(0,Wd,Dp+e*1.6,Dp+e*1.6+t,Hh-5.8,Hh)))
out=[]
callouts=[]
for k,lab,n,b in parts:
    hl = lab=="Left side"
    if hl: out+=box(*b,top="#eeecfb",front="#eeecfb",side="#dcd8f3",stroke="#5c5189",sw=0.35)
    else: out+=box(*b)
    x0,x1,y0,y1,z0,z1=b
    cx,cy=P((x0+x1)/2,(y0+y1)/2,(z0+z1)/2)
    callouts.append((n,cx,cy,hl))
# shelf pin holes on left side inner face (+x face at x=-e+t)
for z in range(6,26,2):
    for y in (2,Dp-2):
        a=P(-e+t,y,z); out.append(f'<circle cx="{a[0]:.1f}" cy="{a[1]:.1f}" r="0.2" fill="#5c5189"></circle>')
seen=set()
for n,cx,cy,hl in callouts:
    if n in seen: continue
    seen.add(n)
    col="#5c5189" if hl else "#1c1c1c"
    out.append(f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="1.9" fill="#ffffff" stroke="{col}" stroke-width="0.25"></circle><text x="{cx:.1f}" y="{cy+0.9:.1f}" font-size="2.4" text-anchor="middle" fill="{col}" font-family="Source Code Pro, monospace">{n}</text>')
allp=[]
for s in out:
    for m in re.finditer(r'points="([^"]+)"',s):
        for pr in m.group(1).split(): allp.append(tuple(map(float,pr.split(','))))
mnx=min(p[0] for p in allp);mxx=max(p[0] for p in allp);mny=min(p[1] for p in allp);mxy=max(p[1] for p in allp)
print(f"EXPLODED VIEWBOX {mnx-3:.0f} {mny-3:.0f} {mxx-mnx+6:.0f} {mxy-mny+6:.0f}")
open('exploded.svgfrag','w').write("\n".join(out))

# plan view: x right, y down, inches
pl=[]
W,D=168,150
pl.append(f'<rect x="0" y="0" width="{W}" height="{D}" fill="#ffffff"></rect>')
pl.append(f'<path d="M -4 {D} L -4 -4 L {W+4} -4 L {W+4} {D}" fill="none" stroke="#1c1c1c" stroke-width="2"></path>')
pl.append('<line x1="58" y1="-4" x2="86" y2="-4" stroke="#ffffff" stroke-width="1.2"></line><line x1="58" y1="-4.8" x2="86" y2="-4.8" stroke="#8c8c8c" stroke-width="0.3"></line><line x1="58" y1="-3.2" x2="86" y2="-3.2" stroke="#8c8c8c" stroke-width="0.3"></line>')
def rect(x,y,w,h,label,sel=False,dash=False,fill="#f7f7f7"):
    st="#5c5189" if sel else "#8c8c8c"; f="{{selFill}}" if sel else fill
    d=' stroke-dasharray="1.5 1"' if dash else ''
    r=f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{f if not dash else "none"}" stroke="{st}" stroke-width="{0.6 if sel else 0.35}"{d}></rect>'
    if label: r+=f'<text x="{x+w/2}" y="{y+h*0.72+1.2}" font-size="3.4" text-anchor="middle" fill="{"#5c5189" if sel else "#5c5c5c"}" font-family="Source Code Pro, monospace">{label}</text>'
    return r
for x,w,l in [(0,36,"BC36"),(36,18,"DB18"),(54,36,"SB36"),(90,24,"DW24"),(114,24,"B24")]:
    pl.append(rect(x,0,w,24,l,sel=(l=="SB36")))
pl.append(rect(138,0,30,24,"T30"))
pl.append(rect(0,24,24,24,"DB24")); pl.append(rect(0,48,24,30,"R30",fill="#e3e3e3")); pl.append(rect(0,78,24,24,"B24"))
pl.append(rect(60,90,72,36,"Island 72",fill="#f7f7f7"))
pl.append('<line x1="84" y1="90" x2="84" y2="126" stroke="#b5b5b5" stroke-width="0.3"></line><line x1="108" y1="90" x2="108" y2="126" stroke="#b5b5b5" stroke-width="0.3"></line>')
pl.append('<path d="M 30 24 A 0 0 0 0 0 30 24" fill="none"></path>')
# wall cabinets dashed
for x,w in [(0,36),(36,18),(90,24),(114,24)]: pl.append(rect(x,0,w,12,"",dash=True))
# dims
def dim(x0,x1,y,lab):
    return f'<line x1="{x0}" y1="{y}" x2="{x1}" y2="{y}" stroke="#5c5189" stroke-width="0.3"></line><line x1="{x0}" y1="{y-1.5}" x2="{x0}" y2="{y+1.5}" stroke="#5c5189" stroke-width="0.3"></line><line x1="{x1}" y1="{y-1.5}" x2="{x1}" y2="{y+1.5}" stroke="#5c5189" stroke-width="0.3"></line><text x="{(x0+x1)/2}" y="{y-1.2}" font-size="3.2" text-anchor="middle" fill="#5c5189" font-family="Source Code Pro, monospace">{lab}</text>'
pl.append(dim(0,168,-12,"168"))
pl.append(f'<line x1="-12" y1="0" x2="-12" y2="150" stroke="#5c5189" stroke-width="0.3"></line><text x="-14" y="76" font-size="3.2" text-anchor="middle" fill="#5c5189" font-family="Source Code Pro, monospace" transform="rotate(-90 -14 76)">150</text>')
pl.append(dim(60,132,138,"72"))
pl.append('<text x="84" y="52" font-size="3.4" fill="#8c8c8c" text-anchor="middle" font-family="Inter, sans-serif">Kitchen</text>')
open('plan.svgfrag','w').write("\n".join(pl))
print("PLAN VIEWBOX -20 -20 196 166")

# nest: sheet 96x48
nest=[]
nest.append('<rect x="0" y="0" width="96" height="48" fill="#ffffff" stroke="#1c1c1c" stroke-width="0.3"></rect>')
rects=[(0.5,0.5,34.5,24,"1"),(0.5,24.75,34.5,22.75,"2"),(35.25,0.5,24,30.5,"3"),(59.5,0.5,24,30.5,"4"),(35.25,31.25,34.5,4,"5"),(35.25,35.5,34.5,4,"5"),(83.75,0.5,11.75,30.5,"8"),(70,31.25,17.9,24.5-8,"6"),(35.25,39.75,34.5,7.75,"9"),(88.1,31.25,7.4,16.25,"10")]
for x,y,w,h,l in rects:
    sel = l=="1"
    f="#eeecfb" if sel else "#f2f2f2"; st="#5c5189" if sel else "#8c8c8c"
    nest.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{f}" stroke="{st}" stroke-width="0.25"></rect><text x="{x+w/2}" y="{y+h/2+1}" font-size="2.6" text-anchor="middle" fill="{st}" font-family="Source Code Pro, monospace">{l}</text>')
open('nest.svgfrag','w').write("\n".join(nest))
