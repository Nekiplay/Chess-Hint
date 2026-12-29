"""Chess Study: a separate local board and PGN review desktop GUI."""
from __future__ import annotations
import math, os, shutil, sys, json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
import chess, chess.engine
from PySide6.QtCore import Qt, QPointF, QRectF, QTimer, Signal
from PySide6.QtGui import QColor, QFont, QPainter, QPolygonF, QPen, QKeySequence, QShortcut, QFontDatabase
from PySide6.QtWidgets import (QApplication,QWidget,QMainWindow,QVBoxLayout,QHBoxLayout,QGridLayout,QLabel,QPushButton,QComboBox,QLineEdit,QTextEdit,QListWidget,QFileDialog,QInputDialog,QMessageBox,QKeySequenceEdit,QDialog,QDialogButtonBox,QSplitter,QFrame)
from study import Session, motifs, potential_forks, phase, analyze, review_game, summarize, cp

DATA = Path(os.environ.get('LOCALAPPDATA', str(Path.home()/'.local/share')))/'ChessHintStudy'
LAST = DATA/'last.pgn'; CONFIG = DATA/'settings.json'
PALETTES = {'Wood':('#f0d9b5','#b58863'), 'Slate':('#d8e0e9','#65768f'), 'Marble':('#e5e9e9','#8eaaa0'), 'Midnight':('#d3d5eb','#645880'), 'Golden Walnut':('#e9b77f','#935526'), 'Graphite':('#e8e1da','#62606e')}
STRINGS = {
 'title':('Chess Study','Шахматная студия'),'new':('New game','Новая партия'),'open':('Open PGN','Открыть PGN'),'last':('Last game','Последняя партия'),'save':('Save PGN','Сохранить PGN'),'fen':('Import FEN','Импорт FEN'),'engine':('Stockfish executable','Путь к Stockfish'),'analyze':('Analyze position','Анализ позиции'),'review':('Review game','Разбор партии'),'best':('Play best locally','Сыграть лучший локально'),'preview':('Preview continuation','Показать продолжение'),'back':('Previous','Назад'),'next':('Next','Вперёд'),'binds':('Shortcuts','Клавиши'),'stats':('Statistics','Статистика'),'move':('Moves','Ходы'),'tactics':('Tactics','Тактика'),'eval':('Evaluation','Оценка'),'inaccuracy':('Inaccuracies','Неточности'),'mistake':('Mistakes','Ошибки'),'blunder':('Blunders','Зевки'),'acpl':('Average centipawn loss','Средняя потеря сантипешек'),'accuracy':('Training accuracy','Учебная точность'),'opening':('Opening','Дебют'),'middlegame':('Middlegame','Миттельшпиль'),'endgame':('Endgame','Эндшпиль'),'all':('All phases','Все стадии'),'white':('White','Белые'),'black':('Black','Чёрные'),'fork':('Fork','Вилка'),'pin':('Pin','Связка'),'relative_pin':('Relative pin','Относительная связка'),'skewer':('Skewer','Сквозной удар'),'possible':('Possible fork','Возможная вилка'),'local':('Offline board · no screen capture or external input','Локальная доска · без захвата экрана и управления окнами'),'busy':('Analyzing…','Анализ…'),'ready':('Ready','Готово'),'no_engine':('Select a local Stockfish executable first.','Сначала выберите локальный Stockfish.'),'terminal':('Game over','Партия завершена'),'position':('Position','Позиция'),'captures':('Captures in continuation','Взятия в продолжении'),'no_captures':('None','Нет'),'turn':('To move','Ход'),'no_stats':('Review a game to calculate metrics.','Запустите разбор партии для расчёта статистики.'),'approx':('Training accuracy is a local linear metric, not Lichess accuracy.','Учебная точность — локальная линейная метрика, не метрика Lichess.'),'geom':('Tactical patterns are geometric candidates, not guaranteed wins.','Тактические шаблоны предварительные, не гарантируют выигрыш.'),'keys':('Local-window shortcuts only.','Сочетания работают только в окне студии.')}

