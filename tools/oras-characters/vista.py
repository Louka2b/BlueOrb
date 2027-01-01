"""vista.py : geometria de un BCH a listas de numpy y dibujo rapido"""
from malla import *
from PIL import Image
def rot(r):
    x,y,z=r; cx,sx,cy,sy,cz,sz=np.cos(x),np.sin(x),np.cos(y),np.sin(y),np.cos(z),np.sin(z)
    return np.array([[cz,-sz,0],[sz,cz,0],[0,0,1]])@np.array([[cy,0,sy],[0,1,0],[-sy,0,cy]])@np.array([[1,0,0],[0,cx,-sx],[0,sx,cx]])
def mundo(M):
    W=[]
    for n,p,s,r,t,inv in M['B']:
        A=np.eye(4); A[:3,:3]=rot(r)*np.array(s); A[:3,3]=t; W.append(W[p]@A if p>=0 else A)
    return W
T=[('i1',1),('u1',1),('<i2',2),('<f4',4)]
def geo(raw,M=None):
    """[{pos,nrm,uv,col,bone(indice global Nx4),w,tri,mat,...}] por cara de cada malla"""
    M=M or modelo(raw); b=M['b']; h=M['h']; i16=set()
    for i in range(h['rel'],h['rel']+h['lrel'],4):
        v=U(raw,i)
        if v>>25==0x27: i16.add(h['gpu']+(v&0x1FFFFFF)*4)
    G=[]
    for k,o in enumerate(M['O']):
        r=o['r']; fm=r[0x201]|(r[0x202]&0xFFFF)<<32; fixed=(r[0x202]>>16)&0xFFF; perm=r[0x2bb]; n=(r[0x205]>>28); st=(r[0x205]>>16)&0xFF; off=0; A={}
        comp=r[0x204]|(r[0x205]&0xFFFF)<<32
        for c in range(n):
            a=(comp>>(4*c))&15
            if a>=12: off+=(a-11)*4; continue
            f=(fm>>(4*a))&15; t=T[f&3]; m=(f>>2)+1; A[(perm>>(4*a))&15]=(off,t,m); off+=t[1]*m
        # indices: posicion del 0x227 dentro de los comandos de la cara
        for F in o['F']:
            co,cn=F[4],F[5]; big=None; p=co; e=co+cn*4
            big=any(q in i16 for q in range(co,e,4)); d='<u2' if big else 'u1'
            ix=np.frombuffer(bytes(b[F[2]&0x7FFFFFFF:(F[2]&0x7FFFFFFF)+F[3]*(2 if big else 1)]),d).astype(int)
            nv=ix.max()+1; B=np.frombuffer(bytes(b[r[0x203]:r[0x203]+nv*st]),'u1').reshape(nv,st); g={}
            for a,(of,t,m) in A.items(): g[a]=np.frombuffer(B[:,of:of+t[1]*m].tobytes(),t[0]).reshape(nv,m).astype(float)
            ids=np.array(F[1]); bi=g.get(7,np.zeros((nv,1))).astype(int); w=g.get(8); 
            if w is None: w=np.ones((nv,1))*100
            if w.shape[1]<bi.shape[1]: w=np.hstack([w,np.zeros((nv,bi.shape[1]-w.shape[1]))])
            bi=bi[:,:w.shape[1]]; bo=ids[np.minimum(bi,len(ids)-1)]
            G.append(dict(malla=k,mat=o['mat'],node=o['node'],pos=g[0],nrm=g.get(1),uv=g.get(4),col=g.get(3),bone=bo,w=w/np.maximum(w.sum(1,keepdims=True),1),tri=ix.reshape(-1,3),A=A,st=st,ids=F[1],big=big))
    return M,G
def texmat(M):
    """textura principal de cada material (por nombre)"""
    b=M['b']; R=[]
    for i in range(M['nmats']):
        o=M['mats']+i*0x2C; c=[cad(b,U(b,o+k)) for k in range(0,0x2C,4) if M['h']['str']<=U(b,o+k)<M['h']['str']+M['h']['lstr']]; R.append(c)
    return R
