# Original wallpapers, computed from scratch: python3 walls.py <name>
import sys, numpy as np
from scipy import ndimage as nd
from PIL import Image
W,H=2000,1000
def hexc(h): return np.array([int(h[i:i+2],16) for i in (1,3,5)],float)/255
def lin(c): return np.where(c<=.04045,c/12.92,((c+.055)/1.055)**2.4)
def srgb(c): c=np.clip(c,0,1); return np.where(c<=.0031308,c*12.92,1.055*c**(1/2.4)-.055)
def ramp(t,stops):
    xs=[s[0] for s in stops]; cs=np.array([hexc(s[1]) for s in stops]); t=np.clip(t,xs[0],xs[-1])
    return np.stack([np.interp(t,xs,cs[:,i]) for i in range(3)],-1)
def noise(shape,cell,rng):
    h,w=shape; cy,cx=(cell if isinstance(cell,tuple) else (cell,cell))
    g=rng.standard_normal((int(h/cy)+5,int(w/cx)+5))
    yy=np.arange(h)/cy+1; xx=np.arange(w)/cx+1
    return nd.map_coordinates(g,np.meshgrid(yy,xx,indexing='ij'),order=3,mode='reflect')
def fbm(shape,cell,rng,octs=6,gain=.5):
    o=np.zeros(shape); a=1; t=0
    cy,cx=(cell if isinstance(cell,tuple) else (cell,cell))
    for i in range(octs):
        if min(cy,cx)<1.2: break
        o+=a*noise(shape,(cy,cx),rng); t+=a*a; a*=gain; cy/=2; cx/=2
    return o/np.sqrt(t)
def fbm1(cell,rng,octs=6,gain=.5):
    o=np.zeros(W); a=1; t=0
    for i in range(octs):
        if cell<1.5: break
        g=rng.standard_normal(int(W/cell)+6); o+=a*nd.map_coordinates(g,[np.arange(W)/cell+2],order=3,mode='reflect'); t+=a*a; a*=gain; cell/=2
    return o/np.sqrt(t)
def sm(a,b,x): t=np.clip((x-a)/(b-a),0,1); return t*t*(3-2*t)
def save(img,name,rng,grain=.010):
    img=img+rng.standard_normal((H,W,1))*grain
    Image.fromarray((np.clip(img,0,1)*255+rng.random((H,W,3))).clip(0,255).astype('uint8')).save(f'walls/{name}.png')
def terrain(hf,cam,horizon,focal,zmax,x0,steps=2600):
    """Perspective view of a height field: returns distance and map position for every pixel, inf for sky."""
    n=hf.shape[0]; z=np.geomspace(6,zmax,steps); sx=(np.arange(W)-W/2)/focal
    gx=x0+np.outer(z,sx); gz=np.repeat(z[:,None],W,1)
    h=nd.map_coordinates(hf,[gz%n,gx%n],order=1,mode='grid-wrap')
    ys=horizon+(cam-h)*focal/z[:,None]
    top=np.minimum.accumulate(ys,0)
    idx=np.empty((H,W),int); rows=np.arange(H)
    for c in range(W): idx[:,c]=steps-np.searchsorted(top[::-1,c],rows,side='right')
    sky=idx>=steps; idx=np.minimum(idx,steps-1); cc=np.arange(W)[None,:]
    return z[idx],gx[idx,cc],gz[idx,cc],sky
def light(hf,az,el,scale=1):
    gy,gx=np.gradient(hf*scale); n=np.stack([-gx,-gy,np.ones_like(gx)],-1); n/=np.linalg.norm(n,axis=-1,keepdims=True)
    L=np.array([np.cos(el)*np.cos(az),np.cos(el)*np.sin(az),np.sin(el)]); d=np.clip(n@L,0,1)
    sh=hf.copy(); step=1.5; cur=hf.copy()
    for k in range(1,150):
        s=nd.shift(hf,(-L[1]/np.cos(el)*step*k,-L[0]/np.cos(el)*step*k),order=0,mode='grid-wrap') if k%3==0 else None
        if s is not None: cur=np.maximum(cur,s-np.tan(el)*step*k)
    soft=np.clip(1-(cur-hf)/2.5,0,1)
    return d*soft
