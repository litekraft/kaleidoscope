C=0.8660254
def P(x,y,z): return ((x-y)*C, (x+y)*0.5 - z)
def pts(ps): return " ".join(f"{a:.1f},{b:.1f}" for a,b in (P(*p) for p in ps))
def poly(ps, fill, stroke="#8c8c8c", sw=0.3, extra=""):
    return f'<polygon points="{pts(ps)}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round"{extra}></polygon>'
out=[]
TOP,FRONT,SIDE="#fdfdfd","#efefef","#dedede"
def box(x0,x1,y0,y1,z0,z1,top=TOP,front=FRONT,side=SIDE,stroke="#8c8c8c",sw=0.3,faces="tfs"):
    r=[]
    if "t" in faces: r.append(poly([(x0,y0,z1),(x1,y0,z1),(x1,y1,z1),(x0,y1,z1)],top,stroke,sw))
    if "f" in faces: r.append(poly([(x0,y1,z0),(x1,y1,z0),(x1,y1,z1),(x0,y1,z1)],front,stroke,sw))
    if "s" in faces: r.append(poly([(x1,y0,z0),(x1,y1,z0),(x1,y1,z1),(x1,y0,z1)],side,stroke,sw))
    return r
# panel on +y face (u along x) or +x face (u along y)
def fpanel(face,c,u0,u1,v0,v1,fill="#f7f7f7",stroke="#9a9a9a",sw=0.25):
    if face=="y": ps=[(u0,c,v0),(u1,c,v0),(u1,c,v1),(u0,c,v1)]
    else: ps=[(c,u0,v0),(c,u1,v0),(c,u1,v1),(c,u0,v1)]
    return poly(ps,fill,stroke,sw)
def handle(face,c,u0,u1,v):
    if face=="y": a,b=P(u0,c,v),P(u1,c,v)
    else: a,b=P(c,u0,v),P(c,u1,v)
    return f'<line x1="{a[0]:.1f}" y1="{a[1]:.1f}" x2="{b[0]:.1f}" y2="{b[1]:.1f}" stroke="#5c5c5c" stroke-width="0.6" stroke-linecap="round"></line>'
def vhandle(face,c,u,v0,v1):
    if face=="y": a,b=P(u,c,v0),P(u,c,v1)
    else: a,b=P(c,u,v0),P(c,u,v1)
    return f'<line x1="{a[0]:.1f}" y1="{a[1]:.1f}" x2="{b[0]:.1f}" y2="{b[1]:.1f}" stroke="#5c5c5c" stroke-width="0.6" stroke-linecap="round"></line>'

# room
W,D,H=168,150,96
out.append(poly([(0,0,0),(W,0,0),(W,D,0),(0,D,0)],"#f4f4f4","#d4d4d4",0.3))
out.append(poly([(0,0,0),(W,0,0),(W,0,H),(0,0,H)],"#fafafa","#d4d4d4",0.3))
out.append(poly([(0,0,0),(0,D,0),(0,D,H),(0,0,H)],"#f2f2f2","#d4d4d4",0.3))
# window on north wall
out.append(poly([(58,0.1,44),(86,0.1,44),(86,0.1,80),(58,0.1,80)],"#ffffff","#b5b5b5",0.4))
a,b=P(72,0.1,44),P(72,0.1,80); out.append(f'<line x1="{a[0]:.1f}" y1="{a[1]:.1f}" x2="{b[0]:.1f}" y2="{b[1]:.1f}" stroke="#b5b5b5" stroke-width="0.4"></line>')
# floor grid
for g in range(12,W,12):
    a,b=P(g,0,0),P(g,D,0); out.append(f'<line x1="{a[0]:.1f}" y1="{a[1]:.1f}" x2="{b[0]:.1f}" y2="{b[1]:.1f}" stroke="#e6e6e6" stroke-width="0.25"></line>')
for g in range(12,D,12):
    a,b=P(0,g,0),P(W,g,0); out.append(f'<line x1="{a[0]:.1f}" y1="{a[1]:.1f}" x2="{b[0]:.1f}" y2="{b[1]:.1f}" stroke="#e6e6e6" stroke-width="0.25"></line>')

