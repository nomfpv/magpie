const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];

const NS = 'http://www.w3.org/2000/svg';
const ICONS = {
  plus: 'M12 5v14M5 12h14',
  x: 'M18 6 6 18M6 6l12 12',
  gem: 'M6 3h12l4 6-10 12L2 9l4-6ZM2 9h20M12 21 8 9l3-6M12 21l4-12-3-6',
  layers: 'm12 3 9 5-9 5-9-5 9-5Zm-9 9 9 5 9-5M3 16l9 5 9-5',
  bookmark: 'M6 4h12v17l-6-4-6 4V4Z',
  sliders: 'M4 7h9m4 0h3M4 17h3m4 0h9M15 4.5v5M9 14.500v5',
  search: 'M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14Zm5 12 4.500 4.500',
  refresh: 'M20 11a8 8 0 0 0-14.500-4.500L4 8m0-5v5h5M4 13a8 8 0 0 0 14.500 4.500L20 16m0 5v-5h-5',
  pencil: 'M4 20h4L19.500 8.500a2.100 2.100 0 0 0-4-4L4 16v4Zm10-14 4 4',
  pause: 'M9 5v14M15 5v14',
  play: 'M7 4.500v15L19 12 7 4.500Z',
  bell: 'M6 9a6 6 0 0 1 12 0c0 6 2 7 2 8H4c0-1 2-2 2-8Zm4 12h4',
  chevron: 'm9 6 6 6-6 6',
  back: 'm15 5-7 7 7 7',
  eyeoff: 'M3 3l18 18M10.600 6.100A9.700 9.700 0 0 1 12 6c6 0 9.500 6 9.500 6a17 17 0 0 1-2.700 3.300M6.500 7.500C4 9.300 2.500 12 2.500 12s3.500 6 9.500 6c1.400 0 2.600-.3 3.700-.8',
  external: 'M14 4h6v6m0-6-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5',
  copy: 'M9 9h11v11H9zM5 15H4V4h11v1',
  alert: 'M12 4 2.500 20h19L12 4Zm0 6v4m0 3v.1',
  check: 'm5 12.500 4.500 4.500L19 7',
  image: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.500 9.500h.1',
  learn: 'M12 3a9 9 0 1 0 9 9',
  send: 'M21 3 10 14M21 3l-7 18-4-7-7-4 18-7Z',
};
function icon(name) {
  const svg = document.createElementNS(NS, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('class', 'icon');
  svg.setAttribute('aria-hidden', 'true');
  const p = document.createElementNS(NS, 'path');
  p.setAttribute('d', ICONS[name]);
  svg.append(p);
  return svg;
}

// Ad data is untrusted: everything goes in as text nodes, never as markup.
function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k === 'class') el.className = v;
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...kids.flat().filter(k => k != null && k !== false));
  return el;
}

const nf = new Intl.NumberFormat('de-DE');
const eur = v => `${nf.format(v)} €`;
const priceText = d => d.free ? 'Gratis' : d.price == null ? (d.vb ? 'VB' : 'ohne Preis') : eur(d.price);
const offText = off => off == null ? '' : `${off >= 0 ? '−' : '+'}${Math.round(Math.abs(off) * 100)} %`;
const GRADE = { krass: 'krass', gut: 'gut', ok: 'okay', normal: 'normal' };
const safeAdUrl = u => typeof u === 'string' && u.startsWith('https://www.kleinanzeigen.de/') ? u : null;
const safeImg = u => typeof u === 'string' && (u.startsWith('https://img.kleinanzeigen.de/') || /^\/[^/\\]/.test(u)) ? u : null;

const S = {
  data: null, skew: 0, online: true,
  base: { v: 'all', id: null }, detail: null,
  account: null, sending: new Map(), failed: new Map(),
  scope: 'deals', order: localStorage.getItem('order') || 'best', deals: null, top: [], loadError: null, extra: null,
  sel: null, filter: '', fresh: new Set(), unseen: new Set(),
  offer: new Map(), texts: new Map(),
};
const mobile = matchMedia('(max-width: 899px)');
const now = () => Date.now() / 1000 + S.skew;
const watchById = id => S.data?.watches.find(w => w.id === id);

async function api(path, method = 'GET', body, wait = 20000) {
  let res;
  try {
    res = await fetch(path, {
      method,
      headers: body ? { 'Content-Type': 'application/json' } : undefined,
      body: body ? JSON.stringify(body) : undefined,
      signal: AbortSignal.timeout(wait),
    });
  } catch {
    throw new Error('magpie ist nicht erreichbar.');
  }
  const json = await res.json().catch(() => null);
  if (!res.ok) throw Object.assign(new Error(json?.error || `Fehler ${res.status}`), { status: res.status });
  return json;
}

/* time */
function age(t) {
  const s = Math.max(0, now() - t);
  if (s < 60) return 'gerade eben';
  if (s < 3600) return `vor ${Math.floor(s / 60)} min`;
  if (s < 86400) return `vor ${Math.floor(s / 3600)} h`;
  const d = Math.floor(s / 86400);
  return d === 1 ? 'gestern' : `vor ${d} Tagen`;
}
const short = s => s < 120 ? `${Math.round(s)} s` : s < 3600 ? `${Math.round(s / 60)} min` : `${Math.round(s / 3600)} h`;
const until = t => t == null ? '' : t - now() <= 1 ? 'gleich' : `in ${short(t - now())}`;
const clock = t => new Date(t * 1000).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
const timeEl = t => h('time', { 'data-t': t }, age(t));

/* state polling: only while the tab is visible */
let pollTimer, secTimer, polling = false;
async function poll() {
  clearTimeout(pollTimer);
  if (polling || document.hidden) return;
  polling = true;
  try {
    const data = await api('/api/state');
    const changed = !S.data || S.data.rev !== data.rev;
    const first = !S.data;
    S.data = data;
    S.skew = data.now - Date.now() / 1000;
    S.online = true;
    if (first) applyRoute();
    else {
      renderChrome();
      if (changed) await loadDeals();
      else if (S.loadError) await loadDeals();
    }
  } catch {
    S.online = false;
    renderStatus();
    if (!S.data) showEmpty('magpie ist nicht erreichbar', 'Läuft das Programm auf dem Server? Ich versuche es alle paar Sekunden weiter.', ['Jetzt versuchen', poll]);
  } finally {
    polling = false;
    if (!document.hidden) pollTimer = setTimeout(poll, 5000);
  }
}
function tick() {
  renderStatus();
  const w = S.base.v === 'w' && watchById(S.base.id);
  const next = $('#mk-next');
  if (w && next) next.textContent = w.active ? until(w.next_scan) : 'pausiert';
  if (Math.floor(now()) % 10 === 0) for (const t of $$('time[data-t]')) t.textContent = age(+t.dataset.t);
}
function visibility() {
  clearInterval(secTimer);
  clearTimeout(pollTimer);
  if (document.hidden) return;
  secTimer = setInterval(tick, 1000);
  for (const t of $$('time[data-t]')) t.textContent = age(+t.dataset.t);
  poll();
}

/* routing */
function applyRoute() {
  if (!S.data) return;
  const [, kind, arg] = location.hash.split('/');
  const before = `${S.base.v}/${S.base.id}`;
  S.detail = null;
  if (kind === 'd' && /^\d+$/.test(arg)) S.detail = +arg;
  else if (kind === 'w' && /^\d+$/.test(arg)) S.base = { v: 'w', id: +arg };
  else if (kind === 'saved' || kind === 'settings' || kind === 'searches') S.base = { v: kind, id: null };
  else S.base = { v: 'all', id: null };

  const moved = before !== `${S.base.v}/${S.base.id}`;
  if (moved) {
    S.deals = null; S.top = []; S.sel = null; S.filter = ''; S.scope = 'deals';
    S.fresh.clear(); S.unseen.clear();
    $('#filter').value = '';
    $('#list').replaceChildren();
    $('#scroll').scrollTop = 0;
  }
  if (S.detail) S.sel = S.detail;
  if (S.base.v === 'settings' && moved) fillSettings();
  renderChrome();
  renderList();
  renderInspector();
  if (moved || S.deals === null) loadDeals();
  else if (S.detail) ensureDetail();
}

