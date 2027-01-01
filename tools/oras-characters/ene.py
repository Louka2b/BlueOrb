"""ene.py : N armado con piezas del propio juego (cuerpo 304, pelo 261, gorra 250, cara de Maximo)"""
from maximo import *
def gris(a): return a[...,:3].astype(float).mean(-1)
def tinte(im,mask,col,lo=0.,hi=1.):
    """pinta la zona con un color conservando las sombras"""
    o=im.copy(); g=gris(im); m=mask; v=g[m]; a,b=np.percentile(v,3),np.percentile(v,97); t=np.clip((g-a)/max(b-a,1),0,1)*(hi-lo)+lo
    for c in range(3): o[...,c]=np.where(m,np.clip(col[c]*t,0,255),o[...,c]).astype(np.uint8)
    return o
def filtra(g,f):
    t=g['tri']; uv=g['uv'][t].mean(1); k=f(uv[:,0]%1,1-uv[:,1]%1); return dict(g,tri=t[k])
def piezas_n(X,T,u=None):
    src=lambda i:mini(lz(X[i]))[0]
    B,GB,_=partes(src(304)); H,GH,_=partes(src(261)); C,GC,_=partes(src(250)); S,GS,_=partes(src(182))
    def pon(M,g,u=u,f=None):
        P,N,bo=retarget(g,M,T,u)
        return [f(P) if f else P,N,g['uv'].copy(),bo,g['w'],g['tri']]
    k=(lambda M:None) 
    cab=mundo(T)[[x[0] for x in T['B']].index('Head')][:3,3]; e=mundo(T)[[x[0] for x in T['B']].index('Waist')][1,3]/15.87
    cuerpo=une([pon(B,g) for g in GB if g['mat']==0])
    cara=une([pon(S,g) for g in GS if g['mat']==1])
    cara[0]=(cara[0]-cab)*[1.0,1.0,1.0]+cab
    piel=lambda u,v:(u<.44)&(v<.70)|(u>.34)&(u<.50)&(v<.22)
    def pelo(P):
        q=(P-cab)/e; y=q[:,1]; s=np.where(y>6.2,.90,1.)[:,None]; q=q*np.c_[s,np.ones_like(s),s]; q[:,1]=np.where(y>9.5,9.5+(y-9.5)*.3,np.where(y<1,1+(y-1)*1.45,y)); k=np.clip((5-y)/6,0,1)[:,None]; q=q*np.c_[1+.16*k,np.ones_like(k),1+.10*k]; return q*e+cab
    ph=une([pon(H,filtra(g,lambda u,v:~piel(u,v)),f=pelo) for g in GH if g['mat']==1]); ph[2][:,0]=(ph[2][:,0]%1)*.5
    ore=une([pon(H,filtra(g,lambda u,v:(u>.34)&(u<.50)&(v<.22)),f=pelo) for g in GH if g['mat']==1]); ore[2][:,0]=(ore[2][:,0]%1)*.5
    def gor(P):
        q=(P-cab)/e; q=q*[1.10,1.0,1.08]+[0,.1,-.1]; return q*e+cab
    gorra=une([pon(C,filtra(g,lambda u,v:(v>.60)),f=gor) for g in GC if g['mat']==1]); gorra[2][:,0]=(gorra[2][:,0]%1)*.5+.5
    cabeza=une([ph,ore,gorra])
    # colores
    bt=img(B,'body').copy(); y,x=np.mgrid[0:128,0:128]; r,gg,b=[bt[...,i].astype(int) for i in range(3)]; rojo=(r>gg*1.8)&(r>45)
    camisa=rojo&(y<66); pant=rojo&(y>=62)&(x<69)&~camisa; zap=(y>=90)&(x>=78)
    bt=tinte(bt,camisa,(244,246,250),.70,1.); bt=tinte(bt,pant,(196,180,142),.62,1.); bt=tinte(bt,rojo&~camisa&~pant&~zap,(60,60,64),.5,1.); bt=tinte(bt,zap&rojo,(96,140,84),.5,1.)
    ht=img(H,'head').copy(); ht[...,:3]=np.where((ht[...,1:2].astype(int)>ht[...,2:3].astype(int)+18),np.clip(ht[...,:3]*[1.28,1.22,1.25]+[6,14,10],0,255),ht[...,:3]).astype(np.uint8); ct=img(C,'head').copy(); r,gg,b=[ct[...,i].astype(int) for i in range(3)]
    y,x=np.mgrid[0:128,0:128]; nar=(y>76)&(r>gg*1.15)&(r>70); visera=nar&(x>89); 
    c2=tinte(ct,(y>76),(246,247,250),.80,1.); osc=(y>76)&(gris(ct)<75); c2[osc]=(34,34,40,255); c2[(y>104)&(x<90)]=(38,38,44,255)
    c2=np.where(visera[...,None],tinte(ct,visera,(52,52,60),.6,1.),c2)
    return cuerpo,cara,cabeza,bt,img(S,'face'),np.hstack([ht,c2])
def n_en(dst,X,nom,vac=(),mats=None):
    T=modelo(dst); cu,ca,he,bt,ft,ht=piezas_n(X,T); return injerta(dst,{0:cu,1:ca,2:he},{nom+'body':bt,nom+'face':ft,nom+'head':ht},vac)
if __name__=='__main__':
    X=garc('/a/0/2/1'); dst=mini(lz(X[182]))[0]; r=n_en(dst,X,'rstr0012_00_fi_'); print(len(dst),len(r)); open('npc_n.bch','wb').write(r)
    p=partes(r)[2]; S=Image.new('RGB',(1600,400))
    for j,a in enumerate((0,.6,np.pi/2,np.pi)): S.paste(dibuja(p,a,400,48,21),(j*400,0))
    S.save('v3.png')