def dunes():
    rng=np.random.default_rng(11); n=1400
    yy,xx=np.mgrid[0:n,0:n].astype(float)
    warp=fbm((n,n),420,rng,3)*95; warp2=fbm((n,n),260,rng,3)
    u=(yy*.80+xx*.60+warp)/235; t=u%1
    prof=np.where(t<.72,np.clip(np.sin(t/.72*np.pi/2),0,1)**1.5,np.clip(np.cos((t-.72)/.28*np.pi/2),0,1)**1.15)
    hf=prof*(30+13*warp2)+fbm((n,n),300,rng,3)*13
    hf=nd.gaussian_filter(hf,1.1)
    lit=light(hf,np.radians(200),np.radians(17))
    z,gx,gz,sky=terrain(hf,74,330,1150,1500,520)
    s=lambda a:nd.map_coordinates(a,[gz%n,gx%n],order=1,mode='grid-wrap')
    l=s(lit); rip=np.sin((gz*1.9+gx*.7+s(warp)*.9))*np.exp(-z/150)*.05
    col=ramp(np.clip(l*2.0+rip,0,1),[(0,'#2A1517'),(.25,'#4E2620'),(.6,'#8F4C30'),(1,'#C07A4A')])
    fog=1-np.exp(-(z/900)**1.6); col=col*(1-fog[...,None])+hexc('#8A5A4E')*fog[...,None]
    yy=np.arange(H)[:,None]/330.; skyc=ramp(np.repeat(yy,W,1),[(0,'#33232F'),(.55,'#5E3B40'),(1,'#96645A')])
    img=np.where(sky[...,None],skyc,col); save(nd.gaussian_filter(img,(.6,.6,0)),'dunes',rng)
def hills():
    rng=np.random.default_rng(5); img=ramp(np.repeat(np.arange(H)[:,None]/H,W,1),[(0,'#22353F'),(.12,'#3B4C54'),(.24,'#6E6A69'),(.34,'#8C7B72'),(1,'#8C7B72')])
    xs=np.arange(W); L=9
    for i in range(L):
        f=i/(L-1); base=300+f**1.25*560; amp=60+75*f; rngi=np.random.default_rng(70+i*3)
        r=fbm1(560-190*f,rngi,7,.46); r=-np.abs(r)**1.1*np.sign(r)
        y=base+amp*r*.72
        if f>.5: y-=np.abs(fbm1(5.5-1.5*f,rngi,1))*(2+9*(f-.5))
        d=np.arange(H)[:,None]-y[None,:]
        far=hexc('#7B7169'); near=hexc('#0B181B'); c=far*(1-f)**1.15+near*(1-(1-f)**1.15)
        mist=np.exp(-np.clip(d,0,None)/(150+60*f))[...,None]; fogc=hexc('#8D8178')*(1-.72*f)+hexc('#24373B')*(.72*f)
        body=c*mist+(c*.45+fogc*.55)*(1-mist)
        m=np.clip(d+.5,0,1)[...,None]; img=img*(1-m)+body*m
    save(img,'hills',rng)