async function loadDeals() {
  if (!S.data || S.base.v === 'settings') return;
  const key = `${S.base.v}/${S.base.id}/${S.scope}`;
  const watch = S.base.v === 'w' ? S.base.id : 'all';
  const view = S.base.v === 'saved' ? 'saved' : S.scope;
  try {
    const order = S.order;
    const [{ deals }, top] = await Promise.all([
      api(`/api/deals?watch=${watch}&view=${view}&order=${S.order}&limit=${view === 'all' ? 300 : 150}`),
      S.base.v === 'saved' || S.scope !== 'deals' ? { deals: [] } : api(`/api/deals?watch=${watch}&view=top&limit=3`),
    ]);
    if (key !== `${S.base.v}/${S.base.id}/${S.scope}` || order !== S.order) return;
    const known = S.deals && new Set(S.deals.map(d => d.id));
    if (known) for (const d of deals) if (!known.has(d.id)) S.fresh.add(d.id);
    S.deals = deals;
    S.top = top.deals;
    S.loadError = null;
  } catch (e) {
    if (key !== `${S.base.v}/${S.base.id}/${S.scope}`) return;
    S.loadError = e.message;
  }
  renderList();
  await ensureDetail();
}

// A notification can point at a deal that the current list does not contain.
async function ensureDetail() {
  const id = S.sel;
  if (id && !S.deals?.some(d => d.id === id) && !S.top.some(d => d.id === id)) {
    try {
      const { deal } = await api(`/api/deals/${id}`);
      S.extra = deal;
    } catch (e) {
      S.extra = { id, missing: e.message };
    }
  }
  renderInspector();
}

const current = () => S.deals?.find(d => d.id === S.sel) || S.top.find(d => d.id === S.sel) || (S.extra?.id === S.sel ? S.extra : null);
const visible = () => {
  const f = S.filter.trim().toLowerCase();
  const all = S.order === 'best' ? [...S.deals || []].sort((a, b) => rank(b) - rank(a)) : S.deals || [];
  // the three best have a place of their own above
  if (!f) return all.filter(d => !S.top.some(t => t.id === d.id));
  return all.filter(d => `${d.title} ${d.text} ${d.place} ${d.plz}`.toLowerCase().includes(f));
};

/* chrome: sidebar, header, status */
function renderChrome() {
  const app = $('#app');
  const none = S.data && !S.data.watches.length && S.base.v !== 'settings' && !S.detail;
  app.dataset.view = none ? 'first' : S.base.v;
  app.toggleAttribute('data-detail', !!S.detail);
  $('#view-first').hidden = !none;
  $('#view-settings').hidden = S.base.v !== 'settings';
  $('#view-list').hidden = none || S.base.v === 'settings';
  for (const a of $$('[data-nav]')) {
    const on = a.dataset.nav === S.base.v;
    a.toggleAttribute('aria-current', on);
    if (on) a.setAttribute('aria-current', 'page');
  }
  renderSide();
  renderHead();
  renderStatus();
}

function watchState(w) {
  if (w.error) return ['error', 'Fehler'];
  if (!w.active) return ['paused', 'pausiert'];
  if (w.learning) return ['learning', 'lernt Preise'];
  return ['active', 'aktiv'];
}

let sideSig = '';
function renderSide() {
  const ws = S.data?.watches || [];
  const total = ws.reduce((n, w) => n + w.hits, 0);
  $('#count-all').textContent = total || '';
  const sig = JSON.stringify([S.base, ws.map(w => [w.id, w.name, w.hits, watchState(w)[0], w.every_s])]);
  if (sig === sideSig) return;
  sideSig = sig;
  const focused = document.activeElement?.closest('#watches a')?.getAttribute('href');
  $('#watches').replaceChildren(...ws.map(w => {
    const [st, label] = watchState(w);
    return h('li', null, h('a', { href: `#/w/${w.id}`, 'data-state': st, 'aria-current': S.base.v === 'w' && S.base.id === w.id ? 'page' : null },
      h('span', { class: 'mark' }, st === 'error' ? icon('alert') : st === 'paused' ? icon('pause') : st === 'learning' ? icon('learn') : h('span', { class: 'dot' })),
      h('span', { class: 'wname' }, h('span', null, w.name), h('small', null, label)),
      h('span', { class: 'count', title: `${w.hits} Treffer` }, w.hits || '')));
  }));
  if (focused) $(`#watches a[href="${focused}"]`)?.focus();
}

let marketSig = '';
function renderHead() {
  const w = S.base.v === 'w' ? watchById(S.base.id) : null;
  $('#title').textContent = S.base.v === 'saved' ? 'Gemerkt' : S.base.v === 'searches' ? 'Suchen' : S.base.v === 'w' ? (w?.name ?? 'Suche') : 'Die Besten';
  $('#watch-actions').hidden = !w;
  $('#scope').hidden = S.base.v === 'saved';
  // three need no order
  $('#order').hidden = S.base.v !== 'saved' && S.scope === 'deals' && looks();
  for (const b of $$('#order button')) b.setAttribute('aria-pressed', String(b.dataset.order === S.order));
  for (const b of $$('#scope button')) b.setAttribute('aria-pressed', String(b.dataset.scope === S.scope));
  const box = $('#market');
  box.hidden = !w;
  const sig = w ? JSON.stringify([w.id, w.active, w.market, w.learning, w.error, w.every_s, w.today, w.sweep, w.waiting, w.book, looks()]) : '';
  if (sig === marketSig) return;
  marketSig = sig;
  if (!w) return box.replaceChildren();
  const pb = $('#pausebtn');
  pb.replaceChildren(icon(w.active ? 'pause' : 'play'));
  pb.setAttribute('aria-label', w.active ? 'Pausieren' : 'Fortsetzen');
  pb.title = w.active ? 'Pausieren' : 'Fortsetzen';
  const m = w.market;
  const rhythm = h('dl', { class: 'rhythm' },
    h('div', null, h('dt', null, 'schaut alle'), h('dd', null, short(w.every_s))),
    h('div', null, h('dt', null, 'nächstes Mal'), h('dd', { id: 'mk-next' }, w.active ? until(w.next_scan) : 'pausiert')),
    h('div', null, h('dt', null, 'heute neu'), h('dd', null, nf.format(w.today))));
  const price = m?.median == null
    ? h('div', { class: 'mk-price' }, h('b', null, '–'), h('span', null, 'noch kein Marktpreis'))
    : h('div', { class: 'mk-price' }, h('b', null, eur(m.median)), h('span', null, `Marktpreis aus ${nf.format(m.n)} Anzeigen`));
  box.replaceChildren(...[
    h('div', { class: 'mk-top' }, price, m?.hist?.length ? histogram(m) : null),
    rhythm,
    w.sweep && w.active ? h('p', { class: 'mk-note' }, icon('learn'), `Geht alles durch, was in deiner Nähe schon steht: ${w.sweep.places - w.sweep.left} von ${w.sweep.places} Bundesländern, ${nf.format(w.sweep.read)} Anzeigen gelesen.`) : null,
    w.book ? h('p', { class: 'mk-note' }, icon('check'), w.book.models ? `Kennt ${nf.format(w.book.models)} gute Modelle mit Gebrauchtpreis und ${nf.format(w.book.old)} alte Reihen, die gleich rausfliegen.` : 'Hier gibt es keine Modelle, jede Anzeige sieht sich die KI an.')
      : looks() ? h('p', { class: 'mk-note' }, icon('learn'), 'Sucht gerade im Netz zusammen, welche Modelle gut sind und was sie gebraucht bringen.') : null,
    w.waiting ? h('p', { class: 'mk-note' }, icon('learn'), w.waiting === 1 ? 'Eine vielversprechende wird noch geprüft.' : `${nf.format(w.waiting)} vielversprechende werden noch geprüft.`) : null,
    w.error ? h('p', { class: 'mk-note bad' }, icon('alert'), w.error) : null,
    w.learning && !w.error ? h('p', { class: 'mk-note' }, icon('learn'), 'Lernt noch die Preise. Einschätzungen sind unsicher.') : null,
  ].filter(Boolean));
}

