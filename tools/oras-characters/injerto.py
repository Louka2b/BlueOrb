"""injerto.py : pone mallas y texturas de otros modelos dentro de un BCH, sin tocar sus huesos ni sus animaciones"""
from vista import *
def lz11(b):
    """comprime (busqueda simple con tabla) en LZ11"""
    o=bytearray(b'\x11'+len(b).to_bytes(3,'little')); i=0; n=len(b); T={}
    while i<n:
        fl=0; buf=bytearray()
        for k in range(8):
            if i>=n: break
            L=0; key=b[i:i+3]; c=T.get(key); 
            if c is not None and i-c<=4096 and len(key)==3:
                D=i-c; m=min(n-i,0x110)
                while L<m and b[c+L]==b[i+L]: L+=1
            if L>=3:
                fl|=0x80>>k; d=D-1
                if L<=16: buf+=bytes([((L-1)<<4)|d>>8,d&255])
                else: q=L-0x11; buf+=bytes([q>>4,((q&15)<<4)|d>>8,d&255])
                for j in range(i,i+L): T[b[j:j+3]]=j
                i+=L
            else: T[key]=i; buf.append(b[i]); i+=1
        o.append(fl); o+=buf
    while len(o)%4: o.append(0)
    return bytes(o)
def junta(let,P):
    """contenedor de 2 letras"""
    n=len(P); o=(4+4*(n+1)+127)&~127; h=let+struct.pack('<H',n); C=[]; d=b''
    for x in P: C.append(o+len(d)); d+=x+bytes(-len(x)%128)
    C.append(o+len(d)); h+=struct.pack('<%dI'%(n+1),*C); return h.ljust(o,b'\0')+d
