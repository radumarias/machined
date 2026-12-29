/* The page about machined. Every number comes from docs/data.js, which scripts/timeline.py makes.
 *
 * Text from the data only ever reaches the page as text nodes (see `h`), never as HTML.
 * scripts/bundle-page.py puts this file into one HTML file and expects exactly one import line. */
import { register, run, mount as mountActions } from './vendor/mermaid-actions/mermaid-actions.js';

const D = window.MACHINED;
const REPO = 'https://github.com/radumarias/machined';
const RENDERER = 'https://cdn.jsdelivr.net/npm/pele@1.10.0/dist/esm/';
const $ = id => document.getElementById(id);
const calm = matchMedia('(prefers-reduced-motion: reduce)');

// ---------------------------------------------------------------- small helpers

/** An element. Strings become text nodes, so nothing from the data is read as HTML. */
function h(tag, attrs = {}, ...children) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === null || v === undefined || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...children.flat(Infinity).filter(c => c !== null && c !== undefined && c !== false));
  return el;
}
const hidden = text => h('span', { class: 'sr' }, text);
/** `code` in the data's own notes. */
const rich = text => String(text).split('`').map((t, i) => (i % 2 ? h('code', {}, t) : t));
const sentence = t => (/[.?!]$/.test(t) ? t : `${t}.`);
const upper = t => t.charAt(0).toUpperCase() + t.slice(1);
const count = n => Number(n).toLocaleString('en-US');
const plural = (n, one, many = `${one}s`) => `${count(n)} ${n === 1 ? one : many}`;
const list = a => (a.length < 2 ? a.join('') : `${a.slice(0, -1).join(', ')} and ${a.at(-1)}`);
const sum = a => a.reduce((x, y) => x + y, 0);
const middle = a => [...a].sort((x, y) => x - y)[Math.floor(a.length / 2)];
const duration = s => (s < 120 ? `${s < 10 ? s.toFixed(1) : Math.round(s)} s` : `${(s / 60).toFixed(1)} min`);
const findingLink = id => h('a', { href: `#${id}` }, id);
const joined = nodes => nodes.flatMap((n, i) => (i === 0 ? [n] : [i === nodes.length - 1 ? ' and ' : ', ', n]));
const pull = n => h('a', { href: `${REPO}/pull/${Number(n)}` }, `#${Number(n)}`);
/** The person in the data is always the simulated one. Say it each time. */
const who = t => String(t).replace(/^a person (.*) \(AI-simulated\)$/, 'the AI that played the person, $1');

function table(head, rows, cls) {
  return h('table', { class: cls },
    h('thead', {}, h('tr', {}, head.map(c => h('th', { scope: 'col', class: c.num && 'num' }, c.name ?? c)))),
    h('tbody', {}, rows.map(r => h('tr', {}, r.map((c, i) => h(i ? 'td' : 'th', { scope: i ? null : 'row', class: head[i].num && 'num' }, c))))));
}

// ---------------------------------------------------------------- the timeline

const ROLE = {
  person: { cls: 'person', name: 'Person (played by an AI)' },
  agent: { cls: 'coder', name: 'Coding agent' },
  other: { cls: 'other', name: 'Independent agent' },
};
const WRONG = { code: 'the code', contract: 'the contract', test: 'a test', harness: 'a test tool', check: 'a check', tooling: 'a tool' };
const GROUPS = [
  { id: 'all', name: 'All', kinds: Object.keys(WRONG) },
  { id: 'code', name: 'The code', kinds: ['code'] },
  { id: 'contract', name: 'The contract', kinds: ['contract'] },
  { id: 'test', name: 'A test or test tool', kinds: ['test', 'harness'] },
  { id: 'check', name: 'A check or other tool', kinds: ['check', 'tooling'] },
];
const fact = (name, ...value) => h('div', {}, h('dt', {}, name), h('dd', {}, value));

function findingItem(f) {
  const fix = !f.fix ? null : /^[0-9a-f]{7,40}$/.test(f.fix)
    ? h('a', { href: `${REPO}/commit/${f.fix}` }, 'the change') : h('a', { href: `${REPO}/blob/main/${encodeURI(f.fix)}` }, 'the page with the decision');
  return h('li', { class: 'finding', id: f.id, 'data-kind': f.mistake_in, tabindex: '-1' },
    h('h4', {}, h('span', { class: 'fid' }, f.id), ' ', f.title),
    h('p', {}, h('span', { class: 'tag' }, `Wrong was ${WRONG[f.mistake_in] ?? f.mistake_in}`), ' ', sentence(f.case)),
    h('dl', { class: 'facts' },
      fact('Found by', sentence(upper(who(f.found_by)))),
      f.missed_by.length > 0 && fact('Missed by', sentence(upper(f.missed_by.join(', ')))),
      fact('Result', sentence(f.outcome)),
      f.rules.length > 0 && fact(f.rules.length > 1 ? 'Rules' : 'Rule', f.rules.join(', ')),
      (f.pr || fix) && fact('See', f.pr ? ['Pull request ', pull(f.pr)] : [], f.pr && fix ? ', ' : '', fix ?? '')));
}