function histogram(m) {
  const lo = Math.min(...m.hist.map(b => b.from));
  const hi = Math.max(...m.hist.map(b => b.to));
  const max = Math.max(...m.hist.map(b => b.n), 1);
  const x = v => (v - lo) / (hi - lo || 1) * 100;
  const bars = m.hist.map(b => {
    const bar = h('span', { class: 'bar', title: `${eur(b.from)} bis ${eur(b.to)}: ${b.n}` });
    Object.assign(bar.style, { left: `${x(b.from)}%`, width: `${x(b.to) - x(b.from)}%`, height: `${Math.max(6, b.n / max * 100)}%` });
    if (m.low != null && b.from < m.low) bar.classList.add('cheap');
    return bar;
  });
  const mid = m.median == null ? null : h('span', { class: 'mid' });
  if (mid) mid.style.left = `${Math.min(100, Math.max(0, x(m.median)))}%`;
  return h('div', { class: 'hist', role: 'img', 'aria-label': `Preisverteilung von ${eur(lo)} bis ${eur(hi)}` },
    h('div', { class: 'plot' }, bars, mid),
    h('div', { class: 'axis' }, h('span', null, eur(lo)), h('span', null, eur(hi))));
}

function renderStatus() {
  const s = S.data?.status;
  const state = !S.online ? 'offline' : s?.state ?? 'idle';
  const bar = $('#status');
  bar.dataset.state = state;
  const set = (sel, text) => { const el = $(sel); if (el.textContent !== text) el.textContent = text; };
  let line = s?.line ?? 'Verbinde …';
  if (!S.online) line = 'magpie ist nicht erreichbar';
  else if (state === 'blocked' && s.blocked_until) line += ` (bis ${clock(s.blocked_until)})`;
  set('#st-line', line);
  if (!s) return;
  set('#st-last', s.last_scan ? `zuletzt vor ${short(Math.max(0, now() - s.last_scan))}` : '');
  set('#st-next', S.online && s.next_scan && state !== 'idle' ? `nächster ${until(s.next_scan)}` : '');
  set('#st-ads', `${nf.format(s.ads_today)} Anzeigen heute`);
}

/* deal list */
function thumb(d, cls) {
  const box = h('span', { class: cls });
  const src = safeImg(d.image);
  const fallback = () => box.replaceChildren(icon('image'));
  if (!src) fallback();
  else {
    const img = h('img', { src, alt: '', loading: 'lazy', decoding: 'async', referrerpolicy: 'no-referrer' });
    img.addEventListener('error', fallback);
    box.append(img);
  }
  return box;
}
/* cheap so far, but nobody has looked at it yet: no praise before that */
const looks = () => { const a = S.data?.ai; return !!a?.able && a.who !== 'off' && !!a.eyes?.some(e => e.ready); };
const pending = d => !d.ai && !d.out && looks();
const rank = d => pending(d) ? d.score / 2 - 100 : d.score;
const sheen = d => d.risk_level === 'high' ? 'normal' : pending(d) && d.grade !== 'normal' ? 'ok' : d.grade;

/* where there is little to compare with, the model knows the usual price better */
const usual = d => d.resale ?? (d.confidence < 0.4 && d.ai?.used ? d.ai.used : d.fair);
/* how good, at a glance: a word, a bar from 0 to 100 and what others want for it */
const meter = d => {
  const fill = h('i');
  fill.style.width = `${Math.max(4, d.score)}%`;
  return h('span', { class: 'meter', 'aria-hidden': 'true' }, fill);
};
/* with a second look: which one it is, how old, and what exactly that costs elsewhere */
function verdict(d) {
  const ai = d.ai, saved = d.resale == null ? null : d.resale - (d.price ?? 0);
  const word = d.grade === 'krass' ? 'Zuschlagen' : d.out ? 'Aussortiert' : pending(d) ? 'Noch nicht geprüft' : 'Lohnt sich nicht';
  const facts = [
    ['Modell', d.model || (pending(d) ? null : 'nicht zu erkennen')], ['Erschienen', d.year],
    ['Gebraucht', d.resale == null ? null : eur(d.resale)], ['Neu ähnlich', ai?.new ? eur(ai.new) : null],
    ['Du sparst', saved > 0 ? `${eur(saved)} (${Math.round(saved / d.resale * 100)} %)` : null],
  ].filter(f => f[1]);
  return h('section', { class: 'rating', 'data-g': sheen(d) },
    h('div', { class: 'rating-top' }, h('b', null, word), ai?.points != null ? h('span', null, `${ai.points} von 10`) : null),
    facts.length ? h('dl', { class: 'facts' }, facts.map(([k, v]) => h('div', null, h('dt', null, k), h('dd', null, String(v))))) : null,
    ai ? h('p', { class: 'ai-says', 'data-v': ai.verdict }, h('b', null, `${ai.by}: `), ai.line) : null);
}
function rating(d) {
  if (d.score == null || d.price == null && !d.free || d.risk_level === 'high') return null;
  const normal = usual(d), saved = normal == null ? null : normal - (d.price ?? 0), guessed = normal !== d.fair;
  const word = pending(d) ? 'Noch nicht geprüft' : { krass: 'Krasser Deal', gut: 'Guter Deal', ok: 'Okayer Preis', normal: 'Kein Deal' }[d.grade];
  const sure = d.confidence >= 0.7 ? 'Der Vergleich ist recht sicher.' : d.confidence >= 0.4 ? 'Der Vergleich ist ungefähr.' : 'Der Vergleich ist nur grob, es gibt wenig Ähnliches.';
  const ai = d.ai;
  if (looks()) return verdict(d);
  return h('section', { class: 'rating', 'data-g': sheen(d) },
    h('div', { class: 'rating-top' }, h('b', null, word), h('span', null, `${d.score} von 100`)),
    h('div', { class: 'rating-bar' }, meter(d), h('span', { class: 'mark', style: 'left:52%' }), h('span', { class: 'mark', style: 'left:75%' })),
    h('div', { class: 'rating-legend', 'aria-hidden': 'true' }, h('span', { style: 'left:41%' }, 'okay'), h('span', { style: 'left:63.5%' }, 'gut'), h('span', { style: 'left:87.5%' }, 'krass')),
    saved > 0 ? h('p', null, guessed ? `${eur(saved)} billiger als sonst gebraucht (etwa ${eur(normal)}, geschätzt von der KI, weil es kaum Vergleichbares gibt).` : `${eur(saved)} billiger als ähnliche Anzeigen (üblich ${eur(normal)}). ${sure}`) : null,
    ai ? h('p', { class: 'ai-says', 'data-v': ai.verdict }, h('b', null, ai.points != null ? `${ai.by}: ${ai.points} von 10. ` : `${ai.by}: `), ai.line,
      ai.used && !guessed ? ` Gebraucht sonst etwa ${eur(ai.used)}.` : '') : pending(d) ? h('p', { class: 'dim' }, 'Bisher zählt nur der Preis. Die KI sieht sich die Anzeige noch an.') : null);
}

function row(d) {
  const place = [d.place || d.plz, d.km != null ? `${nf.format(d.km)} km` : null].filter(Boolean).join(', ');
  const flags = [];
  if (d.risk_level === 'high') flags.push(h('span', { class: 'flag bad' }, icon('alert'), 'Betrugsverdacht'));
  else if (d.risk_level === 'watch') flags.push(h('span', { class: 'flag warn' }, icon('alert'), 'genau hinsehen'));
  if (d.out) flags.push(h('span', { class: 'flag' }, d.out));
  if (d.gone) flags.push(h('span', { class: 'flag' }, 'weg'));
  if (d.status === 'contacted') flags.push(h('span', { class: 'flag done' }, icon('check'), 'angeschrieben'));
  else if (d.status === 'saved') flags.push(h('span', { class: 'flag done' }, icon('bookmark'), 'gemerkt'));
  return h('a', { class: 'row', href: `#/d/${d.id}`, 'data-id': d.id, 'data-g': sheen(d), 'data-risk': d.risk_level, 'data-gone': d.gone || null },
    thumb(d, 'thumb'),
    h('span', { class: 'what' },
      h('span', { class: 'name' }, d.title),
      h('span', { class: 'meta' }, h('span', { class: 'place' }, place), timeEl(d.t)),
      d.ai && !d.out ? h('span', { class: 'says' }, d.ai.line) : null,
      flags.length ? h('span', { class: 'flags' }, flags) : null),
    h('span', { class: 'cost' },
      h('span', { class: 'price' }, priceText(d)),
      h('span', { class: 'under' },
        d.old_price != null ? h('s', { 'aria-label': `vorher ${eur(d.old_price)}` }, eur(d.old_price)) : null,
        d.vb && d.price != null ? h('span', null, 'VB') : null),
      h('span', { class: 'verdict' },
        !d.free && d.price != null && usual(d) > d.price ? h('span', { class: 'usual' }, `üblich ${eur(usual(d))}`) : null),
      d.grade !== 'normal' && d.risk_level !== 'high' ? h('span', { class: 'verdict' }, meter(d), h('span', { class: 'grade' }, pending(d) ? 'ungeprüft' : GRADE[d.grade])) : null));
}