def dibuja(partes,ang=0,S=300,alto=42,cy=17):
    """partes: [(pos,tri,uv,imagen RGBA)]"""
    im=np.full((S,S,3),90,np.uint8); z=np.full((S,S),-1e9); ca,sa=np.cos(ang),np.sin(ang); k=S/alto
    L=np.array([.3,.5,.8]); L/=np.linalg.norm(L)
    for pos,tri,uv,tx in partes:
        P=pos@np.array([[ca,0,-sa],[0,1,0],[sa,0,ca]]); X=P[:,0]*k+S/2; Y=S/2-(P[:,1]-cy)*k; h,w=tx.shape[:2]
        for t in tri:
            x,y,zz=X[t],Y[t],P[t,2]; x0,x1=int(max(0,x.min())),int(min(S-1,x.max()+1)); y0,y1=int(max(0,y.min())),int(min(S-1,y.max()+1))
            d=(x[1]-x[0])*(y[2]-y[0])-(x[2]-x[0])*(y[1]-y[0])
            if x1<x0 or y1<y0 or abs(d)<1e-6: continue
            gx,gy=np.meshgrid(np.arange(x0,x1+1),np.arange(y0,y1+1)); a=((x[1]-gx)*(y[2]-gy)-(x[2]-gx)*(y[1]-gy))/d; b=((x[2]-gx)*(y[0]-gy)-(x[0]-gx)*(y[2]-gy))/d; c=1-a-b
            zi=a*zz[0]+b*zz[1]+c*zz[2]; ok=(a>=-.01)&(b>=-.01)&(c>=-.01)&(zi>z[y0:y1+1,x0:x1+1])
            if not ok.any(): continue
            q=uv[t]; uu=(a*q[0,0]+b*q[1,0]+c*q[2,0]); vv=(a*q[0,1]+b*q[1,1]+c*q[2,1]); C=tx[(((1-vv)%1)*h).astype(int).clip(0,h-1),((uu%1)*w).astype(int).clip(0,w-1)]
            N=np.cross(P[t[1]]-P[t[0]],P[t[2]]-P[t[0]]); N=N/(np.linalg.norm(N)+1e-9); s=.65+.35*abs(N@L); ok&=C[...,3]>60
            im[y0:y1+1,x0:x1+1][ok]=(C[...,:3][ok]*s).astype(np.uint8); z[y0:y1+1,x0:x1+1][ok]=zi[ok]
    return Image.fromarray(im)
def partes(raw,ok=lambda g:True):
    M,G=geo(raw); b,h,R=texturas(raw); tx={n:decod(bytes(b[o:o+w*hh*4]),w,hh,f) for n,(w,hh,f,o) in R.items()}; tm=texmat(M); M['tx']=tx; M['tm']=tm
    return M,G,[(g['pos'],g['tri'],g['uv'],next((tx[c] for c in tm[g['mat']] if c in tx and 'proj' not in c),np.full((4,4,4),200,np.uint8))) for g in G if ok(g)]
if __name__=='__main__':
    import sys; from multiprocessing import Pool
    X=garc('/a/0/2/1'); L=sys.argv[2:]; S=Image.new('RGB',(450*min(4,len(L)),300*((len(L)+3)//4)))
    for k,i in enumerate(L):
        M,G,p=partes(mini(lz(X[int(i)]))[0]); 
        if k==0: print(M['tm'],[ (g['malla'],g['mat'],list(g['A'].items()),g['st'],g['big'],len(g['pos']),g['pos'].min(0),g['pos'].max(0)) for g in G][:3])
        for j,a in enumerate((0.4,np.pi+.4)): S.paste(dibuja(p,a,300).crop((38,0,263,300)),(k%4*450+j*225,k//4*300))
    S.save(sys.argv[1])