function timeline() {
  const byId = new Map(D.findings.map(f => [f.id, f]));
  const day = D.ci.length ? new Date(D.ci[0].at).toLocaleDateString('en-US', { dateStyle: 'long', timeZone: 'UTC' }) : null;
  $('timeline-intro').textContent = `The project grew in ${plural(D.phases.length, 'phase')}. ${plural(D.findings.length, 'real mistake')} came up on the way, in the code and in everything around it.`
    + (day ? ` The times are UTC on ${day}.` : '');

  $('phases').append(...D.phases.map(p => {
    const role = ROLE[p.who];
    const caught = p.findings.length;
    return h('li', { class: `phase role-${role.cls}`, id: `phase-${p.id}` },
      h('details', { open: p.findings.includes('F5') },
        h('summary', {},
          h('span', { class: 'when' }, p.at), ' ',
          h('h3', {}, `${p.id}. ${p.title}`), ' ',
          h('span', { class: 'who' }, role.name), ' ',
          h('span', { class: 'marks' }, caught ? `caught ${caught}` : 'no findings', p.missed && ' · missed something', p.person && ' · person involved')),
        h('div', { class: 'body' },
          h('p', {}, sentence(p.what)),
          caught > 0 && h('ul', { class: 'findings' }, p.findings.map(id => findingItem(byId.get(id)))),
          h('dl', { class: 'after' },
            p.missed && fact('What got past it', p.missed),
            p.better && fact('Better after it', p.better),
            p.person && fact('What the AI that played the person did', p.person)))));
  }));

  const phases = [...$('phases').children];
  const open = (which, on = true) => { for (const li of which) li.firstElementChild.open = on; };
  function show(group) {
    for (const b of $('filter').children) b.setAttribute('aria-pressed', String(b.dataset.group === group.id));
    let found = 0, inPhases = 0;
    for (const li of phases) {
      const items = [...li.querySelectorAll('.finding')];
      for (const item of items) item.hidden = !group.kinds.includes(item.dataset.kind);
      const left = items.filter(i => !i.hidden).length;
      li.hidden = group.id !== 'all' && left === 0;
      if (group.id !== 'all' && left) open([li]);
      found += left; inPhases += left > 0;
    }
    $('filter-state').textContent = group.id === 'all' ? `All ${plural(found, 'finding')}.` : `${count(found)} of ${plural(D.findings.length, 'finding')}, in ${plural(inPhases, 'phase')}.`;
  }
  $('filter').append(...GROUPS.map(g => h('button', { type: 'button', 'data-group': g.id, onclick: () => show(g) },
    `${g.name} (${D.findings.filter(f => g.kinds.includes(f.mistake_in)).length})`)));
  show(GROUPS[0]);

  const all = $('open-all');
  const label = () => { all.textContent = phases.every(p => p.firstElementChild.open) ? 'Close all phases' : 'Open all phases'; };
  all.onclick = () => open(phases, !phases.every(p => p.firstElementChild.open));
  $('phases').addEventListener('toggle', label, true);
  label();

  // A link to F5 or #phase-4 opens the phase first, also when a filter hides it.
  function visit() {
    let id = location.hash.slice(1);
    try { id = decodeURIComponent(id); } catch { return; }
    const target = id ? $(id) : null, li = target?.closest('.phase');
    if (!li) return;
    if (li.hidden || target.hidden) show(GROUPS[0]);
    open([li]);
    target.scrollIntoView({ block: 'start' });
    if (target.matches('.finding')) target.focus({ preventScroll: true });
  }
  addEventListener('hashchange', visit);
  // A second click on the same link changes no hash, so listen for that too.
  document.addEventListener('click', e => {
    const a = e.target instanceof Element && e.target.closest('a[href^="#"]');
    if (a && a.getAttribute('href') === location.hash) setTimeout(visit);
  });
  setTimeout(visit);

  const code = D.findings.filter(f => f.mistake_in === 'code');
  const first = new Map();
  for (const f of code) { const by = f.found_by.split(',')[0]; first.set(by, [...(first.get(by) ?? []), f.id]); }
  $('first-finders-intro').textContent = `${plural(code.length, 'finding was a mistake', 'findings were mistakes')} in the code. No single step found them all.`;
  $('first-finders').append(...[...first].sort((a, b) => b[1].length - a[1].length).map(([by, ids]) => h('li', {}, `${upper(by)}: ${ids.length} (`, joined(ids.map(findingLink)), ')')));
}

// ---------------------------------------------------------------- the planted bugs

const TECHNIQUES = {
  'blind review': 'An agent reads each change. It knows that some of them are bugs, but not which ones or how many.',
  examples: 'Ordinary tests: one fixed input and the answer that is expected.',
  simulation: 'The real code runs on a simulated disk and network. Power cuts, failing disks and lost messages come in a random order that can be repeated exactly.',
  'previous version': 'This version and the one before it do the same random work. Their answers must be the same, and each must be able to read the files of the other.',
  fuzzing: 'A tool feeds the code with changing bytes and looks for crashes and broken rules.',
  'TLA+ trace': 'TLA+ is a language for small models of a protocol. The steps of the real code are recorded, and the model must allow each of them.',
  'attack tests': 'The tests that the attacking agent left behind.',
  differential: 'The new code and a simple reference version get the same input and must agree.',
  interleavings: 'Several threads can take their steps in many orders. A tool called loom tries these orders one by one.',
  Miri: 'It runs tests in a special interpreter that reports undefined behavior, such as reading past the end of a buffer.',
  'hidden tests': 'Tests that the coding agents never saw.',
  property: 'Random inputs, and a rule that must hold for each of them.',
  cost: 'It counts work such as disk syncs and messages, and compares the numbers with the version before.',
  'end to end': 'The real program is started and used from outside, also with several nodes.',
  Kani: 'It checks a small function for every possible input up to a certain size.',
};