/* always in sight: the three best of this search, and what puts them there */
function renderTop() {
  $('#top3').hidden = !S.top.length || !!S.filter;
  const sig = JSON.stringify(S.top.map(d => [d.id, d.title, d.price, d.why, d.ai?.line, d.status, d.grade, d.image]));
  const list = $('#top3-list');
  if (list.sig === sig) return;
  list.sig = sig;
  list.replaceChildren(...S.top.map((d, i) => h('li', null, h('a', { class: 'best', href: `#/d/${d.id}`, 'data-id': d.id, 'data-g': sheen(d) },
    h('span', { class: 'place-no' }, String(i + 1)),
    thumb(d, 'thumb'),
    h('span', { class: 'what' },
      h('span', { class: 'best-name' }, d.title),
      h('span', { class: 'best-why' }, d.why),
      d.ai ? h('span', { class: 'says' }, d.ai.line) : null),
    h('span', { class: 'cost' }, h('span', { class: 'price' }, priceText(d)), h('span', { class: 'under' }, d.km != null ? `${nf.format(d.km)} km` : '', d.vb && d.price != null ? h('span', null, 'VB') : null))))));
}

function renderList() {
  const list = $('#list');
  if (S.base.v === 'settings') return;
  if (!S.deals) {
    if (S.loadError) showEmpty('Deals konnten nicht geladen werden', S.loadError, ['Nochmal versuchen', loadDeals]);
    else $('#empty').replaceChildren(h('p', { class: 'loading' }, 'Lade …'));
    return;
  }
  renderTop();
  const deals = visible();
  const scroller = $('#scroll');
  // Keep whatever the user is reading in place while rows arrive above it.
  const hovering = list.matches(':hover');
  const hold = scroller.scrollTop > 4 || hovering || list.contains(document.activeElement);
  const top = scroller.getBoundingClientRect().top;
  const anchor = hold ? $$('li', list).find(li => li.getBoundingClientRect().bottom > top + 8) : null;
  const anchorY = anchor?.getBoundingClientRect().top;

  const old = new Map($$('li', list).map(li => [+li.dataset.key, li]));
  const focusId = document.activeElement?.closest('.row')?.dataset.id;
  let prev = null;
  for (const d of deals) {
    const sig = JSON.stringify([d.title, d.out, d.price, d.old_price, d.status, d.gone, d.grade, d.risk_level, d.off, d.image, d.score, d.ai?.line, pending(d)]);
    let li = old.get(d.id);
    if (!li) {
      li = h('li', { 'data-key': d.id }, row(d));
      if (S.fresh.has(d.id) && old.size) li.classList.add('enter');
    } else if (li.sig !== sig) li.replaceChildren(row(d));
    li.sig = sig;
    old.delete(d.id);
    const at = prev ? prev.nextSibling : list.firstChild;
    if (li !== at) list.insertBefore(li, at);
    prev = li;
  }
  for (const li of old.values()) li.remove();
  if (anchor?.isConnected) scroller.scrollTop += anchor.getBoundingClientRect().top - anchorY;
  if (focusId) $(`.row[data-id="${focusId}"]`, list)?.focus({ preventScroll: true });

  for (const id of S.fresh) {
    const li = $(`li[data-key="${id}"]`, list);
    if (li && li.getBoundingClientRect().bottom < top + 20) S.unseen.add(id);
  }
  S.fresh.clear();
  updatePill();

  if (!mobile.matches && !S.detail && !deals.some(d => d.id === S.sel) && !S.top.some(d => d.id === S.sel) && S.extra?.id !== S.sel) S.sel = null;
  const first = S.top[0] ?? deals[0];
  if (!mobile.matches && !S.sel && first) { S.sel = first.id; renderInspector(); }
  markSelected();

  if (deals.length || S.top.length && !S.filter && S.scope === 'deals') $('#empty').replaceChildren();
  else if (S.filter) showEmpty(`Nichts passt zu „${S.filter}“`, 'Der Filter durchsucht Titel, Text und Ort.', ['Filter leeren', () => setFilter('')]);
  else if (S.base.v === 'saved') showEmpty('Noch nichts gemerkt', mobile.matches ? 'Tippe bei einem Deal auf Merken, dann liegt er hier.' : 'Drück s bei einem Deal, dann liegt er hier. Angeschriebene landen auch hier.', ['Zu den Deals', () => { location.hash = '#/'; }]);
  else {
    const w = S.base.v === 'w' && watchById(S.base.id);
    if (S.base.v === 'w' && !w) showEmpty('Diese Suche gibt es nicht mehr', 'Sie wurde vermutlich gelöscht.', ['Zu allen Deals', () => { location.hash = '#/'; }]);
    else if (S.scope === 'deals') showEmpty('Gerade nichts', `magpie schaut ${w ? `alle ${short(w.every_s)}` : 'weiter'} nach und klingelt, sobald ein gutes Modell weit unter seinem Gebrauchtpreis auftaucht.`, ['Alle Anzeigen zeigen', () => setScope('all')]);
    else if (S.scope === 'out') showEmpty('Nichts aussortiert', 'Hier steht, was billig ist, aber zu alt, defekt, nur Zubehör oder zu weit weg.');
    else showEmpty('Noch keine Anzeigen', 'Kommt nichts, sind die Regeln vielleicht zu streng.', w ? ['Regeln ändern', () => openDialog(w)] : null);
  }
}

function showEmpty(title, text, action) {
  $('#empty').replaceChildren(h('div', { class: 'empty' },
    h('h2', null, title), h('p', null, text),
    action ? h('button', { type: 'button', class: 'btn', onclick: action[1] }, action[0]) : null));
}

function updatePill() {
  const pill = $('#newpill');
  const n = S.unseen.size;
  pill.hidden = !n;
  pill.textContent = n === 1 ? '1 neuer Deal' : `${n} neue Deals`;
}

function markSelected() {
  for (const a of $$('#list .row, #top3 .best')) {
    if (+a.dataset.id === S.sel) a.setAttribute('aria-current', 'true');
    else a.removeAttribute('aria-current');
  }
}

function select(id, focus) {
  S.sel = id;
  if (S.detail) {
    S.detail = null;
    history.replaceState(null, '', S.base.v === 'w' ? `#/w/${S.base.id}` : S.base.v === 'saved' ? '#/saved' : '#/');
    $('#app').removeAttribute('data-detail');
  }
  markSelected();
  renderInspector();
  if (focus) {
    const a = $(`#list .row[data-id="${id}"]`);
    a?.focus({ preventScroll: true });
    a?.scrollIntoView({ block: 'nearest' });
  }
}