def cod(im,f):
    """imagen RGBA -> 565 (3) o 5551 (2)"""
    h,w=im.shape[:2]; a=im.astype(int); v=(a[...,0]>>3)<<11|(a[...,1]>>2)<<5|a[...,2]>>3 if f==3 else (a[...,0]>>3)<<11|(a[...,1]>>3)<<6|(a[...,2]>>3)<<1|(a[...,3]>127)
    x,y=np.array([m[0] for m in MOR]),np.array([m[1] for m in MOR]); t=v.reshape(h//8,8,w//8,8).transpose(0,2,1,3); return t[:,:,y,x].astype('<u2').tobytes()
def retarget(g,S,T,u=None):
    """vertices de la cara g del esqueleto S al esqueleto T; devuelve pos,nrm,huesos de T"""
    sn=[x[0] for x in S['B']]; tn={x[0]:i for i,x in enumerate(T['B'])}; WS,WT=mundo(S),mundo(T)
    u=u or WT[tn['Waist']][1,3]/WS[sn.index('Waist')][1,3]; mp={}; A={}
    hijo={'LThigh':'LLeg','LLeg':'LFoot','RThigh':'RLeg','RLeg':'RFoot','LArmA':'LForeArm','RArmA':'RForeArm','LForeArm':'LHand','RForeArm':'RHand','Spine1':'Spine2','Spine2':'Neck','Neck':'Head'}
    for i in np.unique(g['bone']):
        j=i
        while sn[j] not in tn and S['B'][j][1]>=0: j=S['B'][j][1]
        if sn[j] not in tn: j=sn.index('Origin')
        e=np.array([u,u,u,1.]); c=hijo.get(sn[j])
        if c and c in sn and c in tn: e[0]=abs(T['B'][tn[c]][4][0])/max(abs(S['B'][sn.index(c)][4][0]),1e-3)
        A[i]=WT[tn[sn[j]]]@np.diag(e)@np.linalg.inv(WS[j]); mp[i]=tn[sn[j]]
    P=np.zeros((len(g['pos']),3)); N=np.zeros_like(P); H=np.c_[g['pos'],np.ones(len(P))]
    for k in range(g['bone'].shape[1]):
        for i in np.unique(g['bone'][:,k]):
            q=g['bone'][:,k]==i; P[q]+=(H[q]@A[i].T)[:,:3]*g['w'][q,k:k+1]; N[q]+=(g['nrm'][q]@np.linalg.inv(A[i][:3,:3]))*g['w'][q,k:k+1]
    N/=np.linalg.norm(N,axis=1,keepdims=True)+1e-9; return P,N,np.vectorize(mp.get)(g['bone'])
def une(L):
    """junta piezas (pos,nrm,uv,bone,w,tri)"""
    m=max(x[3].shape[1] for x in L); R=[[] for _ in range(6)]; n=0
    for p,nn,uv,bo,w,t in L:
        k=m-bo.shape[1]; R[0].append(p);R[1].append(nn);R[2].append(uv);R[3].append(np.hstack([bo,np.repeat(bo[:,:1],k,1)]));R[4].append(np.hstack([w,np.zeros((len(w),k))]));R[5].append(t+n); n+=len(p)
    return [np.concatenate(x) for x in R]
def injerta(raw,mallas,tex,vacias=()):
    """mallas: {n de malla: pieza unida}; tex: {nombre: imagen RGBA}; vacias: mallas que se ocultan"""
    raw=bytearray(raw); M=modelo(bytes(raw)); h=M['h']; b=M['b']; add=bytearray(); base=h['dat']+h['ldat']; base=(base+127)&~127
    libre=[]
    def add_off(d,al=16):
        for q in libre:
            a=-(-q[0]//al)*al
            if a+len(d)<=q[1]: raw[a:a+len(d)]=d; q[0]=a+len(d); return a-h['dat']
        add.extend(bytes(-len(add)%al)); o=len(add); add.extend(d); return o+base-h['dat']
    rel={} 
    for i in range(h['rel'],h['rel']+h['lrel'],4):
        v=U(raw,i); rel.setdefault(v&0x1FFFFFF if 0 else ((v>>25),(v&0x1FFFFFF)),i)
    def busca(co,cn,reg):
        o=co; e=co+cn*4
        while o<e:
            v,c=struct.unpack_from('<2I',raw,o); i=c&0xFFFF; x=(c>>20)&0x7FF; inc=c>>31
            if i==reg: return o
            for k in range(x):
                if i+(k+1)*inc==reg: return o+8+4*k
            o+=8+4*x+(4 if x&1 else 0)
    G=geo(bytes(raw))[1]; usos=[]
    for g in G:
        o=M['O'][g['malla']]
        if g['malla'] in mallas: a=o['r'][0x203]; usos.append([a,a+max(x['pos'].shape[0] for x in G if x['malla']==g['malla'])*g['st']])
    for k in mallas:
        for f in M['O'][k]['F']: pass
    for t in tabla(b,h,3):
        nn=[cad(b,U(b,t+c)) for c in range(0x18,0x24,4) if h['str']<=U(b,t+c)<h['str']+h['lstr']]
        if nn and nn[0] in tex:
            r,_=ordenes(b,U(b,t),U(b,t+4)); w_,h_=r[0x82]>>16,r[0x82]&0x7FF; usos.append([r[0x85],r[0x85]+w_*h_*{0:32,1:24,2:16,3:16,4:16,5:16,12:4,13:8}[r[0x8e]]//8])
    usos.sort()
    for u_ in usos:
        if libre and u_[0]<=libre[-1][1]: libre[-1][1]=max(libre[-1][1],u_[1])
        else: libre.append(list(u_))
    nom=[cad(b,U(b,t+0x1C)) if h['str']<=U(b,t+0x1C)<h['str']+h['lstr'] else None for t in tabla(b,h,3)]
    for t in tabla(b,h,3):
        nn=[cad(b,U(b,t+c)) for c in range(0x18,0x24,4) if h['str']<=U(b,t+c)<h['str']+h['lstr']]; im=tex.get(nn[0] if nn else '')
        if im is None: continue
        f=2 if (im[...,3]<128).any() else 3; od=add_off(cod(im,f),128); raw[t+0x18]=f
        for c,(rs,ra,rf) in enumerate(((0x82,0x85,0x8e),(0x92,0x95,0x96),(0x9a,0x9d,0x9e))):
            co,cn=U(b,t+8*c),U(b,t+8*c+4)
            for reg,val in ((rs,im.shape[1]<<16|im.shape[0]),(ra,od),(rf,f)): struct.pack_into('<I',raw,busca(co,cn,reg),val)
    for k,(p,nn,uv,bo,w,t) in mallas.items():
        o=M['O'][k]; g=next(x for x in G if x['malla']==k); nb=g['A'][7][2] if 7 in g['A'] else 1; nw=g['A'][8][2] if 8 in g['A'] else 0
        # reparte triangulos en grupos de hasta 20 huesos
        F=o['F']; grupos=[[set(),[]] for _ in F]; w=w.copy(); w[w<.02]=0
        for tr in t:
            s={int(bo[v,c]) for v in tr for c in range(bo.shape[1]) if w[v,c]>0}
            for q in grupos:
                if len(q[0]|s)<=18: q[0]|=s; q[1].append(tr); break
            else: raise Exception('huesos de mas en malla %d'%k)
        V=bytearray(); nv=0
        for (ids,T3),f in zip(grupos,F):
            ids=sorted(ids) or [f[1][0]]; lut={a:i for i,a in enumerate(ids)}; T3=np.array(T3,int).reshape(-1,3); us,inv=np.unique(T3,return_inverse=True) if len(T3) else (np.zeros(0,int),np.zeros(0,int))
            for v in us:
                r=bytearray(g['st']); A=g['A']
                def put(a,val):
                    of,ty,m=A[a]; struct.pack_into('<%d%s'%(m,'f' if ty[0]=='<f4' else 'B'),r,of,*val)
                put(0,p[v]); put(1,nn[v]); put(4,uv[v])
                if 3 in A: put(3,[255]*A[3][2])
                if nw:
                    od=np.argsort(-w[v])[:nw]; q=w[v][od]; q=np.round(q/q.sum()*100).astype(int); q[0]+=100-q.sum(); q=list(q)+[0]*(nw-len(q)); bb=[lut[int(bo[v,c])] if w[v,c]>0 else 0 for c in od]; bb+= [0]*(nb-len(bb)); put(8,q); put(7,bb[:nb])
                elif 7 in A: put(7,[lut.get(int(bo[v,0]),0)]*nb)
                V+=r
            ix=(inv.reshape(-1)+nv).astype('<u2') if len(us) else np.zeros(3,'<u2'); nv+=len(us)
            assert nv<65536; fp=next(F0 for F0 in range(U(b,o['o']+16),U(b,o['o']+16)+0x34*len(F),0x34) if U(b,F0+44)==f[4])
            struct.pack_into('<2H',raw,fp,1,len(ids)); struct.pack_into('<20H',raw,fp+4,*(ids+[0]*(20-len(ids))))
            oi=add_off(ix.tobytes()); q=busca(f[4],f[5],0x227); struct.pack_into('<I',raw,q,oi); struct.pack_into('<I',raw,busca(f[4],f[5],0x228),len(ix))
            rk=(0x28,(q-h['gpu'])//4)
            if rk in rel: struct.pack_into('<I',raw,rel[rk],0x27<<25|rk[1])
        ov=add_off(bytes(V)); struct.pack_into('<I',raw,busca(o['vc'],o['vn'],0x203),ov)
        # caja que usa el juego para no dibujar lo que no se ve: la amplia
    for k in vacias:
        for f in M['O'][k]['F']: struct.pack_into('<I',raw,busca(f[4],f[5],0x228),3); q=busca(f[4],f[5],0x227); struct.pack_into('<I',raw,q,add_off(bytes(6))); rk=(0x28,(q-h['gpu'])//4); rk in rel and struct.pack_into('<I',raw,rel[rk],0x27<<25|rk[1])
    # recompone: datos + lo nuevo + reubicacion
    add+=bytes(-len(add)%128); R=bytes(raw[:h['dat']+h['ldat']]).ljust(base,b'\0')+bytes(add); nr=len(R); R+=bytes(raw[h['rel']:h['rel']+h['lrel']]); R=bytearray(R)
    struct.pack_into('<I',R,0x18,nr); struct.pack_into('<I',R,0x1C,nr); struct.pack_into('<I',R,8+4*9,nr-h['dat']); return bytes(R)
def garc_nuevo(path,cambios):
    """copia del GARC con subarchivos cambiados {i: bytes}"""
    o,sz=F[path]; g=bytearray(d[o:o+sz]); hs,data=U(g,4),U(g,16); fo=hs; n=struct.unpack_from('<H',g,fo+8)[0]; fb=fo+U(g,fo+4); D=bytearray(); mx=0
    for i in range(n):
        q=fb+12+U(g,fo+12+4*i); bits,s,e,l=struct.unpack_from('<4I',g,q); assert bits==1; x=cambios.get(i,bytes(g[data+s:data+s+l])); a=len(D); D+=x; l=len(x); D+=b'\xff'*(-len(D)%4); mx=max(mx,l); struct.pack_into('<3I',g,q+4,a,len(D),l)
    R=g[:data]+D; struct.pack_into('<I',R,20,len(R)); print('cabecera',[hex(U(g,k)) for k in range(0,0x1C+8,4)],'mayor',hex(mx)); 
    p=data-12; assert R[p:p+4]==b'BMIF'; struct.pack_into('<I',R,p+8,len(D))
    for k in (0x18,0x1C,0x20):
        if U(g,k) and U(g,k)<mx and k+4<=hs: struct.pack_into('<I',R,k,(mx+3)&~3)
    return bytes(R)
