"""Makes Iceoff Han from the Noto Sans CJK that is installed: make.py FOLDER"""
import sys
from fontTools.ttLib import TTFont
from fontTools import subset
want=set()
for hi in range(0xa1,0xfa):
    for lo in [*range(0x40,0x7f),*range(0xa1,0xff)]:
        for c in ('big5','big5hkscs','gb2312'):
            try: want|=set(map(ord,bytes([hi,lo]).decode(c)))
            except UnicodeDecodeError: pass
for hi in range(0x87,0xff):
    for lo in [*range(0x40,0x7f),*range(0xa1,0xff)]:
        try: want|=set(map(ord,bytes([hi,lo]).decode('big5hkscs')))
        except UnicodeDecodeError: pass
for a,b in ((0x3000,0x3130),(0x31a0,0x3200),(0xfe10,0xfe20),(0xfe30,0xfe70),(0xff00,0xfff0),(0x2010,0x2030),(0x2460,0x2500),(0x3200,0x3300)): want|=set(range(a,b))
# GPUI takes no typeface that has no letters, though those of Inter come first.
want-=set(range(0x7f,0x250))
want|=set(range(0x20,0x7f))
for w in ('Regular','Bold'):
    f=TTFont(f'/usr/share/fonts/opentype/noto/NotoSansCJK-{w}.ttc',fontNumber=[i for i in range(10) if TTFont(f'/usr/share/fonts/opentype/noto/NotoSansCJK-{w}.ttc',fontNumber=i)['name'].getDebugName(1)=='Noto Sans CJK TC'][0])
    o=subset.Options(); o.layout_features=['ccmp']; o.name_IDs=[0,1,2,3,4,5,6,13,14]; o.hinting=False; o.desubroutinize=False; o.notdef_outline=True; o.drop_tables+=['vhea','vmtx','VORG','BASE','GPOS']
    s=subset.Subsetter(o); s.populate(unicodes=want); s.subset(f)
    n=f['name']; n.names=[r for r in n.names if r.platformID==3 and r.langID==0x409]
    for i,t in ((1,'Iceoff Han'),(2,w),(3,f'Iceoff Han {w}'),(4,f'Iceoff Han {w}'),(6,f'IceoffHan-{w}'),(5,'Version 1.000; made from Noto Sans CJK TC')): n.setName(t,i,3,1,0x409)
    c=f['CFF '].cff; c.fontNames[0]=f'IceoffHan-{w}'
    f.save(f'{sys.argv[1]}/IceoffHan-{w}.otf'); print(w,len(f.getGlyphOrder()),n.getDebugName(0),n.getDebugName(13))