/* inspector */
function priceScale(d) {
  if (d.fair == null || d.low == null || d.high == null) {
    return h('p', { class: 'note' }, 'Noch zu wenige Vergleiche für eine Preisskala.');
  }
  const price = d.free ? 0 : d.price;
  const vals = [d.low, d.high, d.fair, price ?? d.fair];
  const pad = (Math.max(...vals) - Math.min(...vals)) * 0.1 || 10;
  const min = Math.max(0, Math.min(...vals) - pad);
  const max = Math.max(...vals) + pad;
  const x = v => (v - min) / (max - min) * 100;
  const band = h('span', { class: 'band' });
  Object.assign(band.style, { left: `${x(d.low)}%`, width: `${x(d.high) - x(d.low)}%` });
  const fair = h('span', { class: 'fair' });
  fair.style.left = `${x(d.fair)}%`;
  let you = null, gap = null;
  if (price != null) {
    you = h('span', { class: 'you' });
    you.style.left = `${x(price)}%`;
    gap = h('span', { class: 'gap' });
    Object.assign(gap.style, { left: `${Math.min(x(price), x(d.fair))}%`, width: `${Math.abs(x(d.fair) - x(price))}%` });
  }
  const sure = d.confidence == null ? '' : d.confidence >= 0.7 ? ', recht sicher' : d.confidence >= 0.4 ? ', ungefähr' : ', unsicher';
  return h('figure', { class: 'scale' },
    h('div', { class: 'track', role: 'img', 'aria-label': `${priceText(d)}, üblich ${eur(d.low)} bis ${eur(d.high)}, Marktpreis ${eur(d.fair)}` }, band, price != null && price < d.fair ? gap : null, fair, you),
    h('div', { class: 'legend', 'aria-hidden': 'true' },
      h('span', null, h('small', null, 'günstig'), eur(d.low)),
      h('span', null, h('small', null, 'Marktpreis'), eur(d.fair)),
      h('span', null, h('small', null, 'teuer'), eur(d.high))),
    d.basis != null ? h('figcaption', null, `Aus ${nf.format(d.basis)} ähnlichen Anzeigen${sure}`) : null);
}

function copyText(text) {
  const fallback = () => {
    const ta = h('textarea', { class: 'sr', readonly: true });
    ta.value = text;
    const back = document.activeElement;
    document.body.append(ta);
    ta.select();
    ta.setSelectionRange(0, text.length);
    const ok = document.execCommand('copy');
    ta.remove();
    back?.focus({ preventScroll: true });
    return ok;
  };
  if (navigator.clipboard) return navigator.clipboard.writeText(text).then(() => true, fallback);
  return Promise.resolve(fallback());
}

function offerFor(d) {
  const offers = d.offers || [];
  return offers.find(o => o.kind === S.offer.get(d.id)) || offers.find(o => o.recommended) || offers[0];
}
const messageFor = d => {
  const o = offerFor(d);
  return o ? S.texts.get(`${d.id}/${o.kind}`) ?? o.text : '';
};

// Called from a click on the ad link, so the browser opens it itself within the same gesture.
function contact(d) {
  const text = messageFor(d);
  if (text) copyText(text).then(ok => toast(ok ? 'Nachricht kopiert' : 'Kopieren ging nicht. Markiere den Text von Hand.'));
  if (d.status !== 'contacted') setStatus(d, 'contacted', true);
}
function copyOnly(d) {
  const text = messageFor(d);
  if (!text) return toast('Zu diesem Deal gibt es keine Nachricht.');
  copyText(text).then(ok => toast(ok ? 'Nachricht kopiert' : 'Kopieren ging nicht.'));
}
function openAd(d) {
  const url = safeAdUrl(d.url);
  if (url) window.open(url, '_blank', 'noopener,noreferrer');
}

async function setStatus(d, status, silent) {
  const before = d.status;
  d.status = status;
  const gone = status === 'hidden' || (S.base.v === 'saved' && status === 'new');
  let index = -1;
  if (gone && S.deals) {
    index = S.deals.indexOf(d);
    if (index >= 0) {
      const next = visible()[visible().indexOf(d) + 1] || visible()[visible().indexOf(d) - 1];
      S.deals.splice(index, 1);
      if (S.sel === d.id) {
        if (S.detail) location.hash = '#/';
        else S.sel = mobile.matches ? null : next?.id ?? null;
      }
    }
  }
  renderList();
  renderInspector();
  try {
    await api(`/api/deals/${d.id}`, 'POST', { status });
    if (!silent) {
      const msg = { saved: 'Gemerkt', hidden: 'Ausgeblendet', new: 'Nicht mehr gemerkt' }[status];
      toast(msg, ['Rückgängig', async () => {
        await setStatus(d, before, true);
        S.sel = mobile.matches ? S.sel : d.id;
        await loadDeals();
        markSelected();
      }]);
    }
  } catch (e) {
    d.status = before;
    if (index >= 0) S.deals.splice(index, 0, d);
    renderList();
    renderInspector();
    toast(e.message);
  }
}
const toggleSave = d => setStatus(d, d.status === 'saved' || d.status === 'contacted' ? 'new' : 'saved');

/* sending from the owner's account */
const HOLD = 5;
async function loadAccount() {
  try {
    const a = await api('/api/account');
    if (JSON.stringify(a) === JSON.stringify(S.account)) return;
    S.account = a;
    renderAccount();
    renderInspector();
  } catch { /* the next look tells */ }
}
function renderAi() {
  const a = S.data?.ai;
  for (const r of settings.elements.ai) {
    const eye = a?.eyes?.find(e => e.id === r.value);
    r.disabled = r.value !== 'off' && !eye?.ready;
    const note = r.closest('label').querySelector('small');
    note.dataset.text ??= note.textContent;
    note.textContent = eye?.missing ?? (a?.able || r.value === 'off' ? note.dataset.text : 'nicht installiert');
  }
  $('#ai-state').textContent = !a?.able ? 'Wie du den KI-Check einrichtest, steht im README.'
    : a.who === 'off' ? 'Aus.'
      : a.line ? (a.line.includes('Solange prüft') ? a.line : `${a.line} Deals kommen solange ohne KI-Check.`)
        : a.scout ? `${a.scout.name} sieht jede neue Anzeige an, die magpie nicht kennt (heute ${a.scout.today} von höchstens ${a.scout.per_day}). Nur was vielversprechend ist, kommt hierher: heute ${a.today} von höchstens ${a.per_day}.${a.scout.line ? ` ${a.scout.line}` : ''}`
          : `Heute ${a.today} von höchstens ${a.per_day} Anzeigen geprüft.`;
}
function renderAccount() {
  renderAi();
  const a = S.account;
  $('#account').hidden = !a?.able;
  if (!a?.able) return;
  $('#account-state').textContent = a.login ? 'Verbunden. „Angebot senden“ schreibt direkt aus deinem Konto.'
    : a.window ? 'Das Fenster ist offen. Log dich dort ein, dann geht es hier weiter.'
      : 'Noch nicht verbunden. Du loggst dich einmal selbst ein, magpie bekommt dein Passwort nicht.';
  $('#account [data-act="login"] span').textContent = a.login ? 'Neu einloggen' : 'Bei Kleinanzeigen einloggen';
  $('#account [data-act="logout"]').hidden = !a.login;
}
// One press sends. A few seconds to take it back, because "Ich nehme es" is a promise.
function startSend(d) {
  if (S.sending.has(d.id)) return;
  const job = { left: HOLD, text: messageFor(d) };
  S.sending.set(d.id, job);
  job.timer = setInterval(() => {
    job.left--;
    if (job.left > 0) return renderInspector();
    clearInterval(job.timer);
    sendNow(d, job);
  }, 1000);
  renderInspector();
}
function stopSend(d) {
  const job = S.sending.get(d.id);
  if (!job || job.left <= 0) return;
  clearInterval(job.timer);
  S.sending.delete(d.id);
  renderInspector();
  toast('Nichts gesendet');
}
async function sendNow(d, job) {
  renderInspector();
  try {
    const r = await api(`/api/deals/${d.id}/send`, 'POST', { text: job.text, again: !!d.sent }, 120000);
    toast(r.line);
  } catch (e) {
    S.failed.set(d.id, e.message);
    toast(e.message);
  }
  S.sending.delete(d.id);
  const fresh = await api(`/api/deals/${d.id}`).catch(() => null);
  const now = S.deals?.find(x => x.id === d.id) || d;
  if (fresh) Object.assign(now, fresh.deal);
  renderList();
  renderInspector();
  loadAccount();
}
function sendBlock(d, own) {
  const job = S.sending.get(d.id);
  if (job) {
    return h('div', { class: 'cta' }, job.left > 0
      ? h('button', { type: 'button', class: 'btn wide hold', id: 'contact', onclick: () => stopSend(d) }, `Abbrechen, sendet in ${job.left} s`)
      : h('p', { class: 'note', role: 'status' }, 'Wird gesendet, das dauert ein paar Sekunden …'));
  }
  const failed = S.failed.get(d.id);
  return h('div', { class: 'cta' },
    failed ? h('p', { class: 'formerr', role: 'alert' }, failed) : d.sent ? h('p', { class: 'note' }, `Gesendet ${age(d.sent)}`) : null,
    h('button', { type: 'button', class: d.sent ? 'btn wide' : 'btn primary wide', id: 'contact', onclick: () => { S.failed.delete(d.id); startSend(d); } },
      icon('send'), d.sent ? 'Noch einmal senden' : 'Angebot senden'),
    own);
}