items=[]  # (key, svg list)
def base_y(x0,x1,kind,sel=False):
    r=[]
    # toe kick
    r+=box(x0,x1,0,21,0,4,"#cfcfcf","#bdbdbd","#c4c4c4",faces="f")
    if sel:
        t,f,s,st,sw="{{selTop}}","{{selFront}}","{{selSide}}","{{selStroke}}","{{selWidth}}"
    else: t,f,s,st,sw=TOP,FRONT,SIDE,"#8c8c8c",0.3
    r+=box(x0,x1,0,24,4,34.5,t,f,s,st,sw,faces="f")
    w=x1-x0
    pf="{{selPanel}}" if sel else "#f7f7f7"
    if kind=="sink":
        r.append(fpanel("y",24,x0+0.3,x1-0.3,28.6,34.2,pf)); 
        r.append(fpanel("y",24,x0+0.3,x0+w/2-0.15,4.3,28.4,pf)); r.append(fpanel("y",24,x0+w/2+0.15,x1-0.3,4.3,28.4,pf))
        r.append(vhandle("y",24,x0+w/2-2,20,25)); r.append(vhandle("y",24,x0+w/2+2,20,25))
    elif kind=="drawer":
        for v0,v1 in [(4.3,14.4),(14.6,24.4),(24.6,34.2)]:
            r.append(fpanel("y",24,x0+0.3,x1-0.3,v0,v1)); r.append(handle("y",24,x0+w/2-3,x0+w/2+3,v1-2))
    elif kind=="dw":
        r.append(fpanel("y",24,x0+0.3,x1-0.3,4.3,34.2,"#e8e8e8")); r.append(handle("y",24,x0+4,x1-4,32))
    elif kind=="corner":
        r.append(fpanel("y",24,x0+0.3,x0+12,4.3,34.2,"#e9e9e9"))
        r.append(fpanel("y",24,x0+12.3,x1-0.3,28.6,34.2)); r.append(fpanel("y",24,x0+12.3,x1-0.3,4.3,28.4)); r.append(vhandle("y",24,x0+14.5,20,25))
    else:
        r.append(fpanel("y",24,x0+0.3,x1-0.3,28.6,34.2)); r.append(fpanel("y",24,x0+0.3,x1-0.3,4.3,28.4)); r.append(vhandle("y",24,x1-2.5,20,25)); r.append(handle("y",24,x0+w/2-3,x0+w/2+3,32))
    return r
def wall_y(x0,x1,doors=1):
    r=box(x0,x1,0,12,54,84,faces="tfs")
    w=x1-x0
    if doors==2:
        r.append(fpanel("y",12,x0+0.3,x0+w/2-0.15,54.3,83.7)); r.append(fpanel("y",12,x0+w/2+0.15,x1-0.3,54.3,83.7))
        r.append(vhandle("y",12,x0+w/2-2,56,61)); r.append(vhandle("y",12,x0+w/2+2,56,61))
    else:
        r.append(fpanel("y",12,x0+0.3,x1-0.3,54.3,83.7)); r.append(vhandle("y",12,x1-2.5,56,61))
    return r
# back run
items.append((0,base_y(0,36,"corner")))
items.append((36,base_y(36,54,"drawer")))
items.append((54,base_y(54,90,"sink",True)))
items.append((90,base_y(90,114,"dw")))
items.append((114,base_y(114,138,"base")))
# counter back run
items.append((137.9,box(0,138,0,25,34.5,36,"#e4e4e4","#d0d0d0","#d0d0d0",faces="tfs")))
# sink basin hint on counter
items.append((137.95,[poly([(58,3,36),(86,3,36),(86,20,36),(58,20,36)],"#f3f3f3","#9a9a9a",0.3)]))
# tall
tall=box(138,168,0,24,0,84,faces="tfs")
tall.append(fpanel("y",24,138.3,167.7,4.3,30)); tall.append(fpanel("y",24,138.3,167.7,30.2,54,"#e3e3e3")); tall.append(fpanel("y",24,138.3,167.7,54.2,83.7))
tall.append(handle("y",24,145,161,51)); tall.append(handle("y",24,145,161,57)); tall.append(handle("y",24,145,161,27))
items.append((138,tall))
# wall cabs back
items.append((1,wall_y(0,36,2))); items.append((37,wall_y(36,54))); items.append((91,wall_y(90,114))); items.append((115,wall_y(114,138)))
# west run, fronts +x face at x=24, u along y
def base_x(y0,y1,kind):
    r=[]
    r+=[poly([(21,y0,0),(21,y1,0),(21,y1,4),(21,y0,4)],"#bdbdbd","#8c8c8c",0.3)]
    r+=[poly([(0,y1,4),(24,y1,4),(24,y1,34.5),(0,y1,34.5)],SIDE,"#8c8c8c",0.3)]
    r+=[poly([(24,y0,4),(24,y1,4),(24,y1,34.5),(24,y0,34.5)],FRONT,"#8c8c8c",0.3)]
    w=y1-y0
    if kind=="drawer":
        for v0,v1 in [(4.3,14.4),(14.6,24.4),(24.6,34.2)]:
            r.append(fpanel("x",24,y0+0.3,y1-0.3,v0,v1)); r.append(handle("x",24,y0+w/2-3,y0+w/2+3,v1-2))
    else:
        r.append(fpanel("x",24,y0+0.3,y1-0.3,28.6,34.2)); r.append(fpanel("x",24,y0+0.3,y1-0.3,4.3,28.4)); r.append(vhandle("x",24,y0+2.5,20,25))
    return r