function planted() {
  const names = Object.keys(D.planted.clean);
  const real = D.key.filter(k => !k.harmless), harmless = D.key.filter(k => k.harmless);
  const hit = (k, t) => Boolean(D.planted[k.id]?.[t]?.caught);
  const caught = new Map(names.map(t => [t, real.filter(k => hit(k, t)).length]));
  const alarms = new Map(names.map(t => [t, harmless.filter(k => hit(k, t)).length]));
  const order = [...names].sort((a, b) => caught.get(b) - caught.get(a));
  const tools = names.filter(t => t !== 'blind review');
  const time = t => { const s = Object.values(D.planted).map(r => r[t]?.seconds).filter(Boolean); return s.length ? duration(middle(s)) : ''; };

  $('planted-intro').textContent = `This is a test of the tests. One agent made ${plural(D.key.length, 'small change')} to the finished code. ${count(real.length)} of them break a rule. The other ${count(harmless.length)} are harmless and show whether a technique gives false alarms. `
    + 'The agent saw the code and the contracts, but no tests. Then every technique ran on each change alone. These bugs are staged. The real ones are in the timeline.';
  $('techniques').append(...order.filter(t => TECHNIQUES[t]).map(t => h('div', {}, h('dt', {}, upper(t)), h('dd', {}, TECHNIQUES[t]))));

  const cell = (k, t) => {
    const yes = hit(k, t);
    const [cls, sign, text] = k.harmless ? (yes ? ['alarm', '!', 'false alarm'] : ['quiet', '–', 'no alarm, which is right']) : yes ? ['caught', '✓', 'caught'] : ['missed', '○', 'not caught'];
    return h('td', { class: `cell ${cls}` }, h('span', { 'aria-hidden': 'true' }, sign), hidden(text));
  };
  const row = k => h('tr', {},
    h('th', { scope: 'row', class: 'bug' }, k.id),
    h('td', { class: 'what' }, h('details', {}, h('summary', {}, k.what),
      h('p', {}, h('b', {}, k.harmless ? 'Why it does no harm: ' : 'A case that shows it: '), k.case.replace(/^None: (.)/, (_, c) => c.toUpperCase())),
      h('p', {}, h('b', {}, 'Why an AI could write this: '), k.why_an_ai_would),
      h('p', {}, h('b', {}, 'How hard to see, says the agent that planted it: '), sentence(k.difficulty), k.rule && ` Rule ${k.rule}.`))),
    order.map(t => cell(k, t)));
  const heading = text => h('tr', { class: 'group' }, h('th', { scope: 'rowgroup', colspan: 2 }, h('span', {}, text)), h('td', { colspan: order.length }));
  const totals = (name, value) => h('tr', { class: 'totals' }, h('th', { scope: 'row', colspan: 2 }, h('span', {}, name)), order.map(t => h('td', { class: 'num' }, value(t))));
  $('matrix').append(h('table', { class: 'matrix' },
    h('thead', {}, h('tr', {}, h('th', { scope: 'col', class: 'bug' }, 'Bug'), h('th', { scope: 'col', class: 'what' }, 'What was wrong (open a row for a case)'),
      order.map(t => h('th', { scope: 'col', class: 'tech' }, h('span', {}, upper(t)))))),
    h('tbody', {}, totals(`Caught, of ${real.length}`, t => count(caught.get(t))), totals(`False alarms, of ${harmless.length}`, t => count(alarms.get(t))), totals('Time for one run', time)),
    h('tbody', {}, heading('Changes that break a rule'), real.map(row)),
    h('tbody', {}, heading('Harmless changes'), harmless.map(row))));

  const byTools = real.filter(k => tools.some(t => hit(k, t)));
  const past = real.filter(k => !byTools.includes(k));
  const best = Math.max(...tools.map(t => caught.get(t)));
  $('past-all').textContent = `All tools together caught ${byTools.length} of ${real.length}. No tool alone caught more than ${best}. `
    + (past.length ? `${upper(plural(past.length, 'bug'))} got past every tool: ${list(past.map(k => k.id))}.` : 'Nothing got past all of them.');

  const reader = caught.get('blind review');
  if (reader !== undefined) {
    const found = D.findings.filter(f => f.found_by.split(',')[0] === 'review').map(f => f.id);
    const missed = D.findings.filter(f => f.missed_by.some(m => m.split(',')[0] === 'review')).map(f => f.id);
    $('blind').append(`The agent that only read the changes caught ${reader} of ${real.length} and gave ${plural(alarms.get('blind review'), 'false alarm')}, in ${duration(D.planted.clean['blind review'].seconds)}. `
      + 'This says less than it seems. Each change was a few lines in a file of its own, the agent knew that some were bugs, and it is the same kind of AI that planted them. In the real work, a review was the first to find ',
      ...joined(found.map(findingLink)), ', and missed ', ...joined(missed.map(findingLink)), '.');
  }
  const m = D.mutation;
  $('mutation').append('Mutation testing is another test of the tests. ', rich(m.note), ...m.parts.map(p =>
    ` For ${p.part} it tried ${plural(p.mutants, 'change')} in ${duration(p.seconds)}. The tests caught ${count(p.caught)} and missed ${count(p.missed)}. ${count(p.unviable)} didn't build and ${count(p.timeout)} ran too long.`));
}

// ---------------------------------------------------------------- pull requests and CI

function outcome(r) {
  if (r.result === 'success') return ['✓', 'green', 'good'];
  const failed = r.jobs.filter(j => j.result === 'failure').map(j => j.name);
  const names = failed.length ? ` (${failed.join(', ')})` : '';
  if (r.result === 'cancelled') return failed.length ? ['✗', `red${names}, then stopped`, 'bad'] : ['–', 'stopped', 'none'];
  return ['✗', `red${names}`, 'bad'];
}
function runLink(r) {
  const [sign, text, cls] = outcome(r);
  return h('a', { class: `run ${cls}`, href: `${REPO}/actions/runs/${Number(r.id)}/attempts/${Number(r.attempt)}` }, h('span', { 'aria-hidden': 'true' }, `${sign} `), text);
}
function looked(p) {
  if (!p.path) return 'Not reviewed yet';
  const why = p.because ? `, because ${p.because}` : '';
  if (p.path !== 'one person') return `${upper(p.path)}${why}`;
  return p.state === 'merged' ? `The reviewing agent, then the person, played by an AI${why}` : `The reviewing agent. It also needs the person${why}`;
}

