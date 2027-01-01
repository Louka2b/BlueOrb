"""retratos.py : Maximo, N, Bruno y Aura de cuerpo entero para el selector (240x300, fondo transparente)"""
from personajes import *
def de(z,oc=()):
    r=mini(lz(z))[0]; S_=720
    im=np.array(dibuja(partes(r,lambda g:g['malla'] not in oc)[2],.35,S_,34,16.5)).astype(int); a=(np.abs(im-90).sum(2)>0)*255
    return Image.fromarray(np.dstack([im,a]).astype(np.uint8),'RGBA').crop((72,0,648,720)).resize((240,300),Image.LANCZOS)
if __name__=='__main__':
    X=garc('/a/0/2/1'); D='../../engine/zakuro/crates/zakuro/src/retratos/'; os.makedirs(D,exist_ok=True); H=Image.new('RGB',(960,300),(20,30,50))
    for k,(n,z,oc) in enumerate((('0',X[172],(5,6,7)),('1',uno((130,HUECOS[130]))[1],(3,4,5,6,7)),('2',uno((131,HUECOS[131]))[1],(3,4,5,6,7)),('3',X[171],(5,6,7)))):
        im=de(z,oc); im.save(D+n+'.png'); H.paste(im,(k*240,0),im)
    H.save('retratos.png')
