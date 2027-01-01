"""trdata.py : clases y nombres de entrenadores leidos de la ROM (solo lectura)"""
import glob,struct,mmap,sys
f=open(__import__('os').environ['ORAS_ROM'],'rb'); d=mmap.mmap(f.fileno(),0,access=mmap.ACCESS_READ)
u=lambda o:struct.unpack_from('<I',d,o)[0]; H=lambda o:struct.unpack_from('<H',d,o)[0]
p=u(0x120)*0x200; assert d[p+0x100:p+0x104]==b'NCCH'; r=p+u(p+0x1B0)*0x200; print('romfs',hex(r),d[r:r+4],'cifrado' if not d[p+0x18F]&4 else 'libre')
lb=r+0x1000
dm,fm,fd=u(lb+0xC),u(lb+0x1C),u(lb+0x24)
def dirs(o,path=''):
    while o!=0xFFFFFFFF:
        q=lb+dm+o; par,sib,ch,fi,_,n=struct.unpack_from('<6I',d,q); nm=d[q+24:q+24+n].decode('utf-16le'); P=path+('/' if nm else '')+nm
        while fi!=0xFFFFFFFF:
            e=lb+fm+fi; _,fs,off,sz,_,fn=struct.unpack_from('<IIQQII',d,e); F[P+'/'+d[e+32:e+32+fn].decode('utf-16le')]=(lb+fd+off,sz); fi=fs
        if ch!=0xFFFFFFFF: dirs(ch,P)
        o=sib
F={}; dirs(0)
def garc(path):
    o,_=F[path]; assert d[o:o+4]==b'CRAG'; hs=u(o+4); data=u(o+16); fo=o+hs; n=H(fo+8); fb=fo+u(fo+4); out=[]
    for i in range(n):
        q=fb+12+u(fo+12+4*i); bits=u(q); s,e,l=struct.unpack_from('<III',d,q+4); out.append(d[o+data+s:o+data+s+l])
    return out
def lz(b):
    if not b or b[0]!=0x11: return b
    n=int.from_bytes(b[1:4],'little'); i=4; o=bytearray()
    while len(o)<n:
        fl=b[i]; i+=1
        for k in range(8):
            if len(o)>=n: break
            if fl>>(7-k)&1:
                t=b[i]>>4
                if t==0: L=((b[i]&15)<<4|b[i+1]>>4)+0x11; D=(b[i+1]&15)<<8|b[i+2]; i+=3
                elif t==1: L=((b[i]&15)<<12|b[i+1]<<4|b[i+2]>>4)+0x111; D=(b[i+2]&15)<<8|b[i+3]; i+=4
                else: L=t+1; D=(b[i]&15)<<8|b[i+1]; i+=2
                for _ in range(L): o.append(o[-D-1])
            else: o.append(b[i]); i+=1
    return bytes(o)
def texto(b):
    n=struct.unpack_from('<H',b,2)[0]; s=struct.unpack_from('<I',b,12)[0]; L=[]
    for i in range(n):
        o,l=struct.unpack_from('<IH',b,s+4+8*i); k=(0x7C89+i*0x2983)&0xFFFF; t=''
        for j in range(l):
            c=struct.unpack_from('<H',b,s+o+2*j)[0]^k; k=((k<<3)|(k>>13))&0xFFFF
            if c==0: break
            t+=chr(c)
        L.append(t)
    return L
if __name__=='__main__':
    T=garc('/a/0/3/6'); print('trdata',len(T),[t.hex() for t in T[5:10]])
    for g in range(71,80):
        try: X=garc(f'/a/0/7/{g-70}')
        except Exception as e: print(g,e); continue
        for i,b in enumerate(X):
            try: L=texto(lz(b))
            except Exception: continue
            if 'Calixto' in L: print('nombres',f'/a/0/7/{g-70}',i,len(L),L.index('Calixto'))
            if 'Cazabichos' in L: print('clases',f'/a/0/7/{g-70}',i,len(L),L.index('Cazabichos'))
