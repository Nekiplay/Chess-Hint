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

# Recreate a selected white queen on d3. Two destinations use capture
# rings, fifteen have a translucent dot and the last move is highlighted.
position = 'r.b.k..rpp...ppp...bpn.....qN......P.....PpQ....P....PPPR.B.KB.R'
destinations = 'h7 g6 a6 f5 b5 e4 c4 h3 g3 f3 e3 c3 e2 d2 c2 d1 b1'.split()
assert len(position)==64
for theme in ('cburnett', 'merida', 'maestro', 'chessnut'):
    sprites={p:sprite(folder,theme,p) for p in labels}
    for size in (160,192,241,320,447,528,608,633):
        flip=size%2==1
        cells=position[::-1] if flip else position
        for brown in [True,False]:
            a=np.full((size+70,size+300,4),33,np.uint8)
            for i,p in enumerate(cells):
                x=i%8;y=i//8
                sq=63-i if flip else i
                name='abcdefgh'[sq%8]+str(8-sq//8)
                x0,x1=round(x*size/8)+3,round((x+1)*size/8)+3
                y0,y1=round(y*size/8)+4,round((y+1)*size/8)+4
                bg=([[240,217,181],[181,136,99]] if brown else [[237,237,209],[115,150,82]])[(x+y)%2]
                if name in ('f8','d6'):bg=[173,167,59]
                if name=='d3':bg=[131,150,100]
                img=a[y0:y1,x0:x1,:3]
                img[:]=bg[::-1]
                if name in destinations:
                    yy,xx=np.indices(img.shape[:2])
                    d=((xx+.5)/img.shape[1]-.5)**2+((yy+.5)/img.shape[0]-.5)**2
                    img[d>.48**2 if p!='.' else d<.137**2]=[101,151,131] if (x+y)%2==0 else [53,104,101]
                if p!='.':
                    rgba=cv2.resize(sprites[p],(x1-x0,y1-y0),interpolation=cv2.INTER_AREA).astype(float)
                    alpha=rgba[:,:,3:]/255
                    img[:]=rgba[:,:,:3]*alpha+img*(1-alpha)
            (out/f'selected-{brown}-{theme}-{size}').write_bytes(cells.encode()+a.tobytes())

# A 256px Lichess board inside an 806x400 browser, with the last castling
# move marked. Keep the extra UI outside the board in the detector input.
for theme in ('cburnett','merida','chessnut'):
    cells='r.b..rk.pp...ppp...bpn.....qN......P.B...PpQ....P....PPPR...KB.R'
    assert len(cells)==64
    a=np.full((400,806,4),29,np.uint8)
    a[:82]=65
    a[122:379,415:656]=43
    a[199:204,415:656]=[44,140,105,255]
    for i,p in enumerate(cells):
        row,col=divmod(i,8)
        x,y=150+col*32,123+row*32
        img=a[y:y+32,x:x+32,:3]
        img[:]=([[240,217,181],[181,136,99]][(row+col)%2])[::-1]
        if i in (4,6):img[:]=[110,208,203]
        if p!='.':
            rgba=cv2.resize(sprite(folder,theme,p),(32,32),interpolation=cv2.INTER_AREA).astype(float)
            alpha=rgba[:,:,3:]/255
            img[:]=rgba[:,:,:3]*alpha+img*(1-alpha)
        if col==7:cv2.putText(a,str(8-row),(x+26,y+7),cv2.FONT_HERSHEY_SIMPLEX,.24,(255,255,255,255),1,cv2.LINE_AA)
        if row==7:cv2.putText(a,'abcdefgh'[col],(x+2,y+30),cv2.FONT_HERSHEY_SIMPLEX,.24,(255,255,255,255),1,cv2.LINE_AA)
    (out/f'browser-{theme}-256').write_bytes(cells.encode()+a.tobytes())

# Distinct foreground palettes, external coordinates, and a pale border
# around dark pieces. Include both orientations and a reduced view.
start='rnbqkbnr'+'p'*8+'.'*32+'P'*8+'RNBQKBNR'
gold=start[:36]+'P'+start[37:52]+'.'+start[53:]
border='r.bqkbnrpppppp.p..n...p.....N...................PPPPPPPPRNBQKB.R'
for style,side,layout,palette in [
    ('gold',536,gold,[(242,242,242),(108,151,64)]),
    ('classic',512,start,[(255,246,242),(180,138,118)]),
    ('border',568,border,[(250,218,180),(196,139,96)])]:
    for theme in ('cburnett','merida','gioco','chessnut','maestro'):
        sprites={p:sprite(folder,theme,p) for p in labels}
        for size in (side,256):
            for flip in (False,True):
                cells=layout[::-1] if flip else layout
                a=np.full((size+70,size+300,4),255 if style=='classic' else 41,np.uint8)
                for i,p in enumerate(cells):
                    col,row=i%8,i//8
                    n=size//8
                    x,y=col*n+5,row*n+7
                    idx=63-i if flip else i
                    bg=palette[(row+col)%2]
                    if style=='gold' and idx in (36,52):bg=(248,248,150)
                    if style=='border' and idx in (14,22):
                        bg=(205,109,77) if idx==14 else (249,174,144)
                    img=a[y:y+n,x:x+n,:3]
                    img[:]=bg[::-1]
                    if p!='.':
                        rgba=cv2.resize(sprites[p],(n,n),interpolation=cv2.INTER_AREA).astype(float)
                        alpha=rgba[:,:,3:]/255
                        rgb=rgba[:,:,:3]
                        if style=='gold':
                            if p.isupper():rgb=rgb*np.array([.16,.61,.54])+np.array([2,55,115])
                            else:rgb=rgb*.23+np.array([51,58,60])
                        if style=='border' and p.islower():
                            outline=cv2.dilate(alpha[:,:,0],np.ones((3,3),np.uint8))[:,:,None]
                            img[:]=230*outline+img*(1-outline)
                            rgb=rgb*.73+38
                        img[:]=rgb*alpha+img*(1-alpha)
                    if col==0 and style!='classic':
                        cv2.putText(a,str(8-row),(x+1,y+int(.16*n)),cv2.FONT_HERSHEY_SIMPLEX,n/355,(110,110,110,255),1,cv2.LINE_AA)
                (out/f'{style}-{theme}-{flip}-{size}').write_bytes(cells.encode()+a.tobytes())
