import { Chess, SQUARES } from "./chess.js";
const $ = (id) => document.getElementById(id);
let opponent = "",
  pending = false;
let en = localStorage.lang === "en",
  flip = false,
  index = 0,
  selected = "",
  generation = 0,
  game = new Chess(),
  rows = [],
  result;
const tr = (a, b) => (en ? b : a);
const bindings = JSON.parse(localStorage.keys || "null") || {
  auto: "Space",
  prev: "ArrowLeft",
  next: "ArrowRight",
  flip: "KeyF",
  load: "Ctrl+KeyL",
};
const key = (e) =>
  [
    e.ctrlKey ? "Ctrl" : "",
    e.shiftKey ? "Shift" : "",
    e.altKey ? "Alt" : "",
    e.code,
  ]
    .filter(Boolean)
    .join("+");
function labels() {
  const names = {
    importGame: tr("Открыть файл PGN или TSV", "Open PGN or TSV file"),
    firstMove: tr("В начало", "Start"),
    lastMove: tr("В конец", "End"),
    boardTab: tr("Доска", "Board"),
    archive: tr("История партий", "Game history"),
    snapshot: tr("Сохранить", "Save"),
    libraryTitle: tr("Сохранённые партии", "Saved games"),
    overlayLabel: tr("Подсказки в оверлее", "Overlay hints"),
    new: tr("Новая партия", "New game"),
    replay: tr("Партия Studio", "Studio replay"),
    load: tr("С экрана", "Screen game"),
    auto: tr("Сыграть лучший ход", "Play best move"),
    branch: tr("Проверить вариант", "Explore line"),
    moves: tr("Запись ходов", "Moves"),
    stats: tr("Статистика", "Statistics"),
    dpiLabel: tr("DPI мыши", "Mouse DPI"),
    mouseLabel: tr("Способ хода", "Move input"),
    mouseClicks: tr("Два клика", "Two clicks"),
    mouseDrag: tr("Перетаскивание", "Drag and drop"),
    premoveLabel: tr("Премув при взятии нашей пешки", "Premove pawn recaptures"),
    ratingLabel: tr("Рейтинг для таймера (10+0)", "Timer rating (10+0)"),
    settings: tr("Настройки", "Settings"),
    shortcuts: tr("Клавиши тренажёра", "Trainer shortcuts"),
    gear: tr("⚙ Настройки", "⚙ Settings"),
    bot: tr("Со Stockfish", "Play Stockfish"),
    begin: tr("Начать партию с ботом", "Start bot game"),
    choose: tr("Ваш цвет", "Play as"),
    theme: tr("Тема доски", "Board theme"),
    show: tr("Подсказки на доске", "Show hints"),
    learnLabel: tr("Режим обучения", "Learning mode"),
    learnOff: tr("Лучшие ходы", "Best moves"),
    learnHelp: tr(
      "В тренировке оверлей ищет решение за минимум ходов белых.",
      "In training, the overlay minimizes the number of White’s moves.",
    ),
    learnCapture: tr("Взятие", "Capture"),
    learnDefense: tr("Защита", "Defense"),
    learnBattle: tr("Сражение", "Battle"),
    learnCheck: tr("Шах", "Check"),
    learnOutOfCheck: tr("Выход из шаха", "Out of check"),
    learnMate: tr("Мат", "Mate"),
    learnSetup: tr("Расстановка фигур", "Piece placement"),
    learnCastling: tr("Рокировка", "Castling"),
    learnEnPassant: tr("Взятие на проходе", "En passant"),
    learnStalemate: tr("Пат", "Stalemate"),
    learnValue: tr("Ценность фигур", "Piece value"),
    learnCheckTwo: tr("Шах в два хода", "Check in two"),
    tip: tr(
      "Нажмите поле и введите сочетание клавиш. Изменения сохраняются автоматически.",
      "Select a field and press a shortcut. Preferences are saved automatically.",
    ),
    tactics: tr("Тактика и продолжение", "Tactics and continuation"),
    legend: tr(
      "1 — лучший ход, 2–4 — альтернативы, синий — ответ, оранжевый — вилка, фиолетовый — связка, красный — взятие.",
      "1 best move · 2–4 alternatives · blue reply · orange fork · violet pin · red capture",
    ),
    flag: en ? "🇷🇺 RU" : "🇬🇧 EN",
  };
  for (const [id, v] of Object.entries(names)) $(id).textContent = v;
  $("keys").replaceChildren();
  for (const id in bindings) {
    const line = document.createElement("label"),
      input = document.createElement("input");
    line.className = "split";
    line.textContent = names[id] || $(id).textContent;
    input.value = bindings[id];
    input.readOnly = true;
    input.onkeydown = (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (
        /^(Control|Shift|Alt)/.test(e.code) ||
        Object.values(bindings).includes(key(e))
      )
        return;
      bindings[id] = input.value = key(e);
      localStorage.keys = JSON.stringify(bindings);
    };
    line.append(input);
    $("keys").append(line);
  }
}
const initialFen = new Chess().fen();
function finishLabel(board) {
  if (board.isCheckmate())
    return board.turn() === "w" ? tr("Мат · 0–1", "Checkmate · 0–1") : tr("Мат · 1–0", "Checkmate · 1–0");
  if (board.isDraw()) return tr("Ничья · ½–½", "Draw · ½–½");
  return board.isCheck() ? tr("Шах", "Check") : tr("Последняя позиция", "Last position");
}
function previewBoard(position) {
  const mini = document.createElement("span");
  mini.className = "miniBoard";
  mini.setAttribute("aria-label", tr("Последняя позиция", "Last position"));
  for (const [i, square] of SQUARES.entries()) {
    const cell = document.createElement("span");
    if (((i >> 3) + i) % 2) cell.className = "dark";
    const piece = position.get(square);
    if (piece) {
      cell.textContent = "♟♞♝♜♛♚"["pnbrqk".indexOf(piece.type)];
      if (piece.color === "w") cell.classList.add("white");
      if (piece.type === "k" && piece.color === position.turn() && position.isCheck())
        cell.classList.add("check");
    }
    mini.append(cell);
  }
  return mini;
}
function archiveCard(item) {
  const card = document.createElement("article");
  const button = document.createElement("button");
  const info = document.createElement("span");
  const title = document.createElement("strong");
  title.textContent = item.source;
  if (item.position) {
    card.append(previewBoard(item.position));
    title.textContent += " · " + finishLabel(item.position);
  }
  const time = document.createElement("small");
  time.textContent = new Date(item.time).toLocaleString();
  const length = document.createElement("span");
  length.textContent = tr("Полуходов", "Plies") + " · " + item.count;
  if (item.fragment) length.textContent += tr(" · Фрагмент", " · Partial");
  const moves = document.createElement("small");
  moves.textContent = item.moves;
  info.append(title, time, length, moves);
  button.textContent = tr("Выбрать", "Select");
  button.className = "primary";
  button.onclick = async () => {
    showHistory(false);
    try { await item.open(); } catch { loadError(); }
  };
  card.append(info, button);
  return card;
}
let gameId;
const archiveKey = "chesshint.game.";
function saveGame(snapshot = false) {
  gameId ||= crypto.randomUUID();
  const saved = JSON.stringify({
    id: gameId, time: Date.now(), index, snapshot,
    start: rows[0].fen, finalFen: rows.at(-1).fen, san: rows.slice(1).map((r) => r.san),
    opponent, flip,
  });
  try {
    localStorage.setItem(archiveKey + gameId, saved);
    localStorage.match = saved;
    $("archiveStatus").textContent = snapshot ? tr("Позиция сохранена", "Position saved") : "";
  } catch {
    $("archiveStatus").textContent = tr("Не удалось сохранить партию. Скачайте PGN.", "Save failed. Download the PGN.");
  }
}
function restoreGame(saved, resume = false) {
  // Validate the entire line before replacing the current game.
  const next = new Chess(saved.start);
  const history = [{ fen: next.fen() }];
  for (const move of saved.san) {
    const m = next.move(move);
    history.push({ fen: next.fen(), san: m.san, color: m.color });
  }
  rows = history;
  gameId = resume && !saved.snapshot ? saved.id : null;
  opponent = resume ? saved.opponent || "" : "";
  flip = !!saved.flip;
  go(saved.index ?? rows.length - 1);
}
function openRecording(raw) {
  const [start, ...moves] = raw.trim().split(/\r?\n/);
  if (!start.startsWith("start\t")) throw Error();
  restoreGame({ start: start.split("\t")[1], san: moves.map(row => apply(row.split("\t")[0])) });
  $("archiveStatus").textContent = "";
}
async function loadScreen(route) {
  openRecording(await (await fetch(route)).text());
}
async function screenGames() {
  const data = await (await fetch("recordings")).text();
  const items = data.split("\n").filter(Boolean).map(row => {
    const [id, time, count, , partial, fen, moves] = row.split("\t");
    const position = fen ? new Chess(fen) : null;
    return { time: Number(time) / 1e6, position, moves, count,
      source: tr("С экрана", "Screen game"), fragment: partial === "1",
      open: () => loadScreen(id === "last" ? "last" : "game?" + id) };
  }).sort((a,b) => b.time - a.time);
  const recent = $("recent");
  recent.hidden = !items.length;
  if (items.length) {
    const latest = items[0];
    recent.textContent = [latest.source, latest.position && finishLabel(latest.position),
      latest.fragment && tr("Фрагмент", "Partial"), latest.moves].filter(Boolean).join(" · ");
    recent.onclick = () => items[0].open().catch(loadError);
  }
  return items;
}
$("importGame").onclick = () => $("gameFile").click();
$("gameFile").onchange = async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  e.target.value = "";
  showHistory(false);
  try {
    const raw = await file.text();
    if (raw.trim().startsWith("start\t")) openRecording(raw);
    else {
      const parsed = new Chess();
      parsed.loadPgn(raw);
      const moves = parsed.history({ verbose: true });
      if (!moves.length) throw Error();
      restoreGame({ start: moves[0].before, san: moves.map(m => m.san) });
    }
    saveGame(true);
    gameId = null;
  } catch { loadError(); }
};
function loadError() {
  $("archiveStatus").textContent = tr("Запись недоступна или повреждена", "Recording unavailable or invalid");
}
$("archive").onclick = async () => {
  const list = $("games");
  list.replaceChildren();
  showHistory(true);
  const items = [];
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith(archiveKey)) continue;
    try {
      const saved = JSON.parse(localStorage.getItem(key));
      const moves = saved.san.slice(0, 6).join(" ");
      const marker = saved.snapshot ? "★ " + saved.index + "/" : "";
      const position = new Chess(saved.finalFen || saved.start);
      if (!saved.finalFen) for (const move of saved.san) position.move(move);
      items.push({ time: saved.time, source: saved.snapshot ? "Studio · " + marker + saved.san.length : "Studio",
        moves, position, count: saved.san.length, fragment: saved.start !== initialFen,
        open: () => restoreGame(saved) });
    } catch { loadError(); }
  }
  try {
    items.push(...await screenGames());
  } catch { loadError(); }
  list.replaceChildren();
  if (!items.length) list.textContent = tr("Здесь появятся сыгранные партии", "Played games will appear here");
  for (const item of items.sort((a, b) => b.time - a.time)) {
    list.append(archiveCard(item));
  }
};
function showHistory(open) {
  $("library").hidden = !open;
  $("analysis").hidden = open;
  document.querySelector("header nav").hidden = open;
  $("archive").setAttribute("aria-pressed", String(open));
  $("boardTab").setAttribute("aria-pressed", String(!open));
  window.scrollTo(0, 0);
}
$("boardTab").onclick = () => showHistory(false);
$("snapshot").onclick = () => {
  const active = gameId;
  gameId = null;
  saveGame(true);
  gameId = active;
};
function reset(fen) {
  gameId = null;
  selected = "";
  game = new Chess(fen);
  rows = [{ fen: game.fen() }];
  index = 0;
}
function append(move) {
  const m = game.move(move);
  if (index < rows.length - 1) gameId = null;
  rows.length = index + 1;
  rows.push({ fen: game.fen(), san: m.san, color: m.color });
  index++;
  saveGame();
}
function apply(uci) {
  return {
    from: uci.slice(0, 2),
    to: uci.slice(2, 4),
    promotion: uci[4] || "q",
  };
}
function go(i) {
  index = Math.min(rows.length - 1, Math.max(i, 0));
  game = new Chess(rows[0].fen);
  for (let k = 1; k <= index; k++) game.move(rows[k].san);
  selected = "";
  draw();
}
function attacks(g, sq) {
  const p = g.get(sq);
  if (!p) return [];
  return SQUARES.filter(
    (s) =>
      g.get(s) &&
      g.get(s).color !== p.color &&
      g.attackers(s, p.color).includes(sq),
  );
}
function pinned(g, s) {
  const p = g.get(s);
  if (!p || p.type === "k" || g.inCheck() || p.color !== g.turn()) return false;
  g.remove(s);
  const pin = g.inCheck();
  g.put(p, s);
  return pin;
}
const book = new Map();
function opening() {
  let name = "";
  for (let k = index; k >= 0 && !name; k--)
    name = book.get(rows[k].fen.split(" ")[0]);
  $("opening").textContent = name || "";
}
const gradeTip = document.createElement("div");
gradeTip.id = "gradeTip";
gradeTip.hidden = true;
document.body.append(gradeTip);
let pointer;
function warningArrows(matches) {
  const layer = $("warningArrows");
  if (!layer) return;
  const paths = new Map();
  for (const { move, level } of matches) {
    const from = move.slice(0, 2);
    if (level && (!paths.has(from) || move.endsWith("q")))
      paths.set(from, { to: move.slice(2, 4), level });
  }
  const key = JSON.stringify([...paths]);
  if (layer.dataset.paths === key) return;
  layer.dataset.paths = key;
  $("normalArrows").style.display = paths.size ? "none" : "";
  const squares = flip ? [...SQUARES].reverse() : SQUARES;
  let html = "";
  for (const [from, { to, level }] of paths) {
    const i = squares.indexOf(from), j = squares.indexOf(to);
    const dx = (j % 8) - (i % 8), dy = (j >> 3) - (i >> 3);
    const angle = Math.atan2(dy, dx) * 180 / Math.PI;
    const best = result.move;
    const k = squares.indexOf(best.slice(2, 4));
    const bx = (k % 8) - (i % 8), by = (k >> 3) - (i >> 3);
    const shift = best.startsWith(from) && dx * by === dy * bx && dx * bx + dy * by > 0 ? .2 : 0;
    const end = Math.hypot(dx, dy) - (game.get(to) ? .37 : .18);
    const path = `M.36 0 H${end} m-.15 -.11 L${end} 0 l-.15 .11`;
    html += `<g class="grade${level}" transform="translate(${i % 8 + .5} ${(i >> 3) + .5}) rotate(${angle}) translate(0 ${shift})">
      <path d="${path}" stroke="#241d19" stroke-width=".15"/>
      <path d="${path}" stroke="currentColor" stroke-width=".10"/></g>`;
  }
  layer.innerHTML = html;
}
function showGrades() {
  gradeTip.hidden = true;
  if (!pointer || !$("guides").checked || !result?.grades) return warningArrows([]);
  const { x, y } = pointer;
  const square = document.elementFromPoint(x, y)?.dataset.square;
  if (!square) return warningArrows([]);
  const labels = en
    ? ["Good move", "Inaccuracy", "Mistake", "Blunder"]
    : ["Хороший ход", "Неточность", "Ошибка", "Зевок"];
  const matches = result.grades.filter(({ move }) =>
    move.slice(2, 4) === square && (!selected || move.startsWith(selected))
  );
  warningArrows(matches);
  if (!matches.length) return;
  gradeTip.replaceChildren();
  for (const { move, level, loss } of matches) {
    const row = document.createElement("div");
    row.className = "grade" + level;
    row.textContent = move + " · " + labels[level] + (level ? " −" + loss + tr(" сп", " cp") : "");
    gradeTip.append(row);
  }
  gradeTip.hidden = false;
  gradeTip.style.left = Math.max(4, Math.min(x - gradeTip.offsetWidth / 2,
    innerWidth - gradeTip.offsetWidth - 4)) + "px";
  gradeTip.style.top = Math.max(4, y - gradeTip.offsetHeight - 14) + "px";
}
$("board").addEventListener("pointermove", (e) => {
  pointer = { x: e.clientX, y: e.clientY };
  showGrades();
});
function hideGrades() {
  warningArrows([]);
  pointer = null;
  gradeTip.hidden = true;
}
$("board").addEventListener("pointerleave", hideGrades);
window.addEventListener("scroll", showGrades);
window.addEventListener("blur", hideGrades);
function markGrades() {
  if ($("guides").checked && result?.grades) {
    for (const { move, level, marker, loss } of result.grades) {
      if (!marker) continue;
      const cell = $("board").querySelector('[data-square="' + move.slice(2, 4) + '"]');
      let group = cell.querySelector(".gradeGroup");
      if (!group) {
        group = document.createElement("span");
        group.className = "gradeGroup" + (game.get(move.slice(2, 4)) ? " occupied" : "");
        cell.append(group);
      }
      const badge = document.createElement("span");
      badge.className = "gradeMark grade" + level;
      badge.textContent = ["", "?!", "?", "??"][level];
      const value = document.createElement("span");
      value.className = "gradeLoss";
      value.textContent = "−" + loss;
      badge.append(value);
      group.append(badge);
    }
  }
  showGrades();
}
async function loadGrades(id, fen) {
  const data = await (await fetch("grades?" + fen.replaceAll(" ", "_"))).text();
  if (id !== generation || !data || data === "error") return;
  result.grades = data.split("\n").map((line) => {
    const [move, level, marker, loss] = line.split(" ");
    return { move, level: Number(level), marker: marker === "1", loss: Number(loss) };
  });
  markGrades();
}
function board() {
  opening();
  const possible = new Set();
  $("forks").replaceChildren();
  if ($("guides").checked) {
    const g = new Chess(game.fen());
    for (const move of g.moves({ verbose: true })) {
      g.move(move.san);
      const targets = attacks(g, move.to);
      g.undo();
      if (targets.length < 2) continue;
      possible.add(move.to);
      const btn = document.createElement("button");
      btn.textContent =
        tr("Вилка? ", "Fork? ") + move.san + " → " + targets.join(", ");
      btn.onmouseenter = () => {
        for (const t of targets)
          document
            .querySelector('[data-square="' + t + '"]')
            .classList.add("victim");
      };
      btn.onmouseleave = () => {
        for (const el of document.querySelectorAll(".victim"))
          el.classList.remove("victim");
      };
      $("forks").append(btn);
    }
  }
  const squares = flip ? [...SQUARES].reverse() : SQUARES;
  const options = selected
    ? game.moves({ square: selected, verbose: true })
    : [];
  let bestArrow = "", bestBadge = "";
  let arrows = "",
    badges = "",
    text = [],
    html = "",
    holes = "";
  for (const [i, s] of squares.entries())
    if (game.get(s))
      holes +=
        '<circle cx="' +
        ((i % 8) + 0.5) +
        '" cy="' +
        ((i >> 3) + 0.5) +
        '" r=".36" fill="black"/>';
  function arrow(a, b, c, rank = 0, best) {
    const i = squares.indexOf(a),
      j = squares.indexOf(b);
    const x = (i % 8) + 0.5,
      y = (i >> 3) + 0.5,
      dx = (j % 8) - (i % 8),
      dy = (j >> 3) - (i >> 3),
      length = Math.hypot(dx, dy);
    if (!length) return;
    let shift = 0;
    if (best?.from === a) {
      const k = squares.indexOf(best.to);
      const bx = (k % 8) - (i % 8), by = (k >> 3) - (i >> 3);
      if (dx * by === dy * bx && dx * bx + dy * by > 0) shift = .18;
    }
    const l = length - (game.get(b) ? 0.37 : 0.15);
    if (rank) {
      const along = .36 + (l - .36) * .62;
      const offset = shift || (l < .85 ? .26 : 0);
      const bx = x + (dx * along - dy * offset) / length;
      const by = y + (dy * along + dx * offset) / length;
      const badge = `<g transform="translate(${bx} ${by})"><circle r=".155" fill="${c}" stroke="white" stroke-width=".02"/><text text-anchor="middle" y=".075" style="font: bold .215px sans-serif;fill:white">${rank}</text></g>`;
      if (rank === 1) bestBadge = badge;
      else badges += badge;
    }
    const main = rank === 1;
    const head = main ? " 0 l-.22 -.17 v.34Z" : " 0 l-.17 -.11 v.22Z";
    const angle = (Math.atan2(dy, dx) * 180) / Math.PI;
    const path = `<g transform="translate(${x} ${y}) rotate(${angle}) translate(0 ${shift})">
      <path d="M.36 0 H${l - .1}" stroke="${c}" stroke-width="${main ? ".16" : ".08"}"/>
      <path d="M${l}${head}" fill="${c}"/></g>`;
    if (main) bestArrow = path;
    else arrows += path;
  }
  for (const [i, s] of squares.entries()) {
    const p = game.get(s),
      m = options.find((m) => m.to === s);
    let cls = ((i % 2) + (i >> 3)) % 2 ? "d " : "";
    if (p) {
      if (p.color === "w") cls += "w ";
      if ($("guides").checked && pinned(game, s)) {
        cls += "pin ";
        text.push(tr("Связка ", "Pin ") + s);
      }
      const victims = attacks(game, s);
      if (victims.length >= 2) {
        for (const v of victims) arrow(s, v, "#e38915");
        text.push(tr("Вилка ", "Fork ") + s + " → " + victims.join(", "));
      }
    }
    if (possible.has(s)) cls += "possible ";
    if (selected === s) cls += "sel ";
    if (m) cls += m.isCapture() ? "hit" : "dot";
    const coord = (i % 8 === 0 ? s[1] : "") + (i >= 56 ? s[0] : "");
    html +=
      '<div data-label="' +
      coord +
      '" data-square="' +
      s +
      '" class="' +
      cls +
      '">' +
      (p ? "♟♞♝♜♛♚"["pnbrqk".indexOf(p.type)] : "") +
      "</div>";
  }
  let line = "";
  if (result?.move && result.move !== "-") {
    const g = new Chess(game.fen()),
      m = g.move(apply(result.move));
    const variants = (result.alternatives || []).map((uci) =>
      new Chess(game.fen()).move(apply(uci)),
    );
    for (let i = variants.length - 1; i >= 0; i--) {
      const v = variants[i];
      arrow(v.from, v.to, "#38606b", i + 2, m);
    }
    arrow(m.from, m.to, "#078448", 1);
    line = "1. " + m.san;
    const targets = attacks(g, m.to);
    if (targets.length) {
      text.push(
        (targets.length > 1
          ? tr("Возможная вилка ", "Possible fork ")
          : tr("Атака ", "Attack ")) +
          m.to +
          " → " +
          targets.join(", "),
      );
      for (const v of targets) arrow(m.to, v, "#e38915");
    }
    if (m.captured) text.push(tr("Взятие ", "Capture ") + m.to);
    if (result.reply !== "-") {
      const r = g.move(apply(result.reply));
      arrow(r.from, r.to, "#285cd2");
      line += " → " + r.san;
    }
    variants.forEach((v, i) => { line += ` · ${i + 2}. ${v.san}`; });
  }
  $("board").innerHTML =
    html +
    '<svg viewBox="0 0 8 8">' +
    '<defs><mask id="cut"><rect width="8" height="8" fill="white"/>' +
    holes +
    '</mask></defs><g id="normalArrows"><g mask="url(#cut)">' +
    ($("guides").checked ? arrows : "") +
    "</g>" + ($("guides").checked ? badges : "") +
    '</g><g id="warningArrows" mask="url(#cut)" fill="none" stroke-linecap="round" stroke-linejoin="round"></g>' +
    ($("guides").checked ? `<g id="bestArrow"><g mask="url(#cut)">${bestArrow}</g>${bestBadge}</g>` : "") +
    "</svg>";
  markGrades();
  $("pv").textContent = line;
  $("patterns").textContent = text.join(" · ") || "—";
}
function stats() {
  const phases = [[], [], []],
    losses = [];
  for (let i = 1; i < rows.length; i++) {
    const r = rows[i],
      prev = rows[i - 1];
    if (r.color !== $("side").value || !Number.isFinite(r.cp + prev.cp))
      continue;
    const loss = Math.max(0, Math.min(1000, prev.cp + r.cp));
    const pieces = prev.fen.split(" ")[0].replace(/[^qrbn]/gi, "").length;
    phases[pieces <= 4 ? 2 : Number(prev.fen.split(" ")[5]) <= 10 ? 0 : 1].push(
      loss,
    );
    losses.push(loss);
  }
  const avg = (a) =>
    a.length ? Math.round(a.reduce((x, y) => x + y, 0) / a.length) : "—";
  const accuracy = (a) =>
    a.length ? avg(a.map((v) => 100 * Math.exp(-v / 160))) + "%" : "—";
  const names = en
    ? [
        "Inaccuracies",
        "Mistakes",
        "Blunders",
        "Average centipawn loss",
        "Accuracy ≈",
        "Opening",
        "Middlegame",
        "Endgame",
      ]
    : [
        "Неточности",
        "Ошибки",
        "Зевки",
        "Средняя потеря сантипешек",
        "Точность ≈",
        "Дебют",
        "Миттельшпиль",
        "Эндшпиль",
      ];
  const values = [
    ...[
      [50, 100],
      [100, 200],
      [200, Infinity],
    ].map(([a, b]) => losses.filter((x) => x >= a && x < b).length),
    avg(losses),
    accuracy(losses),
    ...phases.map(accuracy),
  ];
  $("numbers").innerHTML = names
    .map((name, i) => {
      const grade = i < 3 ? " grade" + (i + 1) : "";
      return `<div class="split${grade}">${name}<b>${values[i]}</b></div>`;
    })
    .join("");
}
async function evaluate(r) {
  if (r.eval) return r.eval;
  const raw = await (await fetch("eval?" + r.fen.replaceAll(" ", "_"))).text();
  const [cp, move, reply, ...alternatives] = raw.trim().split(/\s+/);
  if (!move) throw Error(raw);
  r.cp = Number(cp);
  return (r.eval = { cp: r.cp, move, reply, alternatives });
}
function movePrefix(fen, i) {
  const [, turn, , , , number] = fen.split(" ");
  return turn === "w" ? number + ". " : i === 1 ? number + "… " : "";
}
async function draw() {
  const id = ++generation;
  pending =
    opponent === game.turn() && !game.isGameOver() && index === rows.length - 1;
  result = null;
  board();
  stats();
  $("auto").disabled = true;
  $("branch").disabled = true;
  $("status").textContent = game.isGameOver()
    ? game.isCheckmate()
      ? tr("Мат", "Checkmate")
      : tr("Ничья", "Draw")
    : game.turn() === "w"
      ? tr("Ход белых", "White to move")
      : tr("Ход чёрных", "Black to move");
  if (game.isCheck() || game.isGameOver()) $("status").textContent = finishLabel(game);
  $("firstMove").disabled = index === 0;
  $("lastMove").disabled = index === rows.length - 1;
  $("progress").textContent = (rows[0].fen === initialFen ? "" : tr("Фрагмент · ", "Partial · ")) +
    index + " / " + (rows.length - 1);
  $("list").innerHTML = rows
    .map(
      (r, i) =>
        '<button data-index="' +
        i +
        '" class="' +
        (i === index ? "active" : "") +
        '">' +
        (i ? movePrefix(rows[i - 1].fen, i) + r.san : "▶") +
        "</button>",
    )
    .join("");
  $("list").querySelector(".active").scrollIntoView({ block: "nearest" });
  $("score").textContent = "…";
  try {
    const e = await evaluate(rows[index]);
    if (generation !== id) return;
    if (pending && e.move !== "-") {
      $("status").textContent = tr(
        "Stockfish думает…",
        "Stockfish is thinking…",
      );
      await new Promise((resolve) => setTimeout(resolve, 300));
      if (id !== generation) return;
      append(apply(e.move));
      go(index);
      return;
    }
    result = e;
    board();
    if (e.move !== "-" && !e.grades)
      loadGrades(id, game.fen()).catch(() => { /* Keep the main analysis usable. */ });
    if (opponent)
      $("status").textContent +=
        " · Stockfish " + (opponent === "w" ? "♔" : "♚");
    const cp = e.cp * (game.turn() === "w" ? 1 : -1);
    $("score").textContent = Number.isFinite(cp) ? (cp / 100).toFixed(2) : "—";
    $("fill").style.width = 100 / (1 + Math.exp(-cp / 240)) + "%";
    $("auto").disabled = $("branch").disabled = e.move === "-";
    for (const r of rows) {
      if (id !== generation) return;
      await evaluate(r);
      stats();
    }
  } catch {
    $("score").textContent = tr("Ошибка анализа", "Analysis failed");
  }
}
$("board").onclick = (e) => {
  if (pending || game.isGameOver()) return;
  const s = e.target.dataset.square;
  if (!s) return;
  if (
    selected &&
    game.moves({ square: selected, verbose: true }).some((m) => m.to === s)
  ) {
    append({ from: selected, to: s, promotion: "q" });
    selected = "";
    draw();
  } else {
    selected = selected === s ? "" : s;
    board();
  }
};
$("auto").onclick = () => {
  append(apply(result.move));
  go(index);
};
$("branch").onclick = () => {
  const r = result;
  append(apply(r.move));
  if (r.reply !== "-") append(apply(r.reply));
  go(index);
};
$("firstMove").onclick = () => go(0);
$("lastMove").onclick = () => go(rows.length - 1);
$("prev").onclick = () => go(index - 1);
$("next").onclick = () => go(index + 1);
$("list").onclick = (e) => {
  if (e.target.dataset.index) go(+e.target.dataset.index);
};
$("flip").onclick = () => {
  flip = !flip;
  board();
};
$("side").onchange = stats;
$("flag").onclick = () => {
  en = !en;
  localStorage.lang = en ? "en" : "ru";
  screenGames().catch(loadError);
  labels();
  draw();
};
$("new").onclick = () => {
  opponent = "";
  flip = false;
  reset();
  go(0);
};
$("close").onclick = () => $("prefs").close();
$("player").value = localStorage.player || "w";
$("player").onchange = () => (localStorage.player = $("player").value);
$("guides").checked = localStorage.guides !== "off";
$("guides").onchange = () => {
  localStorage.guides = $("guides").checked ? "on" : "off";
  board();
};
const mouseMode = $("mouseMode"), premove = $("premove");
const mouseDpi = $("mouseDpi");
let savedMouse = "click,0,800";
let savingMouse = false;
async function syncMouse(save = false) {
  if (savingMouse || (save && !mouseDpi.reportValidity())) return;
  savingMouse = mouseDpi.disabled = mouseMode.disabled = premove.disabled = true;
  $("mouseStatus").textContent = "";
  const value = mouseMode.value + "," + Number(premove.checked) + "," + mouseDpi.valueAsNumber;
  try {
    const response = save
      ? await fetch("mouse?" + value, { method: "POST" })
      : await fetch("mouse", { cache: "no-store" });
    const result = (await response.text()).trim();
    if (!response.ok || (save ? result !== "ok" : !/^(click|drag),[01],[0-9]+$/.test(result))) throw new Error();
    savedMouse = save ? value : result;
  } catch {
    $("mouseStatus").textContent = tr("Ошибка настроек мыши", "Mouse settings error");
  } finally {
    mouseMode.value = savedMouse.split(",")[0];
    premove.checked = savedMouse.split(",")[1] === "1";
    mouseDpi.value = savedMouse.split(",")[2];
    savingMouse = mouseDpi.disabled = mouseMode.disabled = premove.disabled = false;
  }
}
mouseDpi.onchange = mouseMode.onchange = premove.onchange = () => syncMouse(true);
const rating = $("rating");
let savedRating = 1500;
async function syncRating(save = false) {
  if (save && !rating.reportValidity()) return;
  rating.disabled = true;
  $("ratingStatus").textContent = "";
  try {
    const response = save
      ? await fetch("rating?" + rating.valueAsNumber, { method: "POST" })
      : await fetch("rating", { cache: "no-store" });
    const result = (await response.text()).trim();
    if (!response.ok || (save && result !== "ok")) throw new Error();
    savedRating = save ? rating.valueAsNumber : Number(result);
  } catch {
    $("ratingStatus").textContent = tr("Ошибка обновления рейтинга", "Could not update rating");
  } finally {
    rating.value = savedRating;
    rating.disabled = false;
  }
}
rating.onchange = () => syncRating(true);
const learnMode = $("learnMode");
let savedMode = "off";
let savingMode = false;
async function syncMode(save = false) {
  if (savingMode) return;
  savingMode = true;
  learnMode.disabled = true;
  try {
    const response = save
      ? await fetch("learn?" + learnMode.value, { method: "POST" })
      : await fetch("learn", { cache: "no-store" });
    const text = (await response.text()).trim();
    if (!response.ok || (save && text !== "ok")) throw new Error();
    const mode = save ? learnMode.value : text;
    if (![...learnMode.options].some((o) => o.value === mode)) throw new Error();
    savedMode = mode;
    labels();
  } catch {
    $("learnHelp").textContent = tr(
      "Не удалось обновить режим обучения. Откройте настройки снова.",
      "Could not update learning mode. Reopen settings to retry.",
    );
  } finally {
    learnMode.value = savedMode;
    learnMode.disabled = false;
    savingMode = false;
  }
}
learnMode.onchange = () => syncMode(true);
$("skin").value = localStorage.skin || "Jade";
$("skin").onchange = () => {
  const skin = (localStorage.skin = $("skin").value);
  const [a, b] = {
    Jade: ["#eadfc8", "#78998f"],
    Walnut: ["#f0d9b5", "#b58863"],
    Slate: ["#efe5dd", "#78788c"],
  }[skin];
  $("board").style.setProperty("--light", a);
  $("board").style.setProperty("--dark", b);
};
$("skin").onchange();
$("begin").onclick = $("bot").onclick = () => {
  $("prefs").close();
  flip = $("player").value === "b";
  opponent = flip ? "w" : "b";
  $("side").value = $("player").value;
  reset();
  go(0);
};
$("load").onclick = async () => {
  try {
    const [latest] = await screenGames();
    if (latest) await latest.open();
    else $("archiveStatus").textContent = tr("Нет записи с экрана. В истории партий можно открыть PGN или last.tsv.", "No recording. Open a PGN or last.tsv in Game history.");
  } catch { loadError(); }
};
window.addEventListener("focus", () => screenGames().catch(loadError));
screenGames().catch(loadError);
$("save").onclick = () => {
  const g = new Chess(rows[0].fen);
  for (const r of rows.slice(1)) g.move(r.san);
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([g.pgn()]));
  a.download = "ChessHint.pgn";
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 5000);
};
document.onkeydown = (e) => {
  if ($("prefs").open || !$("library").hidden) return;
  const action = Object.keys(bindings).find((id) => bindings[id] === key(e));
  if (action) {
    e.preventDefault();
    $(action).click();
  }
};
labels();
reset();
$("replay").onclick = () => {
  if (!localStorage.match) return;
  try { restoreGame({ ...JSON.parse(localStorage.match), index: 0 }); }
  catch { loadError(); }
};
if (localStorage.match) {
  try {
    const saved = JSON.parse(localStorage.match);
    restoreGame(saved, true);
    if (!saved.id) saveGame();
  } catch { reset(); draw(); loadError(); }
} else draw();