def pines():
    rng=np.random.default_rng(21); img=ramp(np.repeat(np.arange(H)[:,None]/H,W,1),[(0,'#3C4B47'),(.45,'#66736A'),(1,'#6B776C')])
    img*= (1+.05*fbm((H,W),(260,620),rng,4))[...,None]
    L=6
    for i in range(L):
        f=i/(L-1); rg=np.random.default_rng(300+i); cov=np.zeros((H,W)); ht=170+f**1.3*620; base=560+f*520
        ground=base+fbm1(700,rg,3)*34
        x=-60.
        while x<W+60:
            h=ht*rg.uniform(.62,1.12); x0=int(x); gy=ground[min(max(x0,0),W-1)]; top=gy-h
            half=h*rg.uniform(.15,.2); y0=max(int(top),0); y1=min(int(gy)+4,H)
            if y1>y0:
                d=np.clip((np.arange(y0,y1)-top)/h,0,None); tiers=rg.uniform(17,23); saw=(d*tiers+rg.random())%1
                pr=half*np.clip(d*1.25,0,1)**.9*(.46+.54*saw**.8)*(1-.25*d)
                for side in (-1,1):
                    jit=nd.gaussian_filter1d(rg.standard_normal(d.size),2.2)*2.4; e=pr*np.clip(1+.16*jit,.55,1.4)+1.1
                    lo,hi=(x0-e,np.full(d.size,x0)) if side<0 else (np.full(d.size,x0),x0+e)
                    a=max(int(x0-half*2.2),0); b=min(int(x0+half*2.2)+1,W)
                    if b>a:
                        cx=np.arange(a,b)[None,:]; m=np.clip(np.minimum(cx-lo[:,None],hi[:,None]-cx)+.6,0,1); cov[y0:y1,a:b]=np.maximum(cov[y0:y1,a:b],m)
            x+=ht*rg.uniform(.10,.30)
        cov=np.maximum(cov,np.clip(np.arange(H)[:,None]-ground[None,:],0,1))
        cov=nd.gaussian_filter(cov,.7+1.1*(1-f))
        c=hexc('#5C6A61')*(1-f)**1.2+hexc('#0C1614')*(1-(1-f)**1.2)
        fog=sm(base-ht*.62,base+10,np.arange(H)[:,None]+18*fbm((H,W),(120,420),rg,4))[...,None]*(.92-.40*f)
        body=c*(1-fog)+hexc('#6D7A70')*(1-.35*f)*fog
        img=img*(1-cov[...,None])+body*cov[...,None]
    save(img,'pines',rng)
def water():
    rng=np.random.default_rng(8); hz=300; n=2048
    skyf=lambda e: ramp(e,[(0,'#A08B8C'),(.10,'#7E7C86'),(.30,'#4C5F70'),(.7,'#2A4152'),(1,'#1C3040')])
    yy=np.arange(H)[:,None]; el=np.clip((hz-yy)/hz,0,1)*np.ones((1,W)); streak=fbm((H,W),(26,620),rng,5)
    sky=skyf(np.clip(el*.62+streak*.035*np.clip(el*3,0,1),0,1))
    rows=np.arange(hz+1,H); z=2600/(rows-hz); sx=(np.arange(W)-W/2)/900.
    X=np.outer(z,sx); Z=np.repeat(z[:,None],W,1)
    hf=sum(a*fbm((n,n),(c*.55,c*1.5),rng,4,.55) for a,c in [(5,150),(2.2,60),(1.0,26)])
    gy,gx=np.gradient(hf); g=lambda a,k:nd.map_coordinates(a,[Z*k,X*k+n/2],order=1,mode='mirror')
    ang=np.arctan((rows-hz)/1500.)[:,None]; near=(ang/ang.max())
    sy=(g(gy,3.2)*1.0+g(gy,9.)*.55)*(.10+.62*near**.8); sxx=(g(gx,3.2)+g(gx,9.)*.5)*(.05+.30*near)
    e=np.clip(np.abs(ang*1.15+sy*.42)+np.abs(sxx)*.12,0,1); refl=skyf(e*1.05)
    fres=np.clip(.30+.70*(1-np.clip(np.sin(np.clip(ang+sy*.30,0,1.5)),0,1))**3.2,0,1)[...,None]; deep=hexc('#0B222C')
    wat=refl*fres+deep*(1-fres)
    img=sky.copy(); img[hz+1:]=wat; img[hz-1:hz+2]=(img[hz-3]+img[hz+4])/2
    haze=np.exp(-np.abs(yy-hz)/16.)[...,None]*.5; img=img*(1-haze)+hexc('#8F8286')*haze
    save(nd.gaussian_filter(img,(.5,.5,0)),'water',rng)
