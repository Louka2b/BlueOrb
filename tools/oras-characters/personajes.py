"""personajes.py <carpeta romfs> : escribe a/0/2/1 (modelos) y a/0/2/2 (fichas) con Maximo y N en huecos libres"""
import sys,os
from ene import *
from multiprocessing import Pool
# hueco: (modelo base, personaje)
HUECOS={130:(172,'maximo'),131:(172,'n'),132:(171,'maximo'),133:(171,'n'),134:(317,'maximo'),135:(317,'n'),136:(316,'maximo'),137:(316,'n'),138:(182,'n'),
 # para el companero a pie: sin gafas ni aletas de buceo (mallas 5-7), que el juego solo le oculta al protagonista
 152:(172,'maximo'),153:(172,'n'),154:(171,'maximo'),155:(171,'n'),156:(172,None),157:(171,None)}
# ficha de persona del mapa (la 182) con el cuerpo del protagonista: asi la usa el companero
FICHAS={140:152,141:153,142:154,143:155,144:156,145:157,146:134,147:135,148:136,149:137,150:317,151:316}
def uno(a):
    i,(base,quien)=a; X=garc('/a/0/2/1'); P=mini(lz(X[base])); T=modelo(P[0]); nm={}; tm=texmat(T)
    for k,o in enumerate(T['O']):
        t=tm[o['mat']][1]
        for z in('body','face','head'):
            if t.endswith(z): nm.setdefault(z,[]).append(k)
    if i>=152: vac0=(5,6,7)
    else: vac0=()
    if quien is None:
        r=injerta(P[0],{},{},vac0); c=junta(b'MM',[r]+P[1:]); S=Image.new('RGB',(440,220))
        for j,an in enumerate((.5,np.pi+.5)): S.paste(dibuja(partes(r,lambda g:g['malla'] not in vac0)[2],an,220,46,19),(j*220,0))
        return i,lz11(c),S,(base,quien,nm,vac0,len(P[0]),len(r))
    if quien=='n': cu,ca,he,bt,ft,ht=piezas_n(X,T)
    else:
        M,Q=cuerpo(mini(lz(X[182]))[0],T); cu,ca,he=Q[0],Q[1],Q[2]; bt,ft,ht=[img(M,z) for z in('body','face','head')]
    pre=tm[T['O'][nm['face'][0]]['mat']][1][:-4]; vac=[k for z in nm.values() for k in z[1:]]+list(vac0)
    r=injerta(P[0],{nm['body'][0]:cu,nm['face'][0]:ca,nm['head'][0]:he},{pre+'body':bt,pre+'face':ft,pre+'head':ht},vac)
    c=junta(b'MM',[r]+P[1:]); S=Image.new('RGB',(440,220)); ok=[nm[z][0] for z in nm]
    for j,an in enumerate((.5,np.pi+.5)): S.paste(dibuja(partes(r,lambda g:g['malla'] in ok or base in(316,317))[2],an,220,46,19),(j*220,0))
    return i,lz11(c),S,(base,quien,nm,vac,len(P[0]),len(r))
if __name__=='__main__':
    X=garc('/a/0/2/1'); Y=garc('/a/0/2/2'); print('ficha!=modelo',[(i,struct.unpack_from('<H',y,20)[0]) for i,y in enumerate(Y[:510]) if struct.unpack_from('<H',y,20)[0]!=i][:20]); print('huecos',[len(X[i]) for i in HUECOS],[Y[i].hex() for i in(130,317,316)])
    with Pool(8) as p: R=p.map(uno,HUECOS.items(),1)
    ch={}; fi={}; S=Image.new('RGB',(1320,1100))
    for k,(i,z,im,inf) in enumerate(R):
        print(i,inf,len(z)); ch[i]=z; S.paste(im,(k%3*440,k//3*220)); y=bytearray(Y[HUECOS[i][0]]); struct.pack_into('<H',y,20,i)
        if i==138: struct.pack_into('<H',y,0,i)
        fi[i]=bytes(y)
    for i,m in FICHAS.items():
        y=bytearray(Y[182]); struct.pack_into('<H',y,0,i); struct.pack_into('<H',y,20,m); fi[i]=bytes(y)
    S.save('v5.png'); D=sys.argv[1]; os.makedirs(D+'/a/0/2',exist_ok=True)
    for n,c in (('1',ch),('2',fi)): open(D+'/a/0/2/'+n,'wb').write(garc_nuevo('/a/0/2/'+n,c))
