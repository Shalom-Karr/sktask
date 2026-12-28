// A pretend copy of sktask 0.1.0. Output formats follow src/main.rs; every program and number is made up.
(() => {
  const $ = (id) => document.getElementById(id);
  const TOTAL = 16384, HIDDEN = 4, HIDDEN_MB = 1420;
  const screen = $('screen'), out = $('out'), input = $('command');
  let procs, past, at;

  function boot() {
    let pid = 9000;
    const p = (id, name, mem, group, cpu = 0) => ({ pid: id, name, mem, group, cpu, hung: false });
    procs = [
      { ...p(7312, 'photo-sorter.exe', 9600, 'Other', 61.3), hung: true },
      p(4180, 'chrome.exe', 612, 'Browsers/WebView2', 2.1), p(4236, 'chrome.exe', 344, 'Browsers/WebView2', 0.4),
      p(5528, 'chrome.exe', 287, 'Browsers/WebView2'), p(5604, 'chrome.exe', 156, 'Browsers/WebView2'),
      p(6120, 'letter-writer.exe', 318, 'Other', 0.3), p(6644, 'music-box.exe', 264, 'Other', 0.9),
      p(2016, 'explorer.exe', 221, 'Windows shell', 0.2), p(1388, 'dwm.exe', 148, 'Windows shell', 1.2),
      p(3472, 'SearchHost.exe', 132, 'Windows shell'),
      p(8024, 'python.exe', 187, 'Dev tooling', 0.1), p(8156, 'node.exe', 142, 'Dev tooling'),
      ...[96, 71, 58, 44, 31, 22].map((m, i) => p(900 + i * 124, 'svchost.exe', m, 'Windows system')),
      ...Array.from({ length: 14 }, () => p(pid += 36, 'sync-helper.exe', 38, 'Other')),
    ];
    past = []; at = 0;
    out.textContent = '';
  }

  const used = () => procs.reduce((s, p) => s + p.mem, HIDDEN_MB);
  const percent = () => Math.floor(used() / TOTAL * 100);
  const L = (v, n) => String(v).padEnd(n), R = (v, n) => String(v).padStart(n);

  function summary(list, total) {
    const hung = list.filter((p) => p.hung).length, load = percent();
    return `RAM ${used()}/${TOTAL} MB (${load}%)${load >= 85 ? '  ** HIGH **' : ''}   processes ${total}   shown ${list.length}` +
      `   hung ${hung}${hung ? '  ** HUNG **' : ''}   inaccessible ${HIDDEN} (run elevated)\n\n`;
  }
  function table(list, n, cpu) {
    const c = (v) => cpu ? R(v, 6) + '  ' : '';
    return [`${R('PID', 7)}  ${c('CPU%')}${R('MEM MB', 7)}  ${L('NAME', 26)}  GROUP`,
      ...list.slice(0, n).map((p) => `${R(p.pid, 7)}  ${c(p.cpu.toFixed(1))}${R(p.mem, 7)}  ${L(p.name, 26)}  ${p.group}${p.hung ? ' [HUNG]' : ''}`)].join('\n');
  }
  function grouped(list, cpu) {
    const g = new Map();
    for (const p of list) {
      const e = g.get(p.group) || [0, 0, 0];
      g.set(p.group, [e[0] + p.mem, e[1] + (cpu ? p.cpu : 0), e[2] + 1]);
    }
    return [`${L('GROUP', 20)}  ${R('MEM MB', 8)}  ${R('CPU%', 7)}  ${R('PROCS', 6)}`,
      ...[...g].sort((a, b) => b[1][0] - a[1][0]).map(([k, [m, c, n]]) => `${L(k, 20)}  ${R(m, 8)}  ${R(c.toFixed(1), 7)}  ${R(n, 6)}`)].join('\n');
  }
  function json(list, n, total, cpu) {
    const rows = list.slice(0, n).map((p) => '    ' + `{"pid":${p.pid},"name":"${p.name}","mem_mb":${p.mem},"cpu":${(cpu ? p.cpu : 0).toFixed(1)},"hung":${p.hung},"group":"${p.group}"}`);
    return `{\n  "ram_used_mb": ${used()}, "ram_total_mb": ${TOTAL}, "ram_pct": ${percent()},\n  "process_count": ${total}, "listed_count": ${list.length}, "inaccessible_count": ${HIDDEN}, "hung_count": ${list.filter((p) => p.hung).length},\n  "processes": [\n${rows.join(',\n')}${rows.length ? '\n' : ''}  ]\n}`;
  }
  function kill(list, pattern, force, restart) {
    const hit = list.filter((p) => /^\d+$/.test(pattern) ? p.pid === +pattern : p.name.toLowerCase().includes(pattern.toLowerCase()));
    if (!hit.length) return `No match for '${pattern}'`;
    let t = `Matched ${hit.length} process(es), ${hit.reduce((s, p) => s + p.mem, 0)} MB:\n` +
      hit.slice(0, 20).map((p) => `  ${R(p.pid, 7)}  ${R(p.mem, 7)} MB  ${p.name}`).join('\n');
    if (hit.length > 20) t += `\n  ... and ${hit.length - 20} more`;
    if (hit.length > 5 && !force) return t + `\n\nRefusing to kill ${hit.length} processes without --force.`;
    procs = procs.filter((p) => !hit.includes(p));
    t += `\n\nRequested ${hit.length}, refused 0\nConfirmed dead: ${hit.length} of ${hit.length}`;
    if (hit.some((p) => p.name === 'explorer.exe')) {
      if (restart) {
        procs.push({ ...hit.find((p) => p.name === 'explorer.exe'), pid: 9940 });
        t += '\n\nexplorer.exe killed - restarting shell (--restart-shell)\nshell restart issued';
      } else t += '\n\nexplorer.exe killed. Windows does NOT relaunch it after a deliberate kill.\nStart it yourself, or pass --restart-shell.';
    }
    return t;
  }
  const HELP = `Try these in the pretend window:
  sktask                   what is running, biggest first
  sktask -n 5              only the top 5
  sktask -g                memory by kind of program
  sktask -c -n 5           what is using the processor
  sktask --hung            programs that stopped responding
  sktask -f chrome         only names containing "chrome"
  sktask -k 7312           close one program by its number
  sktask -k chrome         close every match (6 or more need --force)
  sktask -j -n 2           JSON, for scripts`;

  function sktask(a) {
    const has = (f) => a.includes(f), val = (f) => has(f) ? a[a.indexOf(f) + 1] : undefined;
    if (has('-h') || has('--help')) return HELP;
    const n = /^\d+$/.test(val('-n') || '') ? +val('-n') : 20, cpu = has('-c') || has('-w');
    let list = [...procs].sort((x, y) => y.mem - x.mem);
    const total = procs.length + HIDDEN, f = val('-f'), k = val('-k');
    if (f) list = list.filter((p) => p.name.toLowerCase().includes(f.toLowerCase()));
    if (has('--hung')) list = list.filter((p) => p.hung);
    if (cpu) list.sort((x, y) => y.cpu - x.cpu);
    if (k) return kill(list, k, has('--force'), has('--restart-shell'));
    if (has('-j')) return json(list, n, total, cpu);
    const text = summary(list, total) + (has('-g') ? grouped(list, cpu) : list.length ? table(list, n, cpu) : '(none matching)');
    return has('-w') ? text + '\n\n(The real one refreshes this every 2 seconds until you press Ctrl+C.)' : text;
  }

  function print(text, cls) {
    const pre = document.createElement('pre');
    if (cls) pre.className = cls;
    text.split(/(\*\* HIGH \*\*|\*\* HUNG \*\*|\[HUNG\])/).forEach((s, i) => {
      if (i % 2) { const b = document.createElement('span'); b.className = 'bad'; b.textContent = s; pre.append(b); }
      else pre.append(s);
    });
    out.append(pre);
    return pre;
  }

  // Like a console, wrap the long summary line but let tables scroll sideways.
  function show(text) {
    const cut = text.startsWith('RAM ') ? text.indexOf('\n\n') : -1;
    if (cut > 0) print(text.slice(0, cut), 'sum');
    print(cut > 0 ? text.slice(cut + 1) : text);
  }

  function run(line) {
    line = line.trim();
    if (!line) return;
    past.push(line); at = past.length;
    if (/^(cls|clear)$/i.test(line)) { out.textContent = ''; return; }
    const args = (line.match(/"[^"]*"|\S+/g) || []).map((s) => s.replace(/"/g, ''));
    const name = args.shift().toLowerCase().replace(/^\.\\/, '');
    const runaway = procs.find((p) => p.pid === 7312);
    if (runaway) runaway.mem = Math.min(runaway.mem + 180, 10500);
    const before = percent(), had = new Set(procs.map((p) => p.name));
    const first = print((out.children.length ? '\n' : '') + '> ' + line, 'cmd');
    const text = /^sktask(\.exe)?$/.test(name) ? sktask(args) : `This pretend window only knows sktask.\n\n${HELP}`;
    show(text);
    screen.scrollTop = first.offsetTop - screen.offsetTop + (first.previousSibling ? 22 : 0);
    screen.scrollLeft = 0;
    paint();
    const gone = [...had].filter((n) => !procs.some((p) => p.name === n));
    tell(gone, before, text);
  }

  const MESSAGES = {
    'chrome.exe': 'That closed the web browser, and anything open in it. Memory is still climbing, so it was not the cause.',
    'explorer.exe': 'That was the desktop and taskbar. On a real PC they would vanish until you started them again. Look for a bigger number.',
  };
  function tell(gone, before, text) {
    if (gone.includes('photo-sorter.exe')) {
      $('question').textContent = `Memory fell from ${before}% to ${percent()}%`;
      $('answer').textContent = 'You found it. sktask looked again after closing it, and only then said “Confirmed dead”. Next, clear the 14 small leftovers.';
    } else if (gone.includes('sync-helper.exe')) {
      $('answer').textContent = 'All 14 leftovers are gone. Small programs that pile up are easy to miss one by one.';
    } else if (gone.length) {
      $('answer').textContent = MESSAGES[gone[0]] || `${gone[0]} is closed.`;
    } else if (text.includes('Refusing')) {
      $('answer').textContent = 'More than five programs matched, so sktask stopped and closed nothing. Add --force if you mean it.';
    }
    picks();
  }

  function picks() {
    const alive = (n) => procs.some((p) => p.name === n), box = $('picks');
    const opts = alive('photo-sorter.exe')
      ? [['photo-sorter.exe', 'sktask -k photo-sorter'], ['chrome.exe', 'sktask -k chrome'], ['explorer.exe', 'sktask -k explorer']]
        .filter(([n]) => alive(n)).map(([n, c]) => ['Close ' + n, c])
      : alive('sync-helper.exe')
        ? [['Close sync-helper.exe', 'sktask -k sync-helper'], ['Close all 14, on purpose', 'sktask -k sync-helper --force']]
        : [];
    const held = box.contains(document.activeElement);
    box.textContent = '';
    for (const [label, cmd] of [...opts, ...(opts.length === 3 ? [] : [['Start again', null]])]) {
      const b = document.createElement('button');
      b.type = 'button'; b.textContent = label;
      b.onclick = () => cmd ? run(cmd) : start();
      box.append(b);
    }
    if (held) box.firstChild.focus({ preventScroll: true });
  }

  function paint() {
    const sum = (f) => procs.filter(f).reduce((s, p) => s + p.mem, 0);
    const size = {
      runaway: sum((p) => p.pid === 7312), browser: sum((p) => p.name === 'chrome.exe'),
      leftovers: sum((p) => p.name === 'sync-helper.exe'), shell: sum((p) => p.group === 'Windows shell'),
      windows: HIDDEN_MB + sum((p) => p.group === 'Windows system'),
    };
    size.rest = used() - Object.values(size).reduce((a, b) => a + b, 0);
    for (const [k, mb] of Object.entries(size)) {
      const el = document.querySelector(`[data-seg=${k}]`);
      el.style.width = mb / TOTAL * 100 + '%';
      el.classList.toggle('slim', mb / TOTAL * innerWidth < 90);
      el.classList.toggle('empty', !mb);
      el.querySelector('span').textContent = mb.toLocaleString('en-US') + ' MB';
    }
    const free = TOTAL - used(), el = document.querySelector('[data-seg=free]');
    el.classList.toggle('slim', free / TOTAL * innerWidth < 90);
    el.querySelector('span').textContent = free.toLocaleString('en-US') + ' MB';
    $('memory').setAttribute('aria-label', `Pretend computer memory: ${percent()}% in use. photo-sorter.exe holds ${size.runaway} MB, ${free} MB is free.`);
  }

  function start() {
    boot();
    print('> sktask -n 9', 'cmd');
    show(sktask(['-n', '9']));
    screen.scrollTop = 0;
    $('question').textContent = `This computer is ${percent()}% full. What would you close?`;
    $('answer').textContent = 'The list shows the biggest programs first. The red block above is one of them.';
    paint(); picks();
  }

  $('type').addEventListener('submit', (e) => { e.preventDefault(); run(input.value); input.value = ''; });
  input.addEventListener('keydown', (e) => {
    const d = { ArrowUp: -1, ArrowDown: 1 }[e.key];
    if (!d) return;
    e.preventDefault();
    at = Math.max(0, Math.min(past.length, at + d));
    input.value = past[at] || '';
  });
  document.querySelectorAll('.looks button').forEach((b) => { b.onclick = () => run(b.textContent); });
  document.querySelectorAll('.copy button').forEach((b) => {
    b.onclick = async () => {
      try { await navigator.clipboard.writeText(b.previousElementSibling.textContent); b.textContent = 'Copied'; }
      catch { getSelection().selectAllChildren(b.previousElementSibling); b.textContent = 'Selected'; }
      setTimeout(() => { b.textContent = 'Copy'; }, 2000);
    };
  });
  addEventListener('resize', paint);
  start();
})();