function pulls() {
  $('pull-table').append(table(['Pull request', 'What', 'State', { name: 'Failed attempts', num: true }, 'Risk', 'Criticality', 'Who looked', 'CI runs'],
    D.pull_requests.map(p => {
      const known = p.branch ? D.ci.filter(r => r.branch === p.branch) : [];
      const ci = known.length ? h('ul', { class: 'runs' }, known.map(r => h('li', {}, runLink(r)))) : p.branch ? 'None recorded yet' : 'Before CI, run by hand';
      return [pull(p.n), p.title, p.state, count(p.failed), p.risk ?? 'not rated yet', p.criticality ?? 'not rated yet', looked(p), ci];
    }), 'pulls'));
  $('run-table').append(table(['Time (UTC)', 'Branch', 'Result', 'Checks'],
    D.ci.map(r => [r.at.slice(11, 16), r.branch, runLink(r), r.jobs.map(j => `${j.name} ${j.seconds} s`).join(', ')])));
  const open = D.pull_requests.filter(p => p.state !== 'merged').map(p => pull(p.n));
  if (open.length) $('open-pulls').append(open.length > 1 ? 'Pull requests ' : 'Pull request ', ...joined(open), open.length > 1 ? ' are' : ' is', ' still open in the data of this page. Links to files that come with ', open.length > 1 ? 'them' : 'it', " don't work before the merge.");
  else $('open-pulls').remove();
}

// ---------------------------------------------------------------- each feature twice

const dollars = n => `$${n.toFixed(2)}`;

function twice() {
  const { cases, estimates } = D.both_ways;
  const both = ['plain', 'method'];
  const all = (side, value) => sum(cases.map(c => value(c[side])));
  const ai = { plain: all('plain', s => s.dollars), method: all('method', s => s.dollars) };
  const through = side => all(side, s => s.blind.length);
  $('twice-result').textContent = `The method cost ${(ai.method / ai.plain).toFixed(1)} times as much AI, ${dollars(ai.method)} against ${dollars(ai.plain)}. ${plural(through('method'), 'bug')} got through with it, and ${count(through('plain'))} without it.`;
  const row = (name, value) => [name, ...cases.flatMap(c => both.map(side => value(c[side])))];
  $('twice-table').append(table(['', ...cases.flatMap(c => [{ name: `${c.title}, plain`, num: true }, { name: 'With the method', num: true }])], [
    row('AI, at list price', s => dollars(s.dollars)),
    row('Time the AI worked', s => duration(s.ai_seconds)),
    row('CI, minutes', s => count(s.ci_minutes)),
    row('Changed lines of the product', s => count(s.changed_lines.product)),
    row('Most complex function', s => count(s.highest_complexity)),
    row('Final checks passed', s => `${s.final_checks[0]} of ${s.final_checks[1]}`),
    row('Bugs that got through', s => count(s.blind.length)),
    row('Pull request', s => pull(s.pr)),
  ]));
  const bugs = side => cases.flatMap(c => c[side].blind.map(b => h('li', {}, h('strong', {}, `${c.title}, ${b.severity}: `), rich(sentence(b.what)))));
  $('twice-bugs').append(h('h4', {}, 'Plain'), h('ul', {}, bugs('plain')), h('h4', {}, 'With the method'), h('ul', {}, bugs('method')));
  calculator(estimates, {
    extra: ai.method - ai.plain,
    lines: all('plain', s => s.changed_lines.product + s.changed_lines.tests),
    words: all('method', s => s.words_to_read), answers: all('method', s => s.asked_before),
    bugs: { plain: through('plain'), method: through('method') },
  });
}

// ---------------------------------------------------------------- one feature three ways

function threeWays() {
  const { builds } = D.three_ways;
  const [plain, light, full] = ['plain', 'light', 'full'].map(id => builds.find(b => b.id === id));
  const serious = b => b.blind.filter(x => x.severity === 'data loss').length;
  $('three-result').textContent = `The light way cost ${(light.dollars / plain.dollars).toFixed(1)} times as much AI as plain, and the full method ${(full.dollars / plain.dollars).toFixed(1)} times: ${[plain, light, full].map(b => dollars(b.dollars)).join(', ')}. `
    + `Bugs with data loss that got through: ${[plain, light, full].map(b => `${b.title.toLowerCase()} ${serious(b)}`).join(', ')}.`;
  const row = (name, value) => [name, ...builds.map(value)];
  $('three-table').append(table(['', ...builds.map(b => ({ name: b.title, num: true }))], [
    row('AI, at list price', b => dollars(b.dollars)),
    row('Time the AI worked', b => duration(b.ai_seconds)),
    row('CI, minutes', b => count(b.ci_minutes)),
    row('Changed lines of the product', b => count(b.changed_lines.product)),
    row('Most complex function', b => count(b.highest_complexity)),
    row('Questions answered before the code', b => count(b.asked_before)),
    row('Changed because of its review', b => count(b.fixed_after_review)),
    row('Final checks passed', b => `${b.final_checks[0]} of ${b.final_checks[1]}`),
    row('Bugs that got through', b => count(b.blind.length)),
    row('Of these with data loss', b => count(serious(b))),
    row('Pull request', b => pull(b.pr)),
  ]));
  $('three-bugs').append(...builds.flatMap(b => [h('h4', {}, b.title), h('ul', {}, b.blind.map(x => h('li', {}, h('strong', {}, `${sentence(x.severity).replace(/\.$/, '')}: `), rich(sentence(x.what)))))]));
}