function messageBlock(d) {
  const url = safeAdUrl(d.url);
  const offer = offerFor(d);
  const direct = S.account?.able && S.account.login && offer;
  const primary = url
    ? h('a', { class: direct ? 'btn wide' : 'btn primary wide', id: direct ? 'open-ad' : 'contact', href: url, target: '_blank', rel: 'noopener noreferrer', onclick: () => contact(d) },
      icon('copy'), offer ? 'Kopieren und Anzeige öffnen' : 'Anzeige öffnen')
    : h('p', { class: 'note' }, 'Der Link zur Anzeige fehlt.');
  if (!offer) return h('section', { class: 'message' }, h('div', { class: 'cta' }, primary));
  const area = h('textarea', { rows: 5, 'aria-label': 'Nachricht', spellcheck: 'false' });
  area.value = messageFor(d);
  area.addEventListener('input', () => S.texts.set(`${d.id}/${offerFor(d).kind}`, area.value));
  const names = { sofort: 'Sofort', fair: 'Fair', dreist: 'Dreist' };
  const seg = h('div', { class: 'seg offers', role: 'group', 'aria-label': 'Angebot' }, d.offers.map(o =>
    h('button', {
      type: 'button', 'aria-pressed': String(o.kind === offer.kind), 'data-kind': o.kind,
      onclick: e => {
        S.offer.set(d.id, o.kind);
        area.value = messageFor(d);
        for (const b of seg.children) b.setAttribute('aria-pressed', String(b === e.currentTarget));
      },
    }, h('span', null, names[o.kind] || o.kind), h('b', null, o.price == null ? '' : eur(o.price)))));
  return h('section', { class: 'message' }, h('h3', null, 'Deine Nachricht'), seg, area,
    direct ? sendBlock(d, primary) : h('div', { class: 'cta' }, primary),
    S.account?.able && !direct ? h('a', { class: 'note link', href: '#/settings' }, 'Direkt von hier senden? Kleinanzeigen verbinden') : null);
}

let inspSig = '';
function renderInspector() {
  const box = $('#insp');
  const d = current();
  const sig = d ? JSON.stringify([d, S.account, S.sending.get(d.id)?.left, S.failed.get(d.id)]) : `none/${S.sel}`;
  if (sig === inspSig) return;
  // A background refresh must not yank the text field away while typing.
  const same = +box.dataset.id === d?.id;
  if (same && document.activeElement?.tagName === 'TEXTAREA') return;
  inspSig = sig;
  const keep = same ? box.firstElementChild?.scrollTop : 0;
  const focusLabel = same && box.contains(document.activeElement) ? document.activeElement.dataset.f : null;
  box.dataset.id = d?.id ?? '';

  const back = h('button', { type: 'button', class: 'btn quiet back', onclick: goBack }, icon('back'), 'Zurück');
  if (!d || d.missing) {
    box.replaceChildren(h('div', { class: 'insp-scroll' }, back, h('div', { class: 'empty' },
      h('h2', null, d ? 'Diese Anzeige gibt es nicht mehr' : S.sel ? 'Lade …' : 'Kein Deal ausgewählt'),
      h('p', null, d ? d.missing : S.sel ? '' : 'Wähle links eine Anzeige. Mit j und k gehst du durch die Liste.'))));
    return;
  }

  const saved = d.status === 'saved' || d.status === 'contacted';
  const reasons = (good, title) => {
    const list = (d.reasons || []).filter(r => r.good === good);
    return list.length ? h('div', { class: `reasons ${good ? 'good' : 'careful'}` }, h('h3', null, title),
      h('ul', null, list.map(r => h('li', null, icon(good ? 'check' : 'alert'), h('span', null, r.text))))) : null;
  };
  const s = d.seller;
  const facts = s ? [
    ['Name', s.name], ['Dabei seit', s.since], ['Anzeigen', s.ads == null ? null : nf.format(s.ads)],
    ['Art', s.commercial ? 'Händler' : 'Privat'], ['Versand', d.shipping ? (d.direct_buy ? 'ja, Direkt kaufen' : 'ja') : 'nur Abholung'],
  ].filter(f => f[1]) : [];
  const url = safeAdUrl(d.url);

  box.replaceChildren(h('div', { class: 'insp-scroll' },
    back,
    h('figure', { class: 'photo' }, thumb(d, 'pic')),
    h('header', { class: 'hero', 'data-g': sheen(d) },
      h('h2', null, d.title),
      h('div', { class: 'hero-price' },
        h('span', { class: 'price' }, priceText(d)),
        d.vb && d.price != null ? h('span', { class: 'vb' }, 'VB') : null,
        d.old_price != null ? h('s', null, eur(d.old_price)) : null,
        d.off != null && !d.free ? h('span', { class: 'off' }, offText(d.off)) : null,
        null),
      h('p', { class: 'meta' },
        h('span', null, [d.plz, d.place].filter(Boolean).join(' ')),
        d.km != null ? h('span', null, `${nf.format(d.km)} km`) : null,
        timeEl(d.t))),
    d.risk_level === 'high' ? h('div', { class: 'alarm', role: 'alert' }, icon('alert'), h('div', null, h('b', null, 'Betrugsverdacht'), h('p', null, 'Nichts vorab überweisen. Nur abholen und bar oder mit Käuferschutz zahlen.'))) : null,
    d.gone ? h('p', { class: 'mk-note bad' }, icon('alert'), 'Die Anzeige ist nicht mehr online.') : null,
    rating(d),
    // what others ask says little once we know what this very model brings
    d.resale == null ? priceScale(d) : null,
    messageBlock(d),
    h('div', { class: 'secondary' },
      h('button', { type: 'button', class: 'btn', 'data-f': 'save', 'aria-pressed': String(saved), onclick: () => toggleSave(d) }, icon('bookmark'), saved ? 'Gemerkt' : 'Merken', h('kbd', null, 's')),
      h('button', { type: 'button', class: 'btn', 'data-f': 'hide', onclick: () => setStatus(d, 'hidden') }, icon('eyeoff'), 'Ausblenden', h('kbd', null, 'x')),
      url ? h('a', { class: 'btn', href: url, target: '_blank', rel: 'noopener noreferrer' }, icon('external'), 'Nur ansehen') : null),
    d.reasons?.length ? h('section', { class: 'why' }, reasons(true, 'Spricht dafür'), reasons(false, 'Pass auf')) : null,
    d.text ? h('section', null, h('h3', null, 'Aus der Anzeige'), h('p', { class: 'adtext' }, d.text)) : null,
    facts.length ? h('section', null, h('h3', null, 'Verkäufer'),
      h('dl', { class: 'facts' }, facts.map(([k, v]) => h('div', null, h('dt', null, k), h('dd', null, v)))),
      s.badges?.length ? h('p', { class: 'badges' }, s.badges.map(b => h('span', null, b))) : null) : null,
    d.similar?.length ? h('section', null, h('h3', null, 'Ähnliche Anzeigen'),
      h('ul', { class: 'similar' }, d.similar.map(x => h('li', null, h('span', null, x.title), h('b', null, x.price == null ? '' : eur(x.price)), timeEl(x.t))))) : null));
  box.firstElementChild.scrollTop = keep;
  if (focusLabel) $(`[data-f="${focusLabel}"]`, box)?.focus({ preventScroll: true });
}

let cameFromList = false;
function goBack() {
  if (cameFromList) history.back();
  else location.hash = '#/';
}

/* toast */
let toastTimer;
function toast(text, action) {
  const el = $('#toast');
  clearTimeout(toastTimer);
  el.replaceChildren(h('span', null, text), ...(action ? [h('button', { type: 'button', onclick: () => { el.hidden = true; action[1](); } }, action[0])] : []));
  // Inside the top layer while the dialog is open, otherwise it would sit behind the backdrop.
  ($('#dlg').open ? $('#dlg') : document.body).append(el);
  el.hidden = false;
  toastTimer = setTimeout(() => { el.hidden = true; }, action ? 6000 : 3000);
}