const defaults =
  "Ctrl+KeyX,Ctrl+Alt+KeyF,Ctrl+Alt+KeyV,Ctrl+Alt+KeyP,Ctrl+Alt+KeyQ,Insert,Ctrl+Alt+KeyS,Ctrl+Alt+KeyG,PageUp";
let globalKeys = defaults.split(",");
function globalEditor() {
  const names = en
    ? [
        "Pick board",
        "Flip orientation",
        "Training mode",
        "Pause",
        "Exit ChessHint",
        "Studio",
        "Anti ScreenShare",
        "Quick reference",
        "Play best move",
      ]
    : [
        "Выбор доски",
        "Переворот",
        "Режим тренировки",
        "Пауза",
        "Выход из ChessHint",
        "Окно Studio",
        "Anti ScreenShare",
        "Памятка",
        "Сыграть лучший ход",
      ];
  $("overlayKeys").textContent = tr("Сочетания оверлея", "Overlay shortcuts");
  $("commit").textContent = tr("Применить", "Apply");
  $("defaults").textContent = tr("Сбросить", "Reset");
  $("note").textContent = tr(
    "Введите Ctrl+X или нажмите сочетание. F1–F11 можно назначать без модификаторов.",
    "Type Ctrl+X or press a shortcut. F1–F11 also work on their own.",
  );
  $("global").replaceChildren();
  globalKeys.forEach((value, i) => {
    const line = document.createElement("label"),
      input = document.createElement("input");
    line.className = "split";
    line.textContent = names[i];
    input.value = value.replace(/Key|Digit/g, "");
    input.onfocus = () => input.select();
    input.onkeydown = (e) => {
      e.stopPropagation();
      if (
        e.key === "Tab" ||
        e.key === "Backspace" ||
        e.key === "Delete" ||
        (!e.altKey &&
          !e.ctrlKey &&
          !e.code.startsWith("F") &&
          !["Insert", "PageUp", "PageDown", "Home", "End"].includes(e.code))
      )
        return;
      if (e.ctrlKey && e.code === "KeyV") return;
      e.preventDefault();
      if (/^(Control|Shift|Alt)/.test(e.code)) return;
      input.value = key(e).replace(/Key|Digit/g, "");
    };
    line.append(input);
    $("global").append(line);
  });
}
$("defaults").onclick = () => {
  globalKeys = defaults.split(",");
  globalEditor();
};
$("commit").onclick = async () => {
  const inputs = Array.from($("global").querySelectorAll("input"));
  const values = inputs.map((i) =>
    i.value
      .trim()
      .split("+")
      .map((k) =>
        /^[a-z]$/i.test(k)
          ? "Key" + k.toUpperCase()
          : /^\d$/.test(k)
            ? "Digit" + k
            : k,
      )
      .join("+"),
  );
  if (values.some((s) => !/^[A-Za-z0-9+]+$/.test(s))) {
    $("note").textContent = tr("Проверьте ввод", "Check input");
    return;
  }
  try {
    const reply = await (
      await fetch("keys?" + values.join(","), { method: "POST" })
    ).text();
    if (reply === "ok") {
      globalKeys = values;
      $("note").textContent = tr("Сохранено и применено", "Saved and applied");
    } else {
      inputs[reply]?.focus();
      $("note").textContent =
        tr(
          "Не применено. Занято или неверно: ",
          "Not applied. Busy or invalid: ",
        ) + (inputs[reply]?.value || reply);
    }
  } catch {
    $("note").textContent = tr("Нет соединения", "Disconnected");
  }
};
fetch("keys")
  .then((r) => r.text())
  .then((s) => {
    globalKeys = s.split(",");
    globalEditor();
  });
const overlay = $("overlay");
async function syncOverlay(save = false) {
  overlay.disabled = true;
  $("overlayStatus").textContent = "";
  try {
    const response = save
      ? await fetch("overlay?" + Number(overlay.checked), { method: "POST" })
      : await fetch("overlay");
    const text = await response.text();
    if (save ? text !== "ok" : !["0", "1"].includes(text)) throw Error();
    if (!save) overlay.checked = text === "1";
  } catch {
    if (save) overlay.checked = !overlay.checked;
    $("overlayStatus").textContent = tr("Ошибка настройки оверлея", "Overlay settings error");
  } finally { overlay.disabled = false; }
}
overlay.onchange = () => syncOverlay(true);
$("gear").onclick = () => {
  syncOverlay();
  syncMode();
  syncRating();
  syncMouse();
  globalEditor();
  $("prefs").showModal();
};

fetch("openings")
  .then((r) => r.text())
  .then((data) => {
    for (const line of data.trim().split("\n")) {
      const [key, name] = line.split("\t");
      book.set(key, name);
    }
    opening();
  });