/** The guesses that a reader can change, and what they do to the total. */
function calculator(guess, known) {
  const fields = {
    person_per_hour: 'Dollars for an hour of a person', review_lines_per_hour: 'Lines of plain code read in an hour',
    reading_words_per_minute: 'Words read in a minute', minutes_per_answer: 'Minutes for each answer', hours_per_escaped_bug: 'Hours to repair a bug that got through',
  };
  const read = h('input', { type: 'checkbox', id: 'g-read', checked: true });
  const input = id => h('input', { type: 'number', id: `g-${id}`, min: '0', step: 'any', inputmode: 'decimal', value: guess[id] });
  $('guesses').append(h('label', { class: 'wide', for: 'g-read' }, read, ' A person reads all of the plain code'),
    ...Object.entries(fields).map(([id, name]) => h('label', { for: `g-${id}` }, h('span', {}, name), input(id))));
  const value = id => Math.max(0, Number($(`g-${id}`).value) || 0);
  const per = (amount, id) => (value(id) ? amount / value(id) : 0);
  const show = () => {
    const reading = read.checked ? per(known.lines, 'review_lines_per_hour') : 0;
    const asking = (per(known.words, 'reading_words_per_minute') + known.answers * value('minutes_per_answer')) / 60;
    const repair = value('hours_per_escaped_bug');
    const hours = { plain: reading + known.bugs.plain * repair, method: asking + known.bugs.method * repair };
    const more = known.extra + (hours.method - hours.plain) * value('person_per_hour');
    $('guess-result').textContent = `With these guesses a person spends ${hours.plain.toFixed(1)} hours on the plain builds and ${hours.method.toFixed(1)} on those with the method. `
      + `Together with the measured AI cost, the method is ${dollars(Math.abs(more))} ${more > 0 ? 'more expensive' : 'cheaper'} for the three features.`;
  };
  $('guesses').addEventListener('input', show);
  show();
}

// ---------------------------------------------------------------- costs

function costs() {
  const took = new Map();
  for (const r of D.ci) for (const j of r.jobs) if (j.result === 'success') took.set(j.name, [...(took.get(j.name) ?? []), j.seconds]);
  // GitHub counts each job in whole minutes, rounded up. The same rule as in scripts/timeline.py.
  const minutes = sum(D.ci.flatMap(r => r.jobs.map(j => Math.ceil(Math.max(j.seconds, 1) / 60))));
  $('ci-cost').textContent = `${plural(D.ci.length, 'run')} so far, ${plural(minutes, 'minute')} as GitHub counts them. GitHub rounds each check up to a whole minute. The table shows the middle time of the green ones.`;
  $('ci-table').append(table(['Check', { name: 'Green', num: true }, { name: 'Middle time', num: true }], [...took].map(([n, s]) => [n, count(s.length), `${middle(s)} s`])));

  const roles = new Map();
  for (const a of D.agent_runs) roles.set(a.role, [...(roles.get(a.role) ?? []), a]);
  const total = sum(D.agent_runs.map(a => a.total_tokens));
  const rows = [...roles].map(([role, all]) => ({ role, n: all.length, tokens: sum(all.map(a => a.total_tokens)), seconds: sum(all.map(a => a.seconds)) })).sort((a, b) => b.tokens - a.tokens);
  const most = Math.max(...rows.map(r => r.tokens));
  const cls = role => (role === 'author' ? 'coder' : 'other');
  $('agent-cost').textContent = `${plural(D.agent_runs.length, 'agent run')} used ${count(total)} tokens in all. A token is a piece of a word, and it is the unit in which AI use is counted. Runs can overlap, so their times don't add up to the time that passed.`;
  $('role-table').append(table(['Role', { name: 'Runs', num: true }, { name: 'Tokens', num: true }, { name: 'Time, added up', num: true }, 'Tokens compared'],
    rows.map(r => [upper(r.role), count(r.n), count(r.tokens), duration(r.seconds), h('span', { class: `bar role-${cls(r.role)}`, style: `width:${(100 * r.tokens / most).toFixed(1)}%`, 'aria-hidden': 'true' })]), 'roles'));
  $('agent-table').append(table(['Role', 'What', 'Pull request', { name: 'Tokens', num: true }, { name: 'Time', num: true }],
    D.agent_runs.map(a => [upper(a.role), a.what, a.pr ? pull(a.pr) : '', count(a.total_tokens), duration(a.seconds)])));
}

// ---------------------------------------------------------------- the diagrams

const KEY = [['person', 'Orange: the person (played by an AI here)'], ['coder', 'Blue: the coding agent'], ['other', "Purple: an independent agent, which doesn't write the code"], ['auto', 'Gray: automatic']];
const SPACING = '---\nconfig:\n  flowchart:\n    rankSpacing: 26\n    nodeSpacing: 22\n    padding: 8\n---\n';

/* A diagram: `nodes` are id: [role, first line, second line]. `narrow` and `wide` say how they are connected.
 * A step lights up `at`, draws `via` (from>to) and may put `red` or `green` on a node. Steps add up. */
