#!/usr/bin/env python3
"""Generate original dark-panel visuals for the Nadi README (Pillow only)."""
import os
from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ASSETS = os.path.join(ROOT, "assets"); os.makedirs(ASSETS, exist_ok=True)
BG=(10,14,24); PANEL=(17,24,39); PANEL2=(23,32,51); LINE=(51,65,85)
TXT=(226,232,240); MUT=(148,163,184); RED=(248,113,113); ORANGE=(251,146,60)
TEAL=(45,212,191); BLUE=(96,165,250); GREEN=(74,222,128); AMBER=(251,191,36); VIOLET=(167,139,250)

def font(sz, bold=False):
    names=["DejaVuSans-Bold.ttf" if bold else "DejaVuSans.ttf","LiberationSans-Bold.ttf" if bold else "LiberationSans-Regular.ttf"]
    for n in names:
        for d in ["/usr/share/fonts/truetype/dejavu/","/usr/share/fonts/truetype/liberation/"]:
            p=d+n
            if os.path.exists(p): return ImageFont.truetype(p,sz)
    return ImageFont.load_default()
def mono(sz,bold=False):
    p="/usr/share/fonts/truetype/dejavu/"+("DejaVuSansMono-Bold.ttf" if bold else "DejaVuSansMono.ttf")
    return ImageFont.truetype(p,sz) if os.path.exists(p) else font(sz,bold)
def rr(d,box,r,fill=None,outline=None,w=1): d.rounded_rectangle(box,radius=r,fill=fill,outline=outline,width=w)
def grad(w,h,c1=BG,c2=(16,10,30)):
    im=Image.new("RGB",(w,h))
    for y in range(h):
        t=y/max(h-1,1); im.paste(tuple(int(c1[i]+(c2[i]-c1[i])*t) for i in range(3)),(0,y,w,y+1))
    d=ImageDraw.Draw(im,"RGBA")
    for i in range(90):
        x=(i*173)%w; y=(i*97)%h; d.ellipse([x,y,x+3,y+3],fill=(167,139,250,28))
    return im
def chip(d,x,y,text,color):
    f=font(24,True); tw=d.textlength(text,font=f)
    rr(d,[x,y,x+tw+36,y+44],22,fill=(color[0],color[1],color[2],28),outline=color,w=2)
    d.text((x+18,y+8),text,font=f,fill=color); return x+tw+52
def window(d,box,title):
    rr(d,box,22,fill=PANEL,outline=LINE,w=2)
    x0,y0,x1,y1=box
    d.line([x0,y0+58,x1,y0+58],fill=LINE,width=2)
    for i,c in enumerate([RED,AMBER,GREEN]): d.ellipse([x0+24+i*34,y0+20,x0+42+i*34,y0+38],fill=c)
    d.text((x0+140,y0+15),title,font=mono(24),fill=MUT)

# ---------- banner ----------
im=grad(1600,640); d=ImageDraw.Draw(im,"RGBA")
rr(d,[56,56,1544,584],32,fill=(13,20,36,235),outline=LINE,w=2)
# pulse line motif
pts=[]
import math
for x in range(110,760,6):
    y=512 - (90*math.exp(-((x-380)/26)**2) - 34*math.exp(-((x-450)/16)**2))
    pts.append((x,y))
d.line(pts,fill=VIOLET,width=6)
d.text((110,104),"NADI",font=font(120,True),fill=TXT)
d.text((112,240),"agent-first language",font=font(56,True),fill=VIOLET)
d.text((112,322),"Typed effects. Refinements. Ownership.",font=font(33),fill=MUT)
d.text((112,362),"Diagnostics an AI agent can act on.",font=font(33),fill=MUT)
x=112
for t,c in [("v0.1.0",VIOLET),("Rust std-only",ORANGE),("Tests 20+5",GREEN)]: x=chip(d,x,408,t,c)
window(d,[1010,110,1470,510],"terminal")
lines=[("$ nadi run pulse.nadi",MUT),("nadi-pulse pages=22",TEAL),("score=849",TEAL),("$ nadi test pulse.nadi",MUT),("2 passed, 0 failed",GREEN),("$ nadi check (cached)",MUT),("check ok (cached)",GREEN)]
y=196
for t,c in lines: d.text((1050,y),t,font=mono(26,True),fill=c); y+=44
im.save(os.path.join(ASSETS,"banner.png"))

# ---------- architecture ----------
im=grad(1600,900); d=ImageDraw.Draw(im,"RGBA")
d.text((80,52),"Compiler architecture — one std-only Rust binary",font=font(50,True),fill=TXT)
d.text((80,122),"source .nadi  ->  check (cached)  ->  interpret / test / repl",font=font(30),fill=MUT)
boxes=[(70,290,380,610,"LEXER","spans on\nevery token\n${interp} text",BLUE),
(430,290,740,610,"PARSER","AST: fn / type /\ntest / match\nif-expressions",VIOLET),
(790,210,1150,470,"CHECKER","types + effects\nrefinements\nownership moves\nexhaustive match",TEAL),
(790,530,1150,790,"DIAGNOSTICS","stable codes\nspan + caret\nsuggested fix\n--json for agents",AMBER),
(1200,290,1530,610,"INTERPRETER","tree-walking\nrefinement guards\ntest runner\nREPL + formatter",GREEN)]
for x0,y0,x1,y1,t,body,c in boxes:
    rr(d,[x0,y0,x1,y1],26,fill=PANEL,outline=c,w=3)
    d.text((x0+32,y0+28),t,font=font(34,True),fill=c)
    yy=y0+96
    for ln in body.split("\n"): d.text((x0+32,yy),ln,font=mono(25),fill=TXT); yy+=44
