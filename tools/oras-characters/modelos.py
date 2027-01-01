"""modelos.py : piezas de los paquetes GARC con modelos (gen 6: contenedores de 2 letras con BCH dentro)"""
from trdata import *
def mini(b):
    """contenedor: 2 letras, u16 n, u32 desplazamientos[n+1]"""
    if len(b)<8 or not b[:2].isalpha(): return None
    n=struct.unpack_from('<H',b,2)[0]
    if not 0<n<200 or len(b)<8+4*n: return None
    o=struct.unpack_from('<%dI'%(n+1),b,4)
    if o[0]>len(b) or o[0]<4 or any(a>c for a,c in zip(o,o[1:])) or o[-1]>len(b)+0x80: return None
    return [b[a:c] for a,c in zip(o,o[1:])]
def nombres(b):
    """nombres imprimibles de la tabla de cadenas de un BCH"""
    s,e=struct.unpack_from('<I',b,0xC)[0],struct.unpack_from('<I',b,0x10)[0]
    return [x.decode('latin1') for x in b[s:e].split(b'\0') if x]