const DIAGRAMS = {
  method: {
    nodes: {
      brief: ['person', 'Person', 'writes a short brief'],
      propose: ['coder', 'Coding agent', 'proposes the contract'],
      clash: ['other', 'Checking agent', 'looks for clashes'],
      accept: ['person', 'Person', 'corrects and accepts'],
      code: ['coder', 'Coding agent', 'tests first, then code'],
      hidden: ['other', 'Testing agent', 'writes hidden tests'],
      checks: ['auto', 'Automatic', 'all checks run'],
      review: ['other', 'Reviewing agent', 'reads and rates it'],
      look: ['person', 'Person', 'looks and decides'],
      merge: ['auto', 'Automatic gate', 'opens for the merge'],
    },
    narrow: n => `flowchart TB
      ${Object.values(n).join('\n      ')}
      brief --> propose
      propose --> clash
      clash --> accept
      accept --> code
      accept --> hidden
      code --> checks
      hidden --> checks
      checks -->|green| review
      review -->|low| merge
      review -->|risky| look
      look --> merge
      checks -.->|red| code
      review -.->|a bug| code`,
    wide: n => `flowchart LR
      subgraph before["Before any code"]
        direction TB
        ${[n.brief, n.propose, n.clash, n.accept].join('\n        ')}
        brief --> propose
        propose --> clash
        clash --> accept
      end
      subgraph build["Code and checks"]
        direction TB
        ${[n.code, n.hidden, n.checks].join('\n        ')}
        code --> checks
        hidden --> checks
        checks -.->|red| code
      end
      subgraph after["Before the merge"]
        direction TB
        ${[n.review, n.look, n.merge].join('\n        ')}
        review -->|risky| look
        review -->|low| merge
        look --> merge
      end
      before --> build
      build --> after`,
    steps: [
      { at: 'brief', text: 'A person writes a short brief: what is wanted, and a few examples. A few sentences are enough.' },
      { at: 'propose', via: ['brief>propose'], text: 'The agent that will write the code turns the brief into a full contract, with rules, limits and what happens when things fail. It also lists everything that it had to guess.' },
      { at: 'clash', via: ['propose>clash'], text: 'Another agent compares the proposal with the earlier rules, the earlier decisions and the code. It reports what contradicts what, and it decides nothing.' },
      { at: 'accept', via: ['clash>accept'], text: 'The person reads the guesses and the clashes, corrects the contract and accepts it. The person needs to read no code for this, and nobody writes code before this yes.' },
      { at: 'hidden', via: ['accept>hidden', 'before>build'], text: "An agent in a session of its own turns the examples into tests. The coding agent is told not to open them. It only learns which rules failed." },
      { at: 'code', via: ['accept>code', 'before>build'], text: 'The coding agent reads the brief and the contract. It writes its own tests first and then the code. New behavior normally gets a flag, a switch that is off at the start.' },
      { at: 'checks', via: ['code>checks', 'hidden>checks'], text: 'The checks run: a limit on complexity, the visible and the hidden tests, simulated crashes, and a comparison with the version before. If one is red, the change goes back to the coding agent. After three failed attempts a person has to look.' },
      { at: 'review', via: ['checks>review', 'build>after'], text: "An agent that didn't write the code reads it. A bug goes back to the coding agent. It also rates how likely a mistake is and how bad a mistake would be." },
      { at: 'look', via: ['review>look'], text: 'If the change is risky or critical, a person looks at it. The same is true for a changed rule and a weaker test. If both ratings are low, this step is skipped.' },
      { at: 'merge', via: ['look>merge'], text: 'A gate stays red until the right people have looked. Then the change is merged with its flag off. Switching it on is a step of its own.' },
    ],
  },
  failing: {
    nodes: {
      room: ['coder', 'Coding agent, change A', 'counts extra connections apart'],
      flags: ['coder', 'Coding agent, change B', 'lets flag lines stay'],
      join: ['auto', 'Automatic', 'merge of A and B'],
      build: ['auto', 'Automatic', 'compiler'],
      hidden: ['auto', 'Automatic check', 'hidden tests'],
      fix: ['coder', 'Coding agent', 'finds and fixes it'],
      review: ['other', 'Reviewing agent', 'comes next'],
    },
    narrow: n => `flowchart TB
      ${Object.values(n).join('\n      ')}
      room --> join
      flags --> join
      join --> build
      build --> hidden
      hidden -->|green| review
      hidden -.->|red| fix
      fix -.->|again| hidden`,
    wide: n => `flowchart LR
      ${Object.values(n).join('\n      ')}
      room --> join
      flags --> join
      join --> build
      build --> hidden
      hidden -->|green| review
      hidden -.->|red| fix
      fix -.->|again| hidden`,
    steps: [
      { at: 'room', text: "Change A: a full node has to let another node in, even when clients hold every place. So connections beyond the limit now have a count of their own. This is right." },
      { at: 'flags', text: 'Change B: the line that switches a flag also has to get through to a full node. So a connection with such a line may stay until it has its answer. This is right too.' },
      { at: 'join', via: ['room>join', 'flags>join'], red: [], green: ['join'], text: 'Both changes are about how a node lets connections in. They are put together, and the merge sees no conflict.' },
      { at: 'build', via: ['join>build'], green: ['build'], text: 'The compiler has no complaint. Up to here everything looks fine.' },
      { at: 'hidden', via: ['build>hidden'], red: ['hidden'], text: 'The hidden tests are red. After the first flag line on a full node, nobody gets in any more. The connection was counted out of the wrong number. The visible end-to-end tests see this too.' },
      { at: 'fix', via: ['hidden>fix'], red: ['hidden'], text: 'The change goes back. The coding agent finds the cause: each connection now remembers in which count it is.' },
      { at: 'hidden', via: ['fix>hidden'], green: ['hidden'], text: 'The same tests run again on the corrected change, and now they are green.' },
      { at: 'review', via: ['hidden>review'], text: 'The change goes on to the review. The mistake never reached the main version.' },
    ],
  },
  rollback: {
    gray: 'Gray: a step of the release, done by a script or a person',
    nodes: {
      merged: ['auto', 'Release', 'merge, flag off'],
      one: ['auto', 'Release', 'flag on for one node'],
      health: ['auto', 'Automatic', 'health check'],
      off: ['auto', 'Release', 'flag off again'],
      cause: ['coder', 'Coding agent', 'finds and fixes the cause'],
      all: ['auto', 'Release', 'flag on for every node'],
      settled: ['coder', 'Coding agent', 'removes the flag'],
    },
    narrow: n => `flowchart TB
      ${Object.values(n).join('\n      ')}
      merged --> one
      one --> health
      health -->|good| all
      health -->|bad| off
      off --> cause
      all --> settled
      cause -.->|again| one`,
    wide: n => `flowchart LR
      ${Object.values(n).join('\n      ')}
      merged --> one
      one --> health
      health -->|good| all
      health -->|bad| off
      off --> cause
      all --> settled
      cause -.->|again| one`,
    steps: [
      { id: 'merged', at: 'merged', text: 'The change is merged with its flag off. Every node works as before.' },
      { id: 'one', at: 'one', via: ['merged>one'], text: 'The flag goes on for one node while it runs. The other nodes stay as they are.' },
      { id: 'health', at: 'health', via: ['one>health'], red: ['health'], text: 'The health check looks at that node. In this example the result is bad.' },
      { id: 'off', at: 'off', via: ['health>off'], red: ['health'], text: 'The flag goes off on that node. This needs no restart and no new version of the program.' },
      { id: 'cause', at: 'cause', via: ['off>cause'], text: 'The cause is written down and fixed. Until then every node works in the old way.' },
      { id: 'again', at: 'one', via: ['cause>one'], text: 'The flag goes on for one node again, now with the corrected change.' },
      { id: 'good', at: 'health', via: ['one>health'], green: ['health'], text: 'This time the health check is good.' },
      { id: 'all', at: 'all', via: ['health>all'], text: 'The flag goes on for every node.' },
      { id: 'settled', at: 'settled', via: ['all>settled'], text: 'When the new behavior has settled, the flag is removed from the code. Its name is never used again.' },
    ],
  },
};