def color(s):return QColor(s)
class BoardView(QWidget):
    moved=Signal(int,int)
    def __init__(self):
        super().__init__();self.board=chess.Board();self.theme='Wood';self.camera='2D';self.style='Classic';self.flip=False;self.drag=None;self.cursor=None;self.arrows=[];self.marks=[];self.setMinimumSize(420,420);self.setMouseTracking(True)
    def set_board(self,b):
        self.board=b.copy(stack=False);self.drag=None;self.cursor=None;self.update()
    def project(self,x,y,z=0):
        # World-space view, orthographic camera with azimuth and elevation, not screen recognition.
        az,el={'2D':(0,90),'Front 3D':(0,47),'Side 3D':(72,40),'Diagonal 3D':(35,51)}[self.camera]
        if self.flip: az+=180
        a,e=math.radians(az),math.radians(el);x-=4;y-=4
        xx=x*math.cos(a)-y*math.sin(a);yy=x*math.sin(a)+y*math.cos(a)
        span=8*(abs(math.cos(a))+abs(math.sin(a)))
        scale=min(self.width()/(span+1.25),self.height()/(span*math.sin(e)+1.4+1.4*math.cos(e)))
        return QPointF(self.width()/2+xx*scale,self.height()/2+yy*math.sin(e)*scale-z*math.cos(e)*scale)
    def point(self,s,z=0):return self.project(chess.square_file(s)+.5,7-chess.square_rank(s)+.5,z)
    def tile(self,s):
        x=chess.square_file(s);y=7-chess.square_rank(s)
        return QPolygonF([self.project(x,y),self.project(x+1,y),self.project(x+1,y+1),self.project(x,y+1)])
    def at(self,pos):
        for s in chess.SQUARES:
            if self.tile(s).containsPoint(pos,Qt.FillRule.OddEvenFill): return s
        return None
    def mousePressEvent(self,event):
        s=self.at(event.position())
        if event.button()==Qt.MouseButton.LeftButton and s is not None and (p:=self.board.piece_at(s)) and p.color==self.board.turn:
            self.drag=s;self.cursor=event.position(); self.update()
    def mouseMoveEvent(self,event):
        if self.drag is not None:self.cursor=event.position();self.update()
    def mouseReleaseEvent(self,event):
        if self.drag is not None and event.button()==Qt.MouseButton.LeftButton:
            start=self.drag;end=self.at(event.position());self.drag=None;self.cursor=None;self.update()
            if end is not None and start!=end:self.moved.emit(start,end)
    def draw_piece(self,p,s,alpha=255,override=None):
        xy=self.point(s); step=self.project(5,4)-self.project(4,4); size=math.hypot(step.x(),step.y()); size=max(16,size)
        piece_colors={'Golden Walnut':('#f5dfb1','#38291f','#b49663','#a17b60'),'Graphite':('#e3d8ba','#19191c','#a79c83','#74747a')}
        light,dark,light_edge,dark_edge=piece_colors.get(self.theme,('#f4eee0','#253043','#433a33','#b5c3d6'))
        col=QColor(light if p.color else dark);col.setAlpha(alpha)
        edge=QColor(light_edge if p.color else dark_edge);edge.setAlpha(alpha)
        if self.camera!='2D' and override is None:
            height={chess.PAWN:.56,chess.KNIGHT:.88,chess.BISHOP:1.04,chess.ROOK:.79,chess.QUEEN:1.22,chess.KING:1.33}[p.piece_type]
            self.p.setPen(QPen(edge,1.3));self.p.setBrush(col)
            # Stacked elliptical lathe silhouettes, with distinct crown symbols.
            for i,r in [(0,.33),(.10,.29),(.19,.21),(.31,.15),(.52,.19),(.72,.15),(.88,.22)]:
                q=self.point(s,height*i);rad=size*r
                self.p.drawEllipse(QRectF(q.x()-rad,q.y()-rad*.42,rad*2,rad*.84))
            xy=self.point(s,height*.96)
            size*=.64
        if override is not None:xy=override
        font=QFont('DejaVu Sans' if self.style=='Classic' else 'Segoe UI Symbol');font.setPixelSize(int(size*.79));self.p.setFont(font)
        self.p.setPen(QPen(edge,2));glyph=chess.UNICODE_PIECE_SYMBOLS[p.symbol()];r=QRectF(xy.x()-size*.58,xy.y()-size*.62,size*1.16,size*1.24)
        self.p.drawText(r.translated(1,1),Qt.AlignmentFlag.AlignCenter,glyph);self.p.setPen(col);self.p.drawText(r,Qt.AlignmentFlag.AlignCenter,glyph)
    def paintEvent(self,event):
        self.p=QPainter(self);self.p.setRenderHint(QPainter.RenderHint.Antialiasing);self.p.fillRect(self.rect(),color('#121923'));a,b=PALETTES[self.theme]
        self.p.setPen(Qt.PenStyle.NoPen)
        frame={'Golden Walnut':'#704326','Graphite':'#53515e'}.get(self.theme,'#303a48')
        self.p.setBrush(color(frame));self.p.drawPolygon(QPolygonF([self.project(-.36,-.36),self.project(8.36,-.36),self.project(8.36,8.36),self.project(-.36,8.36)]))
        if self.theme=='Golden Walnut':
            self.p.setBrush(Qt.BrushStyle.NoBrush);self.p.setPen(QPen(color('#f8cf78'),2));self.p.drawPolygon(QPolygonF([self.project(-.16,-.16),self.project(8.16,-.16),self.project(8.16,8.16),self.project(-.16,8.16)]));self.p.setPen(Qt.PenStyle.NoPen)
        for s in chess.SQUARES:
            self.p.setBrush(color(a if (chess.square_file(s)+chess.square_rank(s))%2 else b));self.p.drawPolygon(self.tile(s))
        for s in self.marks:
            self.p.setPen(QPen(color('#ffbd63'),3));self.p.setBrush(Qt.BrushStyle.NoBrush);self.p.drawPolygon(self.tile(s))
        self.p.setFont(QFont('DejaVu Sans',9));self.p.setPen(color('#ede2c9'))
        for i in range(8):
            for x,y,label in ((i+.5,8.18,chr(97+i)),(-.18,i+.5,str(8-i))):
                q=self.project(x,y);self.p.drawText(QRectF(q.x()-8,q.y()-8,16,16),Qt.AlignmentFlag.AlignCenter,label)
        if self.drag is not None:
            self.p.setBrush(QColor(84,193,145,100));self.p.setPen(Qt.PenStyle.NoPen);self.p.drawPolygon(self.tile(self.drag))
        for start,end,c in self.arrows:
            a1=self.point(start);b1=self.point(end);d=b1-a1;norm=math.hypot(d.x(),d.y())
            if norm<1:continue
            cell=min(self.width(),self.height())/12;u=d/norm;endp=b1-u*(cell*.40);tip=endp;side=QPointF(-u.y(),u.x())
            self.p.setPen(QPen(color(c),4,Qt.PenStyle.SolidLine,Qt.PenCapStyle.RoundCap));self.p.drawLine(a1+u*5,tip-u*8);self.p.setBrush(color(c));self.p.setPen(Qt.PenStyle.NoPen);self.p.drawPolygon(QPolygonF([tip,tip-u*15+side*7,tip-u*15-side*7]))
        for s,p in sorted(self.board.piece_map().items(),key=lambda item:self.point(item[0]).y()):
            self.draw_piece(p,s,105 if s==self.drag else 255)
        if self.drag is not None and self.cursor is not None:self.draw_piece(self.board.piece_at(self.drag),self.drag,override=self.cursor)
        self.p.end()