def window():
    rng=np.random.default_rng(3); yy,xx=np.mgrid[0:H,0:W].astype(float)
    pl=fbm((H,W),190,rng,8,.62); gy,gx=np.gradient(nd.gaussian_filter(pl,1.4)); rel=(gx*.8-gy*.6)
    wall=ramp(np.clip(.36+.022*pl+rel*.62+.10*(xx/W-.5),0,1),[(0,'#1E1714'),(.36,'#40322B'),(.7,'#6A5446'),(1,'#8F725D')])
    # window panes thrown on the wall at a slant
    px=(xx-690)-(yy-120)*.42; py=(yy-60)-(xx-690)*.10
    m=np.zeros((H,W))
    for i in range(3):
        for j in range(3):
            x0=i*268; y0=j*262; m=np.maximum(m,np.clip(np.minimum.reduce([px-x0,x0+246-px,py-y0,y0+238-py])+.5,0,1))
    soft=nd.gaussian_filter(m,7)*.55+nd.gaussian_filter(m,16)*.45
    leaf=np.zeros((H,W))
    def blade(cx,cy,a,l,w):
        x0,x1=int(max(cx-l,0)),int(min(cx+l,W)); y0,y1=int(max(cy-l,0)),int(min(cy+l,H))
        if x1<=x0 or y1<=y0: return
        X=xx[y0:y1,x0:x1]-cx; Y=yy[y0:y1,x0:x1]-cy; u=X*np.cos(a)+Y*np.sin(a); v=-X*np.sin(a)+Y*np.cos(a)
        t=np.clip(u/l,0,1); wd=w*np.sin(np.pi*t**.75); leaf[y0:y1,x0:x1]=np.maximum(leaf[y0:y1,x0:x1],np.clip(wd-np.abs(v-.10*l*t*t)+.5,0,1)*(u>0)*(u<l))
    for sxx,syy,ang,ln in [(1690,-60,2.45,900),(1740,120,2.75,820),(1560,-90,2.05,760),(1760,420,2.95,620)]:
        px0,py0,a=float(sxx),float(syy),ang
        for k in range(int(ln/58)):
            for sd in (-1,1): blade(px0,py0,a+sd*rng.uniform(.55,.95),rng.uniform(120,190)*(1-.4*k/(ln/58)),rng.uniform(21,32))
            blade(px0,py0,a,66,3); px0+=np.cos(a)*58; py0+=np.sin(a)*58; a+=rng.uniform(-.05,.075)
    leafs=nd.gaussian_filter(leaf,6)*.6+nd.gaussian_filter(leaf,14)*.4
    lit=soft*(1-.80*leafs)*(.80+.2*np.clip(1-(yy/H),0,1))
    img=wall*(.80+.0*lit[...,None])+lit[...,None]*(hexc('#7A5636')*.62)*(1+rel[...,None]*.9)
    img*=(1-.28*((xx/W-.55)**2*2.2+(yy/H-.45)**2*1.6))[...,None]
    save(img,'window',rng)
def ink():
    rng=np.random.default_rng(17); s=(H,W); yy,xx=np.mgrid[0:H,0:W].astype(float)
    for cell,amp in [(760,300),(520,190),(330,95),(170,30)]:
        p=fbm(s,cell,rng,2,.35); gy,gx=np.gradient(p); k=amp/np.sqrt((gx**2+gy**2).mean())
        dy,dx=gx*k,-gy*k; at=[np.clip(yy,0,H-1),np.clip(xx,0,W-1)]
        yy=yy+nd.map_coordinates(dy,at,order=1); xx=xx+nd.map_coordinates(dx,at,order=1)
    d=[]; 
    for cx,cy,r in [(420,300,1.0),(1540,680,1.12),(1180,60,.8),(200,960,.85),(1960,120,.9)]:
        d.append(np.hypot(xx-cx,yy-cy)/r)
    d=np.sort(np.stack(d),0); f=d[0]; edge=d[1]-d[0]
    wob=fbm1; ph=f/38.+.5*np.sin(f/120.); band=ph%1; ring=np.floor(ph)
    tone=np.random.default_rng(5).random(200)[(ring.astype(int))%200]
    base=ramp(np.clip(.18+.50*tone*np.exp(-f/900.)+.10*sm(0,260,edge),0,1),[(0,'#121624'),(.3,'#1E2540'),(.6,'#39405F'),(1,'#5F6382')])
    e=np.minimum(band,1-band)*38; line=np.exp(-(e/1.6)**2)*(.18+.5*tone); vein=np.exp(-(edge/5.)**2)*.35
    col=base*(1-(line+vein)[...,None]*.55)+hexc('#A9A5BE')*((line+vein)[...,None]*.55)
    save(nd.gaussian_filter(col,(.8,.8,0)),'ink',rng)
globals()[sys.argv[1]]()