items.append((24.1,base_x(24,48,"drawer")))
# range
rg=[poly([(24,48,0),(24,78,0),(24,78,36),(24,48,36)],"#d6d6d6","#7a7a7a",0.3)]
rg.append(poly([(0,78,0),(24,78,0),(24,78,36),(0,78,36)],"#cccccc","#7a7a7a",0.3))
rg.append(poly([(0,48,36),(25,48,36),(25,78,36),(0,78,36)],"#c9c9c9","#7a7a7a",0.3))
for cy in (55,71):
    for cx in (7,17):
        a=P(cx,cy,36); rg.append(f'<ellipse cx="{a[0]:.1f}" cy="{a[1]:.1f}" rx="4" ry="2.3" fill="none" stroke="#6e6e6e" stroke-width="0.35"></ellipse>')
rg.append(fpanel("x",24,49,77,6,24,"#e0e0e0","#7a7a7a"))
rg.append(handle("x",24,52,74,26))
items.append((48.1,rg))
items.append((78.1,base_x(78,102,"base")))
items.append((24.2,[poly([(0,24,34.5),(25,24,34.5),(25,48,34.5),(0,48,34.5)],"#e4e4e4","#d0d0d0",0.3),poly([(25,24,34.5),(25,48,34.5),(25,48,36),(25,24,36)],"#d0d0d0","#b0b0b0",0.3),poly([(0,24,36),(25,24,36),(25,48,36),(0,48,36)],"#e4e4e4","#b0b0b0",0.3)]))
items.append((78.2,box(0,25,78,102,34.5,36,"#e4e4e4","#d0d0d0","#d0d0d0")))
# west wall cabs (x 0..12)
def wall_x(y0,y1):
    r=[poly([(0,y0,84),(12,y0,84),(12,y1,84),(0,y1,84)],TOP,"#8c8c8c",0.3),poly([(0,y1,54),(12,y1,54),(12,y1,84),(0,y1,84)],SIDE,"#8c8c8c",0.3),poly([(12,y0,54),(12,y1,54),(12,y1,84),(12,y0,84)],FRONT,"#8c8c8c",0.3)]
    r.append(fpanel("x",12,y0+0.3,y1-0.3,54.3,83.7)); r.append(vhandle("x",12,y0+2.5,56,61))
    return r
items.append((24.5,wall_x(24,48)))
# hood
hd=box(0,20,48,78,66,72,"#f2f2f2","#e2e2e2","#d8d8d8")+box(0,10,56,70,72,96,"#f2f2f2","#e6e6e6","#dadada")
items.append((48.5,hd))
items.append((78.5,wall_x(78,102)))
# island x60-132 y90-126 , front +y
isl=[]
isl+=box(62,130,92,123,0,4,"#cfcfcf","#bdbdbd","#c4c4c4",faces="fs")
isl+=box(60,132,90,126,4,34.5,faces="fs")
for i,(u0,u1) in enumerate([(60,84),(84,108),(108,132)]):
    for v0,v1 in [(4.3,14.4),(14.6,24.4),(24.6,34.2)]:
        isl.append(fpanel("y",126,u0+0.3,u1-0.3,v0,v1)); isl.append(handle("y",126,(u0+u1)/2-3,(u0+u1)/2+3,v1-2))
isl+=box(59,133,88,127,34.5,36,"#e4e4e4","#d0d0d0","#d0d0d0")
items.append((200,isl))
items.sort(key=lambda t:t[0])
for k,s in items: out+=s
# dims along back wall top z=92
dims=[]
xs=[0,36,54,90,114,138,168]
a,b=P(0,0,91),P(168,0,91)
dims.append(f'<line x1="{a[0]:.1f}" y1="{a[1]:.1f}" x2="{b[0]:.1f}" y2="{b[1]:.1f}" stroke="#5c5189" stroke-width="0.35"></line>')
for i,x in enumerate(xs):
    p,q=P(x,0,89.5),P(x,0,92.5); dims.append(f'<line x1="{p[0]:.1f}" y1="{p[1]:.1f}" x2="{q[0]:.1f}" y2="{q[1]:.1f}" stroke="#5c5189" stroke-width="0.35"></line>')
    if i<len(xs)-1:
        m=P((x+xs[i+1])/2,0,93.2)
        dims.append(f'<text x="{m[0]:.1f}" y="{m[1]:.1f}" font-size="3.6" fill="#5c5189" text-anchor="middle" font-family="Source Code Pro, monospace">{xs[i+1]-x}</text>')
# compute bbox
import re
allp=[]
for s in out+dims:
    for m in re.finditer(r'points="([^"]+)"',s):
        for pr in m.group(1).split(): allp.append(tuple(map(float,pr.split(','))))
mnx=min(p[0] for p in allp);mxx=max(p[0] for p in allp);mny=min(p[1] for p in allp);mxy=max(p[1] for p in allp)
print(f"VIEWBOX {mnx-6:.0f} {mny-8:.0f} {mxx-mnx+12:.0f} {mxy-mny+14:.0f}")
open('scene.svgfrag','w').write("\n".join(out))
open('dims.svgfrag','w').write("\n".join(dims))
print(len("\n".join(out)), len("\n".join(dims)))