class Window(QMainWindow):
    def __init__(self):
        super().__init__();self.resize(1120,790);self.session=Session();self.lang=0;self.engine_path=shutil.which('stockfish') or '';self.keys={'back':'Left','next':'Right','analyze':'Ctrl+Space','best':'Ctrl+Enter','preview':'Ctrl+P'};self.executor=ThreadPoolExecutor(max_workers=1);self.future=None;self.result=None;self.result_fen=None;self.reviews=[];self.previewing=False;self.pending=None;self._loading_moves=False;self.shortcuts=[]
        try:
            data=json.loads(CONFIG.read_text(encoding='utf-8')); self.lang=int(data.get('lang',0));self.engine_path=data.get('engine',self.engine_path);self.keys.update({k:v for k,v in data.get('keys',{}).items() if k in self.keys})
        except (OSError,ValueError,TypeError):pass
        self.build();self.refresh();self.timer=QTimer(self);self.timer.timeout.connect(self.poll);self.timer.start(80)
    def tr(self,key):return STRINGS.get(key,(key,key))[int(self.lang==1)]
    def config(self):
        DATA.mkdir(parents=True,exist_ok=True);CONFIG.write_text(json.dumps({'lang':self.lang,'engine':self.engine_path,'keys':self.keys},ensure_ascii=False,indent=2),encoding='utf-8')
    def build(self):
        self.setWindowTitle(self.tr('title'));self.labels={};self.buttons={};
        for shortcut in self.shortcuts:shortcut.setEnabled(False);shortcut.deleteLater()
        self.shortcuts=[]
        root=QWidget();self.setCentralWidget(root);layout=QVBoxLayout(root);top=QHBoxLayout();layout.addLayout(top);title=QLabel(self.tr('title'));title.setStyleSheet('font-size:27px;font-weight:700;color:#e5efff');top.addWidget(title);top.addStretch();self.language=QComboBox();self.language.addItems(['🇬🇧 English','🇷🇺 Русский']);self.language.setCurrentIndex(self.lang);self.language.currentIndexChanged.connect(self.change_lang);top.addWidget(self.language)
        row=QHBoxLayout();layout.addLayout(row)
        for key,fn in [('new',self.new),('open',self.open),('last',self.last),('save',self.save),('fen',self.fen),('engine',self.engine),('binds',self.binds)]:self.button(row,key,fn)
        split=QSplitter();layout.addWidget(split,1);left=QWidget();right=QWidget();split.addWidget(left);split.addWidget(right);split.setSizes([650,430]);lv=QVBoxLayout(left);rv=QVBoxLayout(right)
        settings=QHBoxLayout();lv.addLayout(settings);self.palette=QComboBox();self.palette.addItems(list(PALETTES));self.camera=QComboBox();self.camera.addItems(['2D','Front 3D','Side 3D','Diagonal 3D']);self.style=QComboBox();self.style.addItems(['Classic','Modern']);self.flip=QPushButton('↻');settings.addWidget(self.palette);settings.addWidget(self.camera);settings.addWidget(self.style);settings.addWidget(self.flip)
        self.board=BoardView();lv.addWidget(self.board,1);self.board.moved.connect(self.drag);self.palette.currentTextChanged.connect(lambda t:self.setting('theme',t));self.camera.currentTextChanged.connect(lambda t:self.setting('camera',t));self.style.currentTextChanged.connect(lambda t:self.setting('style',t));self.flip.clicked.connect(lambda:self.setting('flip',not self.board.flip));self.eval=QLabel();self.eval.setStyleSheet('background:#25364a;padding:12px;border-radius:8px;font-size:16px');lv.addWidget(self.eval);self.continuation=QLabel();self.continuation.setWordWrap(True);lv.addWidget(self.continuation)
        nav=QHBoxLayout();lv.addLayout(nav);self.button(nav,'back',lambda:self.step(-1));self.button(nav,'next',lambda:self.step(1));self.button(nav,'preview',self.show_preview)
        commands=QHBoxLayout();lv.addLayout(commands);self.button(commands,'analyze',self.request_analysis);self.button(commands,'best',self.best)
        rv.addWidget(QLabel(self.tr('move')));self.moves=QListWidget();self.moves.currentRowChanged.connect(self.jump);rv.addWidget(self.moves,1);self.button(rv,'review',self.request_review);rv.addWidget(QLabel(self.tr('stats')));filters=QHBoxLayout();rv.addLayout(filters);self.side=QComboBox();self.side.addItems([self.tr('white'),self.tr('black')]);self.stage=QComboBox();self.stage.addItems([self.tr(k) for k in ('all','opening','middlegame','endgame')]);self.side.currentIndexChanged.connect(self.show_stats);self.stage.currentIndexChanged.connect(self.show_stats);filters.addWidget(self.side);filters.addWidget(self.stage);self.stats=QLabel();self.stats.setWordWrap(True);rv.addWidget(self.stats);rv.addWidget(QLabel(self.tr('tactics')));self.tactics=QListWidget();self.tactics.itemSelectionChanged.connect(self.select_tactic);rv.addWidget(self.tactics,1);note=QLabel(self.tr('geom'));note.setWordWrap(True);rv.addWidget(note);self.status=QLabel(self.tr('local'));layout.addWidget(self.status)
        self.install_keys();self.setStyleSheet('QWidget{background:#121923;color:#dfe9f6;font-size:13px} QPushButton,QComboBox,QLineEdit,QKeySequenceEdit{background:#233044;border:1px solid #3a4c65;border-radius:7px;padding:8px} QPushButton:hover{background:#344a65} QPushButton:disabled{color:#677586} QListWidget{background:#1b2635;border:1px solid #33445a;border-radius:8px;padding:5px} QListWidget::item{padding:5px} QListWidget::item:selected{background:#3c657c} QLabel{padding:3px}')
    def button(self,layout,key,fn):
        b=QPushButton(self.tr(key));b.clicked.connect(fn);layout.addWidget(b);self.buttons[key]=b
    def setting(self,key,value):setattr(self.board,key,value);self.board.update()
    def change_lang(self,i):
        self.lang=i;self.config();self.build();self.refresh()
    def install_keys(self):
        for s in self.shortcuts:s.setEnabled(False);s.deleteLater()
        self.shortcuts=[]
        funcs={'back':lambda:self.step(-1),'next':lambda:self.step(1),'analyze':self.request_analysis,'best':self.best,'preview':self.show_preview}
        for k,fn in funcs.items():
            sc=QShortcut(QKeySequence(self.keys[k]),self);sc.setContext(Qt.ShortcutContext.WindowShortcut);sc.activated.connect(fn);self.shortcuts.append(sc)
    def binds(self):
        d=QDialog(self);d.setWindowTitle(self.tr('binds'));v=QVBoxLayout(d);v.addWidget(QLabel(self.tr('keys')));ed={}
        for k,val in self.keys.items():v.addWidget(QLabel(self.tr(k)));ed[k]=QKeySequenceEdit(QKeySequence(val));v.addWidget(ed[k])
        box=QDialogButtonBox(QDialogButtonBox.StandardButton.Ok|QDialogButtonBox.StandardButton.Cancel);box.accepted.connect(d.accept);box.rejected.connect(d.reject);v.addWidget(box)
        if d.exec():
            vals={k:e.keySequence().toString(QKeySequence.SequenceFormat.PortableText) for k,e in ed.items()};nonempty=[v for v in vals.values() if v]
            if len(set(nonempty))!=len(nonempty):self.error('Duplicate shortcuts');return
            self.keys=vals;self.config();self.install_keys()
    def error(self,err):self.status.setText(str(err));QMessageBox.warning(self,self.tr('title'),str(err))
    def autosave(self):
        try:self.session.save(LAST)
        except OSError as e:self.status.setText(str(e))
    def new(self):self.session=Session();self.reviews=[];self.refresh()
    def open(self):
        p,_=QFileDialog.getOpenFileName(self,self.tr('open'),'','PGN (*.pgn)');
        if p:self.load_file(Path(p))
    def last(self):
        if LAST.exists():self.load_file(LAST)
        else:self.status.setText(str(LAST))
    def load_file(self,p):
        try:self.session.load(p.read_text(encoding='utf-8-sig'));self.reviews=[];self.refresh()
        except (OSError,ValueError) as e:self.error(e)
    def save(self):
        p,_=QFileDialog.getSaveFileName(self,self.tr('save'),'match.pgn','PGN (*.pgn)')
        if p:
            try:self.session.save(Path(p));self.autosave();self.status.setText(p)
            except OSError as e:self.error(e)
    def fen(self):
        text,ok=QInputDialog.getText(self,self.tr('fen'),'FEN:')
        if ok:
            try:self.session.fen(text);self.reviews=[];self.refresh()
            except ValueError as e:self.error(e)
    def engine(self):
        p,_=QFileDialog.getOpenFileName(self,self.tr('engine'),self.engine_path)
        if p:self.engine_path=p;self.config();self.pending=None;self.status.setText(p)
    def drag(self,a,b):
        if self.previewing:return
        moves=[m for m in self.session.board().legal_moves if m.from_square==a and m.to_square==b]
        if not moves:return
        m=moves[0]
        if len(moves)>1:
            opts=[chess.piece_name(m.promotion) for m in moves];choice,ok=QInputDialog.getItem(self,self.tr('title'),'Promotion',opts,0,False)
            if not ok:return
            m=moves[opts.index(choice)]
        self.commit(m)
    def commit(self,m):
        if self.session.move(m):self.reviews=[];self.autosave();self.refresh()
    def step(self,delta):self.session.step(delta);self.refresh()
    def jump(self,i):
        if not self._loading_moves and 0<=i<len(self.session.timeline()):self.session.node=self.session.timeline()[i];self.refresh()
    def refresh(self):
        self.previewing=False;self.pending=None;self.result=None;self.result_fen=None;b=self.session.board();self.board.set_board(b);self.board.arrows=[];self.board.marks=[];self.board.update();self.eval.setText(f"{self.tr('turn')}: {self.tr('white' if b.turn else 'black')}  |  {self.tr('eval')}: —");self.continuation.setText('');self._loading_moves=True;self.moves.clear();nodes=self.session.timeline();self.moves.addItem(self.tr('position'))
        for n in nodes[1:]:self.moves.addItem(f'{n.parent.board().fullmove_number}{"." if n.parent.board().turn else "…"} {n.parent.board().san(n.move)}')
        self.moves.setCurrentRow(nodes.index(self.session.node));self._loading_moves=False;self.patterns=motifs(b);self.opportunities=potential_forks(b);self.tactics.clear()
        for t in self.patterns:self.tactics.addItem(f'{self.tr(t.kind)}: {chess.square_name(t.source)} → {", ".join(map(chess.square_name,t.targets))}')
        for m,t in self.opportunities:self.tactics.addItem(f'{self.tr("possible")}: {b.san(m)} → {", ".join(map(chess.square_name,t.targets))}')
        self.show_stats()
    def select_tactic(self):
        rows=self.tactics.selectedIndexes()
        if not rows:return
        i=rows[0].row();self.board.marks=[];self.board.arrows=[]
        if i<len(self.patterns):t=self.patterns[i];self.board.marks=[t.source,*t.targets];self.board.arrows=[(t.source,s,'#ffb457') for s in t.targets]
        else:m,t=self.opportunities[i-len(self.patterns)];self.board.marks=list(t.targets);self.board.arrows=[(m.from_square,m.to_square,'#ffb457')]
        self.board.update()
    def start(self,kind):
        if self.future is not None:return
        if not self.engine_path:self.pending=None;self.status.setText(self.tr('no_engine'));return
        b=self.session.board();fen=b.fen();path=self.engine_path;nodes=self.session.timeline();boards=[n.parent.board() for n in nodes[1:]];moves=[n.move for n in nodes[1:]];signature=self.session.export()
        def work():
            with chess.engine.SimpleEngine.popen_uci(path,timeout=10) as eng:
                return (kind,fen,signature,analyze(eng,b) if kind=='position' else review_game(eng,boards,moves))
        self.future=self.executor.submit(work);self.status.setText(self.tr('busy'))
    def request_analysis(self):self.start('position')
    def request_review(self):self.start('review')
    def poll(self):
        if self.future is None or not self.future.done():return
        f=self.future;self.future=None
        try:
            kind,fen,signature,result=f.result()
            if kind=='review':
                if signature==self.session.export():self.reviews=result;self.show_stats()
            elif fen==self.session.board().fen():
                self.result=result;self.result_fen=fen;self.show_result()
                pending=self.pending;self.pending=None
                if pending=='best' and result['pv']:self.commit(result['pv'][0])
                elif pending=='preview':self.show_preview()
            self.status.setText(self.tr('ready'))
        except Exception as e:self.error(e)
    def show_result(self):
        b=self.session.board();r=self.result;score=r['score'];pv=r['pv'];self.eval.setText(f"{self.tr('eval')}: {score.white() if score else self.tr('terminal')} · {self.tr('turn')}: {self.tr('white' if b.turn else 'black')}");self.board.arrows=[];caps=[];sans=[]
        for i,m in enumerate(pv[:2]):
            if m not in b.legal_moves:break
            if b.is_capture(m):caps.append(b.san(m))
            sans.append(b.san(m));self.board.arrows.append((m.from_square,m.to_square,'#44d49a' if i==0 else '#74a7ff'));b.push(m)
        self.continuation.setText(' → '.join(sans)+'\n'+self.tr('captures')+': '+(', '.join(caps) or self.tr('no_captures')));self.board.update()
    def show_preview(self):
        if not self.result or self.result_fen!=self.session.board().fen():self.pending='preview';self.request_analysis();return
        self.previewing=not self.previewing;b=self.session.board()
        if self.previewing:
            for m in self.result['pv'][:2]:
                if m in b.legal_moves:b.push(m)
        self.board.set_board(b)
        if self.previewing:self.board.arrows=[];self.board.marks=[]
        else:self.show_result()
        self.board.update()
    def best(self):
        if self.result and self.result_fen==self.session.board().fen() and self.result['pv']:self.commit(self.result['pv'][0])
        else:self.pending='best';self.request_analysis()
    def show_stats(self):
        c=self.side.currentIndex()==0;stage=('all','opening','middlegame','endgame')[self.stage.currentIndex()];entries=[x for x in self.reviews if x.color==c and (stage=='all' or x.phase==stage)];s=summarize(entries)
        if not s['count']:self.stats.setText(self.tr('no_stats'));return
        self.stats.setText('\n'.join(f'{self.tr(k)}: {s[k]}' for k in ('inaccuracy','mistake','blunder'))+f"\n{self.tr('acpl')}: {s['acpl']:.1f}\n{self.tr('accuracy')}: {s['accuracy']:.1f}%\n"+self.tr('approx'))
    def closeEvent(self,event):self.executor.shutdown(wait=False,cancel_futures=True);event.accept()

if __name__=='__main__':
    app=QApplication(sys.argv);app.setApplicationName('ChessHint Study');window=Window();window.show();sys.exit(app.exec())
