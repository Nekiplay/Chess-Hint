"""Local-only chess study and completed-game review. No screen or input hooks."""
from __future__ import annotations
import io
from dataclasses import dataclass
from pathlib import Path
import chess
import chess.engine
import chess.pgn

VALUES = {chess.PAWN: 100, chess.KNIGHT: 320, chess.BISHOP: 330, chess.ROOK: 500, chess.QUEEN: 900, chess.KING: 20000}

class Session:
    def __init__(self):
        self.game = chess.pgn.Game()
        self.node = self.game
    def load(self, text: str):
        game = chess.pgn.read_game(io.StringIO(text))
        if game is None or game.errors:
            raise ValueError('Invalid PGN: ' + '; '.join(map(str, game.errors if game else [])))
        self.game, self.node = game, game
    def fen(self, fen: str):
        b = chess.Board(fen)
        if not b.is_valid(): raise ValueError('Invalid chess position')
        self.game = chess.pgn.Game(); self.game.setup(b); self.node = self.game
    def board(self): return self.node.board()
    def move(self, move):
        if move not in self.board().legal_moves: return False
        self.node = self.node.add_variation(move) if not self.node.has_variation(move) else self.node.variation(move)
        return True
    def timeline(self):
        # Follow the currently selected branch, then its first continuation.
        ancestors = []
        n = self.node
        while n.parent is not None:
            ancestors.append(n); n = n.parent
        nodes = [self.game] + list(reversed(ancestors))
        n = nodes[-1]
        while n.variations:
            n = n.variation(0); nodes.append(n)
        return nodes
    def step(self, offset):
        nodes = self.timeline(); i = nodes.index(self.node)
        self.node = nodes[max(0,min(i+offset,len(nodes)-1))]
    def export(self):
        # Export the selected branch as the main line, retaining the PGN's headers.
        game = chess.pgn.Game(); game.headers.update(self.game.headers)
        game.setup(self.game.board()); n = game
        for source in self.timeline()[1:]: n = n.add_variation(source.move)
        outcome = n.board().outcome()
        game.headers['Result'] = outcome.result() if outcome else (self.game.headers.get('Result', '*') if self.timeline()[-1] is self.game.end() else '*')
        return str(game) + '\n'
    def save(self, path: Path):
        path.parent.mkdir(parents=True,exist_ok=True)
        tmp = path.with_suffix(path.suffix+'.tmp'); tmp.write_text(self.export(),encoding='utf-8'); tmp.replace(path)

@dataclass(frozen=True)
class Tactic:
    kind: str
    source: int
    targets: tuple[int,...]

DIRECTIONS = [(1,0),(-1,0),(0,1),(0,-1),(1,1),(1,-1),(-1,1),(-1,-1)]
def motifs(board):
    out = []
    for sq, piece in board.piece_map().items():
        if board.is_pinned(piece.color,sq): continue  # geometric flags, not forced wins
        attacked = [s for s in board.attacks(sq) if (p:=board.piece_at(s)) and p.color != piece.color and (p.piece_type == chess.KING or VALUES[p.piece_type] > VALUES[piece.piece_type])]
        if len(attacked)>=2: out.append(Tactic('fork',sq,tuple(sorted(attacked))))
        if piece.piece_type not in (chess.BISHOP,chess.ROOK,chess.QUEEN): continue
        for dx,dy in DIRECTIONS:
            diag = dx != 0 and dy != 0
            if (piece.piece_type == chess.BISHOP and not diag) or (piece.piece_type == chess.ROOK and diag): continue
            hits=[]; x=chess.square_file(sq)+dx; y=chess.square_rank(sq)+dy
            while 0<=x<8 and 0<=y<8:
                s=chess.square(x,y); p=board.piece_at(s)
                if p:
                    if p.color==piece.color: break
                    hits.append((s,p))
                    if len(hits)==2: break
                x+=dx; y+=dy
            if len(hits)==2:
                (a,p),(b,q)=hits
                if q.piece_type==chess.KING: out.append(Tactic('pin',sq,(a,b)))
                elif p.piece_type==chess.KING: out.append(Tactic('skewer',sq,(a,b)))
                elif VALUES[q.piece_type]>VALUES[p.piece_type]: out.append(Tactic('relative_pin',sq,(a,b)))
                elif VALUES[p.piece_type]>VALUES[q.piece_type]: out.append(Tactic('skewer',sq,(a,b)))
    return out

def potential_forks(board):
    current={(t.source,t.targets) for t in motifs(board) if t.kind=='fork'}
    result=[]
    for move in board.legal_moves:
        after=board.copy(stack=False); after.push(move)
        for t in motifs(after):
            if t.kind=='fork' and t.source==move.to_square and (t.source,t.targets) not in current:
                result.append((move,t))
    return result

def phase(board):
    nonpawns=sum(VALUES[p.piece_type] for p in board.piece_map().values() if p.piece_type not in (chess.PAWN,chess.KING))
    if nonpawns<=2600: return 'endgame'
    return 'opening' if board.fullmove_number<=10 else 'middlegame'

def cp(score, color): return score.pov(color).score(mate_score=10000)

def classify(loss):
    if loss>=200: return 'blunder'
    if loss>=100: return 'mistake'
    if loss>=50: return 'inaccuracy'
    return 'ok'

@dataclass
class Review:
    color: bool
    phase: str
    san: str
    loss: int
    classification: str

def summarize(entries):
    losses=[x.loss for x in entries]
    return {'inaccuracy':sum(x.classification=='inaccuracy' for x in entries),'mistake':sum(x.classification=='mistake' for x in entries),'blunder':sum(x.classification=='blunder' for x in entries),'acpl':sum(losses)/len(losses) if losses else None,'accuracy':sum(max(0.,100.*(1.-min(l,300)/300.)) for l in losses)/len(losses) if losses else None,'count':len(entries)}

def analyze(engine, board, seconds=.15):
    if board.is_game_over(): return {'score':None,'pv':[]}
    info=engine.analyse(board,chess.engine.Limit(time=seconds))
    pv=list(info.get('pv',[]))
    if len(pv)==1 and pv[0] in board.legal_moves:
        after=board.copy();after.push(pv[0])
        if not after.is_game_over():
            reply=engine.analyse(after,chess.engine.Limit(time=seconds)).get('pv',[])
            if reply and reply[0] in after.legal_moves:pv.append(reply[0])
    return {'score':info.get('score'),'pv':pv}

def review_game(engine, boards, moves, seconds=.15):
    entries=[]
    for board, move in zip(boards,moves):
        best=engine.analyse(board,chess.engine.Limit(time=seconds))['score']
        played=engine.analyse(board,chess.engine.Limit(time=seconds),root_moves=[move])['score']
        loss=max(0,cp(best,board.turn)-cp(played,board.turn))
        entries.append(Review(board.turn,phase(board),board.san(move),loss,classify(loss)))
    return entries
