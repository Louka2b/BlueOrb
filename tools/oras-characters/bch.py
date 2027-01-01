"""bch.py : lee modelos BCH (formato H3D de 3DS, version 0x21): reubica, texturas y mallas"""
import struct, numpy as np
from modelos import *
U=lambda b,o: struct.unpack_from('<I',b,o)[0]
def abrir(raw):
    """devuelve (bytes reubicados, dict)"""
    b=bytearray(raw); h=dict(zip(('main','str','gpu','dat','ext','rel','lmain','lstr','lgpu','ldat','lext','lrel'),struct.unpack_from('<12I',b,8)))
    def add(p,v):
        if p+4<=len(b): struct.pack_into('<I',b,p,(U(b,p)+v)&0xFFFFFFFF)
    cnt={}
    for i in range(h['rel'],h['rel']+h['lrel'],4):
        v=U(raw,i); f=v>>25; o=v&0x1FFFFFF; cnt[f]=cnt.get(f,0)+1
        if f==0: add(h['main']+o*4,h['main'])
        elif f==1: add(h['main']+o,h['str'])
        elif f==2: add(h['main']+o*4,h['gpu'])
        elif f in(7,0xc): add(h['main']+o*4,h['dat'])
        elif f in (0x23,0x24,0x25,0x26,0x27,0x28): 
            add(h['gpu']+o*4,h['dat'])
        elif f in (0x2b,0x2c,0x2d,0x2e): add(h['gpu']+o*4,h['ext'])
    h['cnt']=cnt; return b,h
def cad(b,o): return bytes(b[o:b.index(0,o)]).decode('latin1')
def tabla(b,h,k):
    p,n,_=struct.unpack_from('<3I',b,h['main']+k*12); return [U(b,p+4*i) for i in range(n)]
def ordenes(b,o,n):
    """ordenes de la GPU -> {registro: valor} y lista"""
    r={}; e=o+n*4; L=[]
    while o<e:
        v,c=struct.unpack_from('<2I',b,o); o+=8; i=c&0xFFFF; x=(c>>20)&0x7FF; inc=c>>31
        r[i]=v; L.append((i,v))
        for k in range(x):
            w=U(b,o); o+=4; j=i+(k+1)*inc; r[j]=w if inc else r.get(j,0); L.append((j,w))
        if x&1: o+=4
    return r,L
MOR=[(sum(((i>>(2*k))&1)<<k for k in range(3)),sum(((i>>(2*k+1))&1)<<k for k in range(3))) for i in range(64)]
MODE=[[2,8,-2,-8],[5,17,-5,-17],[9,29,-9,-29],[13,42,-13,-42],[18,60,-18,-60],[24,80,-24,-80],[33,106,-33,-106],[47,183,-47,-183]]
def etc(block,al):
    v=int.from_bytes(block,'little'); hi=v>>32; lo=v&0xFFFFFFFF; flip=hi&1
    if hi&2:
        c1=[(hi>>s)&31 for s in(27,19,11)]; d=[(hi>>s)&7 for s in(24,16,8)]; d=[x-8 if x>3 else x for x in d]
        c2=[(a+x)&31 for a,x in zip(c1,d)]; c1=[a<<3|a>>2 for a in c1]; c2=[a<<3|a>>2 for a in c2]
    else:
        c1=[((hi>>s)&15)*17 for s in(28,20,12)]; c2=[((hi>>s)&15)*17 for s in(24,16,8)]
    t=((hi>>5)&7,(hi>>2)&7); o=np.zeros((4,4,4),np.uint8)
    for x in range(4):
        for y in range(4):
            i=x*4+y; s=(y if flip else x)>1; m=MODE[t[s]][((lo>>i)&1)|(((lo>>(i+16))&1)<<1)]
            o[y,x,:3]=[min(255,max(0,a+m)) for a in (c2 if s else c1)]; o[y,x,3]=((al>>(4*i))&15)*17
    return o
def decod(d,w,h,f):
    o=np.zeros((h,w,4),np.uint8); p=0
    if f in(12,13):
        for y in range(0,h,8):
            for x in range(0,w,8):
                for k in range(4):
                    al=(1<<64)-1
                    if f==13: al=int.from_bytes(d[p:p+8],'little'); p+=8
                    o[y+(k>>1)*4:y+(k>>1)*4+4,x+(k&1)*4:x+(k&1)*4+4]=etc(d[p:p+8],al); p+=8
        return o
    bpp={0:32,1:24,2:16,3:16,4:16,5:16,6:16,7:8,8:8,9:8,10:4,11:4}[f]
    for y in range(0,h,8):
        for x in range(0,w,8):
            for i,(a,c) in enumerate(MOR):
                if bpp==4: v=(d[p+i//2]>>(4*(i&1)))&15
                else: v=int.from_bytes(d[p+i*bpp//8:p+(i+1)*bpp//8],'little')
                if f==0: q=((v>>24)&255,(v>>16)&255,(v>>8)&255,v&255)
                elif f==1: q=((v>>16)&255,(v>>8)&255,v&255,255)
                elif f==2: q=((v>>11&31)*255//31,(v>>6&31)*255//31,(v>>1&31)*255//31,(v&1)*255)
                elif f==3: q=((v>>11&31)*255//31,(v>>5&63)*255//63,(v&31)*255//31,255)
                elif f==4: q=((v>>12&15)*17,(v>>8&15)*17,(v>>4&15)*17,(v&15)*17)
                elif f==5: q=(v>>8,)*3+(v&255,)
                elif f==7: q=(v,v,v,255)
                elif f==8: q=(255,255,255,v)
                elif f==9: q=((v>>4)*17,)*3+((v&15)*17,)
                elif f==10: q=(v*17,)*3+(255,)
                else: q=(255,255,255,v*17)
                o[y+c,x+a]=q
            p+=64*bpp//8
    return o
def texturas(raw):
    b,h=abrir(raw); R={}
    for t in tabla(b,h,3):
        g,n=U(b,t),U(b,t+4); r,_=ordenes(b,g,n)
        nm=[cad(b,U(b,t+k)) for k in range(0x18,0x24,4) if h['str']<=U(b,t+k)<h['str']+h['lstr']]
        R[nm[0] if nm else hex(t)]=(r.get(0x82,0)>>16,r.get(0x82,0)&0x7FF,r.get(0x8E),r.get(0x85),)
    return b,h,R