/* The simulated release, once it is recorded. All parts are optional:
 *   release: { flag: "new-send", run: "https://github.com/...", note: "...",
 *              steps: { health: "What happened in this step, with its numbers.", off: "..." },     keys: the ids of the steps above
 *              numbers: [["Time from the bad check to the flag being off", "1.2 s"]] }                                       */
function release() {
  const r = D.release;
  const box = $('release-note');
  if (!r) {
    box.append(h('p', { class: 'notice' }, h('strong', {}, 'Not recorded yet. '), 'The diagram shows how a release is planned. A simulated release that goes wrong will be recorded later, and its numbers will follow here.'));
    return;
  }
  const safe = /^https:\/\/github\.com\//.test(r.run ?? '');
  box.append(h('p', { class: 'notice' }, h('strong', {}, 'This release is simulated. '), r.flag && ['The flag is ', h('code', {}, r.flag), '. '], r.note && [...rich(sentence(r.note)), ' '], safe && h('a', { href: r.run }, 'The recorded run')));
  for (const s of DIAGRAMS.rollback.steps) if (r.steps?.[s.id]) s.text += ` ${sentence(r.steps[s.id])}`;
  if (r.numbers?.length) box.append(table(['What', { name: 'Measured', num: true }], r.numbers.map(([a, b]) => [a, String(b)])));
}

const players = new Map();
class Player {
  constructor(name, figure) {
    Object.assign(this, { name, figure, def: DIAGRAMS[name], i: 0, timer: 0, touched: false });
    const button = (label, action, cls) => h('button', { type: 'button', class: cls, onclick: () => run(action, null, { root: document, doc: document, toast: m => console.warn(m) }) }, label);
    this.back = button('Back', `action:step?diagram=${name}&by=-1`);
    this.toggle = button('Play', `action:play?diagram=${name}`, 'main');
    this.next = button('Next', `action:step?diagram=${name}&by=1`);
    this.where = h('span', { class: 'where' });
    this.caption = h('p', { class: 'caption', 'aria-live': 'polite' });
    this.canvas = h('div', { class: 'canvas', hidden: true });
    this.items = this.def.steps.map((s, i) => h('li', {}, h('b', {}, `${this.def.nodes[s.at].slice(1).join(', ')}. `), ...this.mark(s), s.text));
    this.text = h('details', { class: 'more', open: true }, h('summary', {}, 'All steps as text'), h('ol', {}, this.items));
    this.state = h('p', { class: 'loading' }, 'The diagram is loading. The steps are below as text.');
    const roles = new Set(Object.values(this.def.nodes).map(n => n[0]));
    figure.append(this.state, this.canvas,
      h('ul', { class: 'key', 'aria-label': 'What the colors mean' }, KEY.filter(([r]) => roles.has(r)).map(([r, t]) => h('li', { class: `role-${r}` }, h('span', { class: 'swatch', 'aria-hidden': 'true' }), (r === 'auto' && this.def.gray) || t))),
      h('div', { class: 'player' }, h('div', { class: 'buttons', role: 'group', 'aria-label': 'Steps of this diagram' }, this.back, this.toggle, this.next, this.where), this.caption),
      this.text);
    this.go(0);
  }

  mark(s) { return s.red?.includes(s.at) && s.red.length ? ['Red. '] : s.green?.includes(s.at) ? ['Green. '] : []; }

  source(wide) {
    const nodes = Object.fromEntries(Object.entries(this.def.nodes).map(([id, [, a, b]]) => [id, `${id}["${a}<br/>${b}"]`]));
    const classes = Object.entries(this.def.nodes).map(([id, [role]]) => `  class ${id} role-${role}`);
    // Exactly one space between the parts of a click line, or Pele refuses the diagram.
    const clicks = Object.keys(this.def.nodes).map(id => {
      const to = this.def.steps.findIndex(s => s.at === id) + 1;
      return `  click ${id} href "action:step?diagram=${this.name}&to=${to}" "Go to step ${to}"`;
    });
    return `${SPACING}${this.def[wide ? 'wide' : 'narrow'](nodes)}\n${[...classes, ...clicks].join('\n')}\n`;
  }

  /** Draws the diagram, and draws it again when the place for it gets much wider or narrower. */
  draw(pele) {
    this.canvas.hidden = false;
    const width = () => this.canvas.clientWidth || this.figure.clientWidth;
    let wide = width() >= 860, failed = null;
    const options = { linkSchemes: ['https', 'action'], zoom: false, autoDirection: false, idPrefix: this.name, onRender: () => this.paint(), onError: e => { failed = e; } };
    const drawn = pele.mount(this.canvas, this.source(wide), options);
    if (failed || !this.canvas.querySelector('svg')) { drawn.destroy(); throw failed ?? new Error('no picture'); }
    new ResizeObserver(() => {
      if ((width() >= 860) === wide) return;
      wide = !wide;
      drawn.update(this.source(wide), options);
    }).observe(this.figure);
    this.state.remove();
    this.text.open = false;
    this.paint();
    this.watch();
  }

  fail() {
    this.canvas.remove();
    this.state.textContent = "The diagram couldn't be loaded. Here are its steps as text. The buttons still work.";
  }

  /** Plays once by itself when the reader gets there, unless the system asks for less motion. */
  watch() {
    new IntersectionObserver((seen, me) => {
      if (this.touched) return me.disconnect();
      if (seen.at(-1).isIntersecting) { if (!calm.matches) { me.disconnect(); this.play(); } }
    }, { threshold: 0.6 }).observe(this.canvas);
  }