/* search dialog */
const form = $('#watchform');
const chips = { must: [], not: [] };
let editing = null, category = null, previewTimer, previewFor = '', previewData = null;

function renderChips(key) {
  const box = $(`[data-chips="${key}"]`);
  for (const c of $$('.chip', box)) c.remove();
  const input = $('input', box);
  for (const word of chips[key]) {
    input.before(h('button', { type: 'button', class: 'chip', 'aria-label': `${word} entfernen`, onclick: () => { chips[key].splice(chips[key].indexOf(word), 1); renderChips(key); input.focus(); } }, word, icon('x')));
  }
}
function addChip(key) {
  const input = $(`[data-chips="${key}"] input`);
  for (const word of input.value.split(',').map(s => s.trim()).filter(Boolean)) if (!chips[key].includes(word)) chips[key].push(word);
  input.value = '';
  renderChips(key);
}
for (const box of $$('[data-chips]')) {
  const key = box.dataset.chips;
  const input = $('input', box);
  input.addEventListener('keydown', e => {
    if ((e.key === 'Enter' || e.key === ',') && input.value.trim()) { e.preventDefault(); addChip(key); }
    else if (e.key === 'Backspace' && !input.value && chips[key].length) { chips[key].pop(); renderChips(key); }
  });
  input.addEventListener('blur', () => input.value.trim() && addChip(key));
}

function openDialog(watch, query) {
  editing = watch || null;
  form.reset();
  const f = form.elements;
  $('#dlg-title').textContent = watch ? 'Suche bearbeiten' : 'Neue Suche';
  $('#dlg-save').textContent = watch ? 'Speichern' : 'Suche starten';
  $('#del').hidden = !watch;
  $('#del [data-act="del"]').hidden = false;
  $('#del .confirm').hidden = true;
  $('#active-row').hidden = !watch;
  $('#dlg-err').textContent = '';
  $('#more').open = !!watch;
  f.query.value = watch?.query ?? query ?? '';
  f.name.value = watch?.name ?? '';
  f.wish.value = watch?.wish ?? '';
  f.price_min.value = watch?.price_min ?? '';
  f.price_max.value = watch?.price_max ?? '';
  f.year_min.value = watch?.year_min ?? '';
  const radius = watch ? watch.radius_km : S.data?.settings.radius_km ?? null;
  f.radius_km.value = radius ?? '';
  f.everywhere.checked = radius == null;
  f.radius_km.disabled = radius == null;
  for (const k of ['shipping', 'defects', 'commercial', 'active']) if (watch) f[k].checked = watch[k];
  if (watch) f.level.value = watch.level === 'alles' ? 'alles' : 'gut';
  chips.must = [...(watch?.must ?? [])];
  chips.not = [...(watch?.not ?? [])];
  renderChips('must');
  renderChips('not');
  category = watch?.category?.id ?? null;
  previewData = null;
  previewFor = watch?.query ?? '';
  clearTimeout(previewTimer);
  if (watch) showMarket({ ...watch.market, categories: watch.categories, samples: [] });
  else $('#preview').replaceChildren(h('p', { class: 'note' }, 'Ein paar Worte reichen. Enter startet die Suche.'));
  $('#dlg').showModal();
  if (query) schedulePreview();
  if (!watch || !mobile.matches) f.query.focus();
}

function schedulePreview() {
  clearTimeout(previewTimer);
  const q = form.elements.query.value.trim();
  if (q.length < 3 || q === previewFor) return;
  previewTimer = setTimeout(async () => {
    previewFor = q;
    category = null;
    $('#preview').replaceChildren(h('p', { class: 'note' }, 'Schaue auf den Markt …'));
    try {
      const data = await api('/api/preview', 'POST', { query: q });
      if (previewFor !== q) return;
      previewData = data;
      showMarket(data);
    } catch (e) {
      if (previewFor !== q) return;
      previewFor = '';
      $('#preview').replaceChildren(h('p', { class: 'formerr' }, `${e.message} Du kannst die Suche trotzdem starten.`));
    }
  }, 900);
}

function showMarket(p) {
  const box = $('#preview');
  if (p.median == null) return box.replaceChildren(h('p', { class: 'note' }, 'Noch keine Vergleichspreise. magpie lernt sie beim Suchen.'));
  // The preview has no histogram; spread the sample prices over a few bins instead.
  let hist = p.hist;
  const prices = (p.samples || []).map(s => s.price).filter(v => v != null);
  if (!hist && prices.length > 3) {
    const lo = Math.min(...prices), hi = Math.max(...prices), step = (hi - lo) / 12 || 1;
    hist = Array.from({ length: 12 }, (_, i) => ({ from: Math.round(lo + i * step), to: Math.round(lo + (i + 1) * step), n: 0 }));
    for (const v of prices) hist[Math.min(11, Math.floor((v - lo) / step))].n++;
  }
  const cats = p.categories || [];
  box.replaceChildren(...[
    h('div', { class: 'mk-top' },
      h('div', { class: 'mk-price' }, h('b', null, eur(p.median)), h('span', null, p.low != null ? `üblich ${eur(p.low)} bis ${eur(p.high)}` : 'Marktpreis'),
        h('span', null, p.total != null ? `${nf.format(p.total)} Anzeigen online` : `aus ${nf.format(p.n)} Anzeigen`)),
      hist?.length ? histogram({ ...p, hist }) : null),
    cats.length ? h('div', { class: 'cats', role: 'group', 'aria-label': 'Kategorie' },
      [{ id: null, name: 'Automatisch' }, ...cats].map(c => h('button', {
        type: 'button', class: 'chip', 'aria-pressed': String(c.id === category),
        onclick: e => { category = c.id; for (const b of e.currentTarget.parentNode.children) b.setAttribute('aria-pressed', String(b === e.currentTarget)); },
      }, c.name, c.n != null ? h('small', null, c.n) : null))) : null,
    p.samples?.length ? h('ul', { class: 'samples' }, p.samples.slice(0, 3).map(s => h('li', null, h('span', null, s.title), h('b', null, s.price == null ? '' : eur(s.price))))) : null,
  ].filter(Boolean));
}

const num = v => v === '' ? null : Math.round(+v);

async function saveWatch(body) {
  const w = await api(editing ? `/api/watches/${editing.id}` : '/api/watches', editing ? 'PUT' : 'POST', body);
  S.data = await api('/api/state');
  return w?.id ?? editing?.id;
}

form.addEventListener('submit', async e => {
  e.preventDefault();
  const f = form.elements;
  addChip('must');
  addChip('not');
  const query = f.query.value.trim();
  if (!query) { $('#dlg-err').textContent = 'Gib ein, wonach du suchst.'; return f.query.focus(); }
  const body = {
    query, must: chips.must, not: chips.not,
    price_min: num(f.price_min.value), price_max: num(f.price_max.value), year_min: num(f.year_min.value),
    radius_km: f.everywhere.checked ? null : num(f.radius_km.value),
    shipping: f.shipping.checked, defects: f.defects.checked, commercial: f.commercial.checked,
    level: f.level.value, category, wish: f.wish.value.trim(),
  };
  const name = f.name.value.trim();
  if (name) body.name = name;
  if (editing) body.active = f.active.checked;
  const btn = $('#dlg-save');
  btn.disabled = true;
  try {
    const id = await saveWatch(body);
    $('#dlg').close();
    toast(editing ? 'Gespeichert' : 'Suche läuft');
    S.deals = null;
    if (location.hash === `#/w/${id}`) applyRoute();
    else location.hash = `#/w/${id}`;
  } catch (err) {
    $('#dlg-err').textContent = err.message;
  } finally {
    btn.disabled = false;
  }
});
form.elements.query.addEventListener('input', schedulePreview);
form.elements.everywhere.addEventListener('change', e => { form.elements.radius_km.disabled = e.target.checked; });
$('#dlg').addEventListener('close', () => { clearTimeout(previewTimer); previewFor = ''; });

async function watchCall(method, path, body, done) {
  try {
    await api(path, method, body);
    S.data = await api('/api/state');
    renderChrome();
    if (done) toast(done);
  } catch (e) {
    toast(e.message);
  }
}

