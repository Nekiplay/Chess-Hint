"""Offline model builder. Requires numpy, cairosvg, opencv-python-headless, scikit-learn."""
import sys, subprocess
from pathlib import Path
import cv2, cairosvg, numpy as np
from sklearn.svm import LinearSVC

themes = 'cburnett merida maestro staunty cardinal california chessnut gioco icpieces mpchess fresca'.split()
labels = 'PNBRQKpnbrqk'
rng=np.random.default_rng(42)
def sprite(folder,theme,symbol):
    name=('w' if symbol.isupper() else 'b')+symbol.upper()
    svg=folder/f'{theme}_{name}.svg'
    if not svg.exists():
        subprocess.run(['curl','-fsSL',f'https://raw.githubusercontent.com/lichess-org/lila/master/public/piece/{theme}/{name}.svg','-o',svg],check=True)
    data=cairosvg.svg2png(bytestring=svg.read_bytes(),output_width=96,output_height=96)
    return cv2.imdecode(np.frombuffer(data,np.uint8),-1)

def sample(img):
    c=img.astype(np.int16)
    lum=(c[:,:,0]+2*c[:,:,1]+c[:,:,2])//4
    dark=np.clip(142-lum,0,85)
    bright=np.clip(lum-165,0,85)*(c.max(2)-c.min(2)<16)
    # Gold pieces have a saturated yellow fill. Beige and highlighted
    # backgrounds have a smaller red/blue difference.
    gold=(c[:,:,2]-c[:,:,0]>95) & (c[:,:,2]>c[:,:,1]+12)
    bright[gold]=np.clip((lum[gold]-78)*.85,0,85)
    f=np.stack([dark,bright],axis=2)
    f[:6,:6]=f[:6,-6:]=f[-6:,:6]=f[-6:,-6:]=0
    return f.reshape(16,2,16,2,2).mean((1,3)).flatten()/85

def train(folder):
    folder.mkdir(exist_ok=True)
    X,Y=[],[]
    for theme in themes:
        for i,sym in enumerate(labels):
            src=sprite(folder,theme,sym)
            for variant in range(180):
                n=int(rng.choice([18,21,24,29,33,45,56,66,79,100]))
                rgba=cv2.resize(src,(n,n),interpolation=cv2.INTER_AREA).astype(float)
                a=rgba[:,:,3:]/255
                bg=rng.choice([[181,136,99],[239,215,179],[115,150,82],[237,237,209],[202,208,109],[151,158,63],[112,145,91]])[::-1]
                rgb=rgba[:,:,:3]
                if variant>=90:
                    kind=variant%4
                    if kind==0:
                        bg=rng.choice([[242,242,242],[108,151,64],[248,248,150]])[::-1]
                        if sym.isupper():
                            rgb=rgb*np.array([.15,.62,.56])+np.array([3,50,112])
                        else:
                            rgb=rgb*.25+np.array([48,54,58])
                    elif kind==1:
                        bg=rng.choice([[255,246,242],[242,242,242],[180,138,118]])[::-1]
                    elif kind==2:
                        bg=rng.choice([[250,218,180],[196,139,96],[249,174,144]])[::-1]
                        if sym.islower():
                            outline=cv2.dilate(a[:,:,0],np.ones((3,3),np.uint8))[:,:,None]
                            bg=230*outline+bg*(1-outline)
                            rgb=rgb*.74+32
                    else:
                        bg=rng.choice([[115,150,82],[237,237,209],[239,215,179]])[::-1]
                img=(rgb*a+(1-a)*bg).astype(np.uint8)
                if variant>=90 and rng.random()<.3:
                    img=cv2.GaussianBlur(img,(3,3),.55)
                delta=rng.uniform(-.026,.026,2)
                idx=lambda d: np.clip(((np.arange(32)+.5+32*d)*n/32).astype(int),0,n-1)
                X.append(sample(img[idx(delta[0])[:,None],idx(delta[1])]))
                Y.append(i)
    model=LinearSVC(C=.2,dual=False,max_iter=1500).fit(X,Y)
    print('training accuracy',model.score(X,Y))
    np.column_stack((model.coef_,model.intercept_)).astype('<f4').tofile('src/pieces.bin')
if __name__=='__main__': train(Path(sys.argv[1]))
