from injerto import *
def cuerpo(src,T,ok=lambda g:True,u=None):
    """piezas de un modelo por material, ya puestas en el esqueleto T"""
    M,G,_=partes(src); R={}
    for g in G:
        if not ok(g): continue
        P,N,B=retarget(g,M,T,u); R.setdefault(g['mat'],[]).append((P,N,g['uv'],B,g['w'],g['tri']))
    return M,{k:une(v) for k,v in R.items()}
def img(M,s): return next(v for k,v in M['tx'].items() if s in k)
if __name__=='__main__':
    X=garc('/a/0/2/1'); src=mini(lz(X[182]))[0]; dst=mini(lz(X[172])); T=modelo(dst[0]); M,P=cuerpo(src,T)
    print({k:(v[0].min(0),v[0].max(0),len(v[5])) for k,v in P.items()})
    n='rstr0002_00_fi_'; print([ (i,texmat(T)[i][1]) for i in range(T['nmats'])])
    r=injerta(dst[0],{0:P[0],1:P[1],2:P[2]},{n+'body':img(M,'body'),n+'face':img(M,'face'),n+'head':img(M,'head')},(3,4))
    print(len(dst[0]),len(r)); open('p_maximo.bch','wb').write(r)
    _,_,p=partes(r); S=Image.new('RGB',(900,300))
    for j,a in enumerate((0.4,np.pi+.4)): S.paste(dibuja(p,a,300),(j*300,0))
    S.paste(dibuja(partes(r,lambda g:g['malla']<5)[2],.4,300),(600,0)); S.save('v2.png')
