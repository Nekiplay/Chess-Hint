import os
os.environ.setdefault('QT_QPA_PLATFORM','offscreen')
import chess, chess.engine
from study import Session, motifs, potential_forks, classify, summarize, Review, review_game
from PySide6.QtWidgets import QApplication
from PySide6.QtCore import Qt, QPoint
from PySide6.QtTest import QTest
from app import Window

def test_pgn_round_trip(tmp_path):
    s=Session();s.load('[Result "1-0"]\n\n1. e4 e5 2. Nf3 1-0'); assert s.board().fen()==chess.Board().fen();s.step(3);assert s.board().piece_at(chess.F3).piece_type==chess.KNIGHT
    p=tmp_path/'last.pgn';s.save(p); t=Session();t.load(p.read_text());assert len(t.timeline())==4;assert t.game.headers['Result']=='1-0'
    s.step(-1);assert s.move(chess.Move.from_uci('f1c4'));assert 'Bc4' in s.export();assert 'Nf3' not in s.export();assert '[Result "*"]' in s.export()

def test_legal_and_fen():
    s=Session();assert not s.move(chess.Move.from_uci('e2e5'));assert s.move(chess.Move.from_uci('e2e4'));s.fen('4k3/8/8/8/8/8/4P3/4K3 w - - 0 1');assert s.board().is_valid()

def test_tactics():
    b=chess.Board('4k3/8/3q4/8/4N3/8/8/4K3 w - - 0 1');assert any(t.kind=='fork' and t.source==chess.E4 for t in motifs(b)) is False
    b=chess.Board('4k3/8/3q4/5r2/8/4N3/8/4K3 w - - 0 1');assert any(m.uci()=='e3c4' for m,t in potential_forks(b)) is False
    # Knight on f7 forks king h8 and rook d8.
    b=chess.Board('3r3k/5N2/8/8/8/8/8/4K3 b - - 0 1');assert any(t.kind=='fork' and t.source==chess.F7 and set(t.targets)=={chess.D8,chess.H8} for t in motifs(b))
    b=chess.Board('4k3/4n3/8/8/8/8/8/4R1K1 w - - 0 1');assert any(t.kind=='pin' and t.targets==(chess.E7,chess.E8) for t in motifs(b))
    b=chess.Board('3r3k/8/5N2/8/8/8/8/4K3 w - - 0 1');assert any(m.uci()=='f6h7' for m,t in potential_forks(b)) is False

def test_stats():
    entries=[Review(True,'opening','e4',0,classify(0)),Review(True,'opening','e5',100,classify(100)),Review(True,'endgame','Kf4',250,classify(250))];s=summarize(entries);assert s['mistake']==1 and s['blunder']==1 and round(s['acpl'],2)==116.67;assert 0<=s['accuracy']<=100

def test_drag_commits_only_on_release(tmp_path,monkeypatch):
    import app as gui
    monkeypatch.setattr(gui,'LAST',tmp_path/'last.pgn');monkeypatch.setattr(gui,'CONFIG',tmp_path/'settings.json')
    a=QApplication.instance() or QApplication([]);w=Window();w.show();a.processEvents();v=w.board
    for cam in ['2D','Front 3D','Side 3D','Diagonal 3D']:
        v.camera=cam
        for sq in chess.SQUARES:assert v.at(v.point(sq))==sq
    v.camera='2D';start=v.point(chess.E2).toPoint();end=v.point(chess.E4).toPoint();before=w.session.board().fen()
    QTest.mousePress(v,Qt.MouseButton.LeftButton,pos=start);QTest.mouseMove(v,end);assert w.session.board().fen()==before
    QTest.mouseRelease(v,Qt.MouseButton.LeftButton,pos=end);assert w.session.board().piece_at(chess.E4).piece_type==chess.PAWN;assert gui.LAST.exists();w.close()

def test_score_and_review_from_movers_pov():
    from study import analyze, cp
    class Engine:
        def analyse(self,b,limit,root_moves=None):
            value=20 if root_moves else 140
            return {'score':chess.engine.PovScore(chess.engine.Cp(value),b.turn),'pv':[next(iter(b.legal_moves))]}
    b=chess.Board();m=chess.Move.from_uci('e2e4');nw=b.copy();nw.push(m);mb=chess.Move.from_uci('e7e5');e=Engine()
    result=review_game(e,[b,nw],[m,mb]);assert [x.loss for x in result]==[120,120];assert [x.color for x in result]==[True,False];assert all(x.classification=='mistake' for x in result);assert analyze(e,b)['pv']
