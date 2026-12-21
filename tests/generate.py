"""Generate deterministic PDF fixtures, using only Python's standard library."""
from pathlib import Path
import struct, zlib
D = Path(__file__).parent

def pages(n):
    p = {1:b'<< /Type /Catalog /Pages 2 0 R >>', 2: f'<< /Type /Pages /Count {n} /Kids [{" ".join(f"{i+3} 0 R" for i in range(n))}] >>'.encode()}
    for i in range(n): p[i+3]=b'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << >> >>'
    return p

def add(b, num, obj):
    pos=len(b); b.extend(f'{num} 0 obj\n'.encode()+obj+b'\nendobj\n'); return pos

def classic(path,n):
    b=bytearray(b'%PDF-1.4\n'); pos={k:add(b,k,v) for k,v in pages(n).items()}; x=len(b)
    b.extend(f'xref\n0 {len(pos)+1}\n0000000000 65535 f \n'.encode())
    for k in pos: b.extend(f'{pos[k]:010} 00000 n \n'.encode())
    b.extend(f'trailer\n<< /Size {len(pos)+1} /Root 1 0 R >>\nstartxref\n{x}\n%%EOF\n'.encode()); path.write_bytes(b); return b,x

def compressed(path,n,predictor):
    b=bytearray(b'%PDF-1.5\n'); p=pages(n); stream_no=n+3; xref_no=n+4
    body=b''; head=b''
    for k,v in p.items(): head+=f'{k} {len(body)} '.encode(); body+=v+b'\n'
    raw=zlib.compress(head+body); off=add(b,stream_no,f'<< /Type /ObjStm /N {len(p)} /First {len(head)} /Length {len(raw)} /Filter /FlateDecode >>\nstream\n'.encode()+raw+b'\nendstream')
    x=len(b); entries=[(0,0,65535)]+[(2,stream_no,i) for i in range(len(p))]+[(1,off,0),(1,x,0)]
    rows=[struct.pack('>BIH',*e) for e in entries]; extra=b''
    if predictor:
        prev=bytes(7); filtered=[]
        for row in rows:
            filtered.append(b'\x02'+bytes((a-c)%256 for a,c in zip(row,prev)));prev=row
        rows=filtered; extra=b' /DecodeParms << /Predictor 12 /Columns 7 >>'
    data=zlib.compress(b''.join(rows)); add(b,xref_no,f'<< /Type /XRef /Size {xref_no+1} /Root 1 0 R /W [1 4 2] /Length {len(data)} /Filter /FlateDecode'.encode()+extra+b' >>\nstream\n'+data+b'\nendstream')
    b.extend(f'startxref\n{x}\n%%EOF\n'.encode()); path.write_bytes(b)

classic(D/'one.pdf',1); b,prior=classic(D/'classic.pdf',4)
compressed(D/'compressed.pdf',7,False); compressed(D/'predictor.pdf',9,True)
# Incremental update of the page tree (new object 7, new root page count 5).
p=pages(5); a=add(b,2,p[2]); c=add(b,7,p[7]); x=len(b)
b.extend(f'xref\n2 1\n{a:010} 00000 n \n7 1\n{c:010} 00000 n \ntrailer\n<< /Size 8 /Root 1 0 R /Prev {prior} >>\nstartxref\n{x}\n%%EOF\n'.encode()); (D/'incremental.pdf').write_bytes(b)