  go(i) {
    this.i = Math.min(Math.max(i, 0), this.def.steps.length - 1);
    const s = this.def.steps[this.i];
    this.back.setAttribute('aria-disabled', this.i === 0);
    this.next.setAttribute('aria-disabled', this.i === this.def.steps.length - 1);
    this.where.textContent = `Step ${this.i + 1} of ${this.def.steps.length}`;
    this.caption.replaceChildren(...this.mark(s).map(t => h('strong', { class: t.startsWith('Red') ? 'bad' : 'good' }, t)), s.text);
    this.items.forEach((li, n) => { if (n === this.i) li.setAttribute('aria-current', 'step'); else li.removeAttribute('aria-current'); });
    this.paint();
  }

  paint() {
    const svg = this.canvas.querySelector('svg');
    if (!svg) return;
    const past = this.def.steps.slice(0, this.i + 1), now = past.at(-1);
    svg.setAttribute('aria-label', `${this.figure.getAttribute('aria-label')}. All steps are also below as text.`);
    const lit = new Set(past.map(s => s.at)), via = new Set(past.flatMap(s => s.via ?? [])), signs = new Map();
    for (const s of past) { for (const id of s.red ?? []) signs.set(id, 'red'); for (const id of s.green ?? []) signs.set(id, 'green'); }
    for (const g of svg.querySelectorAll('.pele-node[data-id]')) {
      const id = g.getAttribute('data-id');
      g.classList.toggle('is-lit', lit.has(id));
      g.classList.toggle('is-now', now.at === id);
      if (now.at === id) g.setAttribute('aria-current', 'step'); else g.removeAttribute('aria-current');
      this.sign(g, signs.get(id));
    }
    for (const g of svg.querySelectorAll('.pele-edge[data-id]')) {
      const [, from, to] = g.getAttribute('data-id').split('_');
      g.classList.toggle('is-lit', via.has(`${from}>${to}`));
      g.classList.toggle('is-now', Boolean(now.via?.includes(`${from}>${to}`)));
    }
  }

  /** The words "red" and "green" on the corner of a node, so that the color isn't the only sign. */
  sign(g, what) {
    const old = g.querySelector('.sign');
    if (old?.dataset.sign === what) return;
    old?.remove();
    const box = g.querySelector('rect');
    if (!what || !box) return;
    const s = (tag, attrs, text) => { const el = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const k in attrs) el.setAttribute(k, attrs[k]); if (text) el.textContent = text; return el; };
    const x = Number(box.getAttribute('x')) + Number(box.getAttribute('width')), y = Number(box.getAttribute('y'));
    const sign = s('g', { class: `sign ${what}`, 'data-sign': what, transform: `translate(${x - 26},${y})` });
    sign.append(s('rect', { x: -28, y: -10, width: 56, height: 20, rx: 10 }), s('text', { x: 0, y: 4.5, 'text-anchor': 'middle', 'font-size': 13 }, what === 'red' ? '✗ red' : '✓ green'));
    g.append(sign);
  }

  play() {
    if (this.i === this.def.steps.length - 1) this.go(0);
    this.caption.setAttribute('aria-live', 'off');   // a screen reader shouldn't be interrupted by every step
    this.toggle.textContent = 'Pause';
    const wait = () => 2200 + 260 * this.def.steps[this.i].text.split(' ').length;
    const tick = () => {
      this.go(this.i + 1);
      if (this.i === this.def.steps.length - 1) return this.pause();
      this.timer = setTimeout(tick, wait());
    };
    clearTimeout(this.timer);
    this.timer = setTimeout(tick, wait());
  }

  pause() {
    clearTimeout(this.timer);
    this.timer = 0;
    this.caption.setAttribute('aria-live', 'polite');
    this.toggle.textContent = this.i === this.def.steps.length - 1 ? 'Play again' : 'Play';
  }
}

// Two actions for the diagrams, in the vocabulary of mermaid-actions. The buttons under a diagram use the same two.
register('play', p => {                                       // action:play?diagram=method          plays or pauses
  const d = players.get(p.get('diagram'));
  if (!d) return;
  d.touched = true;
  if (d.timer) d.pause(); else d.play();
});
register('step', p => {                                       // action:step?diagram=method&to=3     or &by=1, &by=-1
  const d = players.get(p.get('diagram'));
  if (!d) return;
  d.touched = true;
  const to = p.has('to') ? Number(p.get('to')) - 1 : d.i + Number(p.get('by') ?? 1);
  if (!Number.isInteger(to)) return;
  d.pause();
  d.go(to);
  d.pause();                                                  // the last step changes the name of the button
});

async function diagrams() {
  for (const figure of document.querySelectorAll('[data-diagram]')) players.set(figure.dataset.diagram, new Player(figure.dataset.diagram, figure));
  mountActions(document, { toast: m => console.warn(m) });
  let pele;
  try {
    const slow = new Promise((_, no) => setTimeout(() => no(new Error('too slow')), 15000));
    const [core, flowchart] = await Promise.race([Promise.all([import(`${RENDERER}core.js`), import(`${RENDERER}diagrams/flowchart.js`)]), slow]);
    core.register(flowchart.default);
    pele = core;
  } catch { /* no network, or the host is blocked: the steps stay as text */ }
  for (const p of players.values()) {
    try { if (pele) p.draw(pele); else p.fail(); } catch (e) { console.warn(e); p.fail(); }
  }
}

// ---------------------------------------------------------------- start

const theme = $('theme');
theme.value = document.documentElement.dataset.theme ?? 'system';
theme.onchange = () => {
  if (theme.value === 'system') delete document.documentElement.dataset.theme; else document.documentElement.dataset.theme = theme.value;
  try { localStorage.setItem('theme', theme.value); } catch { /* the choice lasts until the page is closed */ }
};

release();
timeline();
planted();
pulls();
twice();
threeWays();
costs();
diagrams();
document.documentElement.dataset.ready = 'yes';
