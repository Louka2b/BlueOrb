from bch import *
def modelo(raw,k=0):
    """huesos, mallas (con desplazamientos para poder editarlas) del modelo k"""
    b,h=abrir(raw); m=tabla(b,h,0)[k]; q=struct.unpack_from('<5I',b,m+0x34); s=struct.unpack_from('<9I',b,m+0x34+20+0x28)
    M=dict(b=b,h=h,off=m,mats=q[0],nmats=q[1],obj=q[3],nobj=q[4],bones=s[0],nb=s[1],raw=s)
    B=[]
    for i in range(s[1]):
        o=s[0]+i*100; f,par=struct.unpack_from('<Ih',b,o); v=struct.unpack_from('<21f',b,o+8)
        B.append((cad(b,U(b,o+92)),par,v[0:3],v[3:6],v[6:9],v[9:21]))
    M['B']=B; M['O']=[]
    for i in range(q[4]):
        o=q[3]+i*0x38; mat,fl,node,pr,vc,vn,fo,fn,ec,en=struct.unpack_from('<4H6I',b,o)
        r,_=ordenes(b,vc,vn); F=[]
        for j in range(fn):
            fp=fo+j*0x34; sk,n=struct.unpack_from('<2H',b,fp); ids=struct.unpack_from('<20H',b,fp+4)[:n]; co,cn=struct.unpack_from('<2I',b,fp+44)
            fr,_=ordenes(b,co,cn); F.append((sk,ids,fr.get(0x227),fr.get(0x228),co,cn))
        M['O'].append(dict(o=o,mat=mat,fl=fl,node=node,pr=pr,r=r,F=F,vc=vc,vn=vn))
    return M