$('#first').addEventListener('submit', async e => {
  e.preventDefault();
  const query = $('#first-q').value.trim();
  if (!query) return $('#first-q').focus();
  editing = null;
  try {
    const id = await saveWatch({ query });
    location.hash = `#/w/${id}`;
  } catch (err) {
    $('#first-err').textContent = err.message;
  }
});

/* settings */
const settings = $('#settings');
function fillSettings() {
  const c = S.data.settings;
  const f = settings.elements;
  for (const k of ['plz', 'radius_km', 'name', 'pickup']) f[k].value = c[k] ?? '';
  f.ai.value = S.data.ai?.able ? c.ai : 'off';
  f.push.checked = c.push;
  f.quiet.checked = !!c.quiet;
  f.from.value = c.quiet?.from ?? 23;
  f.to.value = c.quiet?.to ?? 7;
  $('#quiet-times').hidden = !c.quiet;
  $('#settings-err').textContent = '';
  $('#test-result').textContent = '';
  renderAccount();
  loadAccount();
}
settings.elements.quiet.addEventListener('change', e => { $('#quiet-times').hidden = !e.target.checked; });
settings.addEventListener('submit', async e => {
  e.preventDefault();
  const f = settings.elements;
  const plz = f.plz.value.trim();
  if (plz && !/^\d{5}$/.test(plz)) { $('#settings-err').textContent = 'Die PLZ hat fünf Ziffern.'; return f.plz.focus(); }
  try {
    await api('/api/settings', 'PUT', {
      plz, radius_km: num(f.radius_km.value), name: f.name.value.trim(), pickup: f.pickup.value.trim(), push: f.push.checked,
      ...(S.data.ai?.able && f.ai.value && { ai: f.ai.value }),
      quiet: f.quiet.checked ? { from: num(f.from.value) ?? 23, to: num(f.to.value) ?? 7 } : null,
    });
    S.data = await api('/api/state');
    $('#settings-err').textContent = '';
    renderAi();
    toast('Gespeichert');
  } catch (err) {
    $('#settings-err').textContent = err.message;
  }
});

/* events */
function setFilter(v) {
  S.filter = v;
  if ($('#filter').value !== v) $('#filter').value = v;
  renderList();
}
function setScope(scope) {
  if (scope === S.scope) return;
  S.scope = scope;
  S.deals = null; S.sel = null;
  S.fresh.clear(); S.unseen.clear();
  $('#list').replaceChildren();
  $('#scroll').scrollTop = 0;
  renderHead();
  renderList();
  loadDeals();
}

const ACTIONS = {
  new: () => openDialog(null),
  edit: () => openDialog(watchById(S.base.id)),
  close: () => $('#dlg').close(),
  scan: () => watchCall('POST', `/api/watches/${S.base.id}/scan`, undefined, 'Schaue jetzt nach'),
  pause: () => {
    const w = watchById(S.base.id);
    watchCall('PUT', `/api/watches/${w.id}`, { active: !w.active }, w.active ? 'Pausiert' : 'Läuft wieder');
  },
  del: () => { $('#del [data-act="del"]').hidden = true; $('#del .confirm').hidden = false; $('#del [data-act="del-no"]').focus(); },
  'del-no': () => { $('#del [data-act="del"]').hidden = false; $('#del .confirm').hidden = true; },
  'del-yes': async () => {
    try {
      await api(`/api/watches/${editing.id}`, 'DELETE');
      S.data = await api('/api/state');
      $('#dlg').close();
      toast('Suche gelöscht');
      if (location.hash === '#/') applyRoute();
      else location.hash = '#/';
    } catch (e) {
      $('#dlg-err').textContent = e.message;
    }
  },
  login: async () => {
    // opened within the click, or the browser takes it for an advert
    const tab = window.open('', '_blank');
    $('#account-state').textContent = 'Der Browser auf dem Server startet …';
    try {
      const r = await api('/api/account/login', 'POST', {}, 90000);
      const to = `${r.secure ? 'https' : 'http'}://${location.hostname}:${r.port}${r.path}`;
      if (tab) { tab.opener = null; tab.location = to; } else location.href = to;
    } catch (e) {
      tab?.close();
      $('#account-state').textContent = e.message;
      return;
    }
    loadAccount();
  },
  logout: async () => {
    try {
      await api('/api/account/logout', 'POST', {}, 60000);
      toast('Abgemeldet');
    } catch (e) { toast(e.message); }
    loadAccount();
  },
  test: async () => {
    const out = $('#test-result');
    out.textContent = 'Sende …';
    try { out.textContent = (await api('/api/test', 'POST', {})).line; } catch (e) { out.textContent = e.message; }
  },
};

document.addEventListener('click', e => {
  const act = e.target.closest('[data-act]');
  if (act) return ACTIONS[act.dataset.act]?.();
  const scope = e.target.closest('[data-scope]');
  if (scope) return setScope(scope.dataset.scope);
  const order = e.target.closest('[data-order]');
  if (order) {
    S.order = order.dataset.order;
    localStorage.setItem('order', S.order);
    renderHead();
    $('#scroll').scrollTop = 0;
    renderList();
    // the server has more than one list can hold: the best ones may be others than the newest
    return loadDeals();
  }
  const example = e.target.closest('[data-example]');
  if (example) return openDialog(null, example.dataset.example);
  const a = e.target.closest('#list .row, #top3 .best');
  if (a) {
    S.unseen.delete(+a.dataset.id);
    updatePill();
    if (mobile.matches) { cameFromList = true; return; }
    if (e.ctrlKey || e.metaKey || e.shiftKey) return;
    e.preventDefault();
    select(+a.dataset.id);
  }
});

$('#filter').addEventListener('input', e => setFilter(e.target.value));
$('#newpill').addEventListener('click', () => {
  S.unseen.clear();
  updatePill();
  $('#scroll').scrollTo({ top: 0, behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
});
$('#scroll').addEventListener('scroll', () => {
  if ($('#scroll').scrollTop < 8 && S.unseen.size) { S.unseen.clear(); updatePill(); }
}, { passive: true });

// The sheen follows the pointer, like light catching a feather.
$('#list').addEventListener('pointermove', e => {
  const a = e.target.closest('.row[data-g="krass"], .row[data-g="gut"]');
  if (a) a.style.setProperty('--lx', `${e.clientX - a.getBoundingClientRect().left}px`);
}, { passive: true });

document.addEventListener('keydown', e => {
  if (e.ctrlKey || e.metaKey || e.altKey || $('#dlg').open) return;
  const t = e.target;
  if (t.matches('input, textarea, select')) {
    if (e.key === 'Escape' || (e.key === 'Enter' && t.id === 'filter')) { if (e.key === 'Escape' && t.id === 'filter') setFilter(''); t.blur(); }
    return;
  }
  if (e.key === 'n') { e.preventDefault(); return openDialog(null); }
  if (S.base.v === 'settings') return;
  if (e.key === '/') { e.preventDefault(); return $('#filter').focus(); }
  if (e.key === 'Escape' && S.detail && mobile.matches) return goBack();
  const list = S.filter ? visible() : [...S.top, ...visible()];
  const i = list.findIndex(d => d.id === S.sel);
  const move = { j: 1, ArrowDown: 1, k: -1, ArrowUp: -1 }[e.key];
  if (move) {
    if (!list.length) return;
    e.preventDefault();
    const next = list[i < 0 ? 0 : Math.min(list.length - 1, Math.max(0, i + move))];
    return select(next.id, true);
  }
  const d = current();
  if (!d || d.missing) return;
  // Enter on a focused button or link keeps its normal meaning.
  if (e.key === 'Enter' && (!t.closest('a, button, summary') || t.closest('#list .row, #top3 .best'))) { e.preventDefault(); openAd(d); }
  else if (e.key === 's') toggleSave(d);
  else if (e.key === 'x') setStatus(d, 'hidden');
  else if (e.key === 'c') copyOnly(d);
});

loadAccount();
// back from the login window
document.addEventListener('visibilitychange', () => { if (!document.hidden) loadAccount(); });
setInterval(() => { if (!document.hidden && S.account?.window) loadAccount(); }, 4000);
for (const slot of $$('i[data-icon]')) slot.replaceWith(icon(slot.dataset.icon));
addEventListener('hashchange', () => { applyRoute(); });
mobile.addEventListener('change', () => { renderList(); renderInspector(); });
document.addEventListener('visibilitychange', visibility);
visibility();