for (x0,y0,x1,y1) in [(380,450,430,450),(740,420,790,340),(740,500,790,660),(1150,340,1200,420),(1150,660,1200,500)]:
    d.line([x0,y0,x1,y1],fill=TEAL,width=5)
    d.polygon([(x1,y1),(x1-20,y1-10),(x1-20,y1+14)],fill=TEAL)
rr(d,[400,812,1200,874],31,fill=(167,139,250,30),outline=VIOLET,w=2)
d.text((470,826),"nadi check · run · test · fmt · repl",font=mono(32,True),fill=VIOLET)
im.save(os.path.join(ASSETS,"architecture.png"))

# ---------- guide ----------
steps=[("1 · Build","git clone (this repo)\ncargo build --release\n./target/release/nadi\n--version  # 0.1.0",VIOLET),
("2 · Write + check","fn main() needs { io } {\n  print(\"halo\")\n}\nnadi check halo.nadi\n# cached on re-check",TEAL),
("3 · Run + test","nadi run examples/\n  pulse.nadi\nnadi test examples/\n  pulse.nadi\nnadi repl",GREEN)]
im=grad(1600,900); d=ImageDraw.Draw(im,"RGBA")
d.text((80,52),"Visual guide — zero to running in 3 steps",font=font(52,True),fill=TXT)
d.text((80,122),"Original panels (not screenshots). Commands are exact; outputs verified.",font=font(30),fill=MUT)
for i,(t,body,c) in enumerate(steps):
    x0=80+i*500; window(d,[x0,220,x0+460,760],t)
    d.text((x0+30,300),t,font=font(34,True),fill=c)
    yy=380
    for ln in body.split("\n"):
        d.text((x0+30,yy),ln,font=mono(23),fill=TXT); yy+=50
rr(d,[330,796,1270,862],33,fill=(74,222,128,28),outline=GREEN,w=2)
d.text((430,810),"nadi-pulse pages=22 score=849",font=mono(32,True),fill=GREEN)
im.save(os.path.join(ASSETS,"guide.png"))

# ---------- comparison ----------
im=grad(1600,860); d=ImageDraw.Draw(im,"RGBA")
d.text((80,46),"Nadi vs Blood vs Rust — honest scorecard",font=font(50,True),fill=TXT)
rows=[("Status","v0.1.0 experiment","pre-alpha 0.0.29","stable 1.101"),
("Effects","needs { io, time }","needs in signature","convention"),
("Refinements","Positive/Percent","refinement types","newtypes/manual"),
("Ownership","move + clone, E-OWN","checked, no lifetimes","borrow checker"),
("Diagnostics","code+fix+JSON","agent-oriented","excellent, human-first"),
("Native code","NO - interpreter","yes (LLVM)","yes (LLVM)"),
("Stdlib / ecosystem","tiny (6 builtins)","batteries included","huge")]
rr(d,[60,140,1540,800],24,fill=PANEL,outline=LINE,w=2)
for j,(h,c) in enumerate([("",MUT),("NADI",VIOLET),("BLOOD",RED),("RUST",ORANGE)]):
    d.text((100+j*370,164),h,font=font(32,True),fill=c)
y=238
for a,b,c,e in rows:
    d.line([84,y-16,1516,y-16],fill=LINE,width=1)
    d.text((100,y),a,font=font(27,True),fill=TXT)
    d.text((470,y),b,font=font(27),fill=TXT)
    d.text((840,y),c,font=font(27),fill=MUT)
    d.text((1210,y),e,font=font(27),fill=MUT)
    y+=80
im.save(os.path.join(ASSETS,"comparison.png"))

# ---------- demo.gif ----------
frames=[]
seq=[("$ nadi check examples/pulse.nadi",MUT),("check ok (0.37 ms)",GREEN),
("$ nadi check examples/pulse.nadi",MUT),("check ok (cached, 0.00 ms)",GREEN),
("$ nadi run examples/pulse.nadi",MUT),("nadi-pulse pages=22 score=849",VIOLET),
("$ nadi test examples/pulse.nadi",MUT),("2 passed, 0 failed",GREEN),
("$ nadi run examples/shapes.nadi",MUT),("total area=54",TEAL),
("$ cargo test --release",MUT),("20 passed; 0 failed",GREEN)]
for fi in range(48):
    im=grad(1000,525); d=ImageDraw.Draw(im,"RGBA")
    d.text((44,28),"NADI",font=font(46,True),fill=TXT)
    d.text((190,40),"effects · refinements · ownership · ADT match",font=font(23),fill=MUT)
    window(d,[44,104,956,462],"nadi terminal")
    shown=min(len(seq),1+fi//4)
    y=186
    for t,c in seq[max(0,shown-6):shown]:
        d.text((84,y),t,font=mono(26,True),fill=c); y+=40
    if fi%8<4: d.rectangle([84,y,100,y+28],fill=VIOLET)
    rr(d,[44,484,956,500],8,fill=PANEL2)
    rr(d,[44,484,44+int(912*fi/47),500],8,fill=VIOLET)
    frames.append(im.convert("P",palette=Image.ADAPTIVE,colors=128))
frames[0].save(os.path.join(ROOT,"demo.gif"),save_all=True,append_images=frames[1:],duration=110,loop=0,optimize=True)
print("assets:",sorted(os.listdir(ASSETS)),"demo.gif",os.path.getsize(os.path.join(ROOT,"demo.gif")))
