from train import *
folder=Path(sys.argv[1])
out=Path(sys.argv[2])
out.mkdir(exist_ok=True)
for theme in themes:
    sprites={p:sprite(folder,theme,p) for p in labels}
    for size in (160,192,241,320,447,528,608,633):
        flip=size%2==1
        brown=size in [160,241,608]
        cells='rn.qkb.rppp.pppp...p.n.......b.....P.B....N.....PPP.PPPPR..QKBNR'
        assert len(cells)==64
        if flip: cells=cells[::-1]
        a=np.full((size+70,size+300,4),33,np.uint8)
        for i,p in enumerate(cells):
            x=i%8;y=i//8
            x0,x1=round(x*size/8)+24,round((x+1)*size/8)+24
            y0,y1=round(y*size/8)+12,round((y+1)*size/8)+12
            bg=([[240,217,181],[181,136,99]] if brown else [[237,237,209],[115,150,82]])[(x+y)%2]
            if i in (2,29):bg=[203,210,110]
            img=a[y0:y1,x0:x1,:3]
            img[:]=bg[::-1]
            if p!='.':
                rgba=cv2.resize(sprites[p],(x1-x0,y1-y0),interpolation=cv2.INTER_AREA).astype(float)
                alpha=rgba[:,:,3:]/255
                img[:]=rgba[:,:,:3]*alpha+img*(1-alpha)
        (out/f'{theme}-{size}').write_bytes(cells.encode()+a.tobytes())
        # Extra samples with coordinate glyphs and fractional rendering blur.
        for j in range(8):
            for col in (0,7):
                cv2.putText(a,str(j+1),(24+round((col+.02)*size/8),12+round((j+.16)*size/8)),cv2.FONT_HERSHEY_SIMPLEX,size/1500,(15,15,15,255),1,cv2.LINE_AA)
            cv2.putText(a,'abcdefgh'[j],(24+round((j+.88)*size/8)-1,12+size-2),cv2.FONT_HERSHEY_SIMPLEX,size/1500,(255,255,255,255),1,cv2.LINE_AA)
        a=cv2.GaussianBlur(a,(3,3),.55)
        (out/f'blur-{theme}-{size}').write_bytes(cells.encode()+a.tobytes())
