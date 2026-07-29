//! sktask - fast, zero-dependency CLI task manager for Windows.
//!
//! Built because PowerShell + WMI take minutes to answer on a loaded machine,
//! which is precisely when you need the answer. Raw Win32 only: no crates, so
//! it builds on a machine whose network is broken, and starts in milliseconds.

use std::collections::HashMap;

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const PROCESS_VM_READ: u32 = 0x0010;
const PROCESS_TERMINATE: u32 = 0x0001;

#[repr(C)]
#[derive(Default)]
struct MemoryCounters {
    cb: u32,
    page_fault_count: u32,
    peak_working_set: usize,
    working_set: usize,
    quota_peak_paged: usize,
    quota_paged: usize,
    quota_peak_nonpaged: usize,
    quota_nonpaged: usize,
    pagefile: usize,
    peak_pagefile: usize,
}

#[repr(C)]
#[derive(Default)]
struct MemoryStatusEx {
    length: u32,
    memory_load: u32,
    total_phys: u64,
    avail_phys: u64,
    total_pagefile: u64,
    avail_pagefile: u64,
    total_virtual: u64,
    avail_virtual: u64,
    avail_extended_virtual: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct FileTime {
    low: u32,
    high: u32,
}

impl FileTime {
    /// FILETIME is a split 64-bit value in 100ns ticks.
    fn ticks(&self) -> u64 {
        ((self.high as u64) << 32) | self.low as u64
    }
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
    fn CloseHandle(h: isize) -> i32;
    fn GlobalMemoryStatusEx(p: *mut MemoryStatusEx) -> i32;
    fn QueryFullProcessImageNameW(h: isize, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
    fn GetProcessTimes(
        h: isize,
        creation: *mut FileTime,
        exit: *mut FileTime,
        kernel: *mut FileTime,
        user: *mut FileTime,
    ) -> i32;
    fn TerminateProcess(h: isize, code: u32) -> i32;
}

#[link(name = "psapi")]
extern "system" {
    fn EnumProcesses(pids: *mut u32, cb: u32, needed: *mut u32) -> i32;
    fn GetProcessMemoryInfo(h: isize, c: *mut MemoryCounters, cb: u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
    fn IsHungAppWindow(hwnd: isize) -> i32;
    fn IsWindowVisible(hwnd: isize) -> i32;
    fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
}

/// Collect PIDs owning a visible window that has stopped pumping messages.
/// This is the distinction between "hung" and "crashed", and nothing in the
/// portable process APIs exposes it.
extern "system" fn hung_cb(hwnd: isize, lparam: isize) -> i32 {
    unsafe {
        if IsWindowVisible(hwnd) != 0 && IsHungAppWindow(hwnd) != 0 {
            let v = &mut *(lparam as *mut Vec<u32>);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid != 0 && !v.contains(&pid) {
                v.push(pid);
            }
        }
    }
    1
}

fn hung_pids() -> Vec<u32> {
    let mut v: Vec<u32> = Vec::new();
    unsafe { EnumWindows(hung_cb, &mut v as *mut Vec<u32> as isize) };
    v
}

fn all_pids() -> Vec<u32> {
    let mut buf = vec![0u32; 4096];
    loop {
        let mut needed = 0u32;
        let ok = unsafe { EnumProcesses(buf.as_mut_ptr(), (buf.len() * 4) as u32, &mut needed) };
        if ok == 0 {
            return Vec::new();
        }
        let count = needed as usize / 4;
        if count < buf.len() {
            buf.truncate(count);
            return buf;
        }
        buf = vec![0u32; buf.len() * 2]; // buffer was full; it may have truncated
    }
}

struct Handle(isize);
impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { CloseHandle(self.0) };
        }
    }
}

fn open(pid: u32, extra: u32) -> Option<Handle> {
    let h = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ | extra,
            0,
            pid,
        )
    };
    if h == 0 {
        None
    } else {
        Some(Handle(h))
    }
}

fn proc_name(h: &Handle) -> String {
    let mut buf = [0u16; 512];
    let mut size = buf.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut size) };
    if ok == 0 {
        return String::new();
    }
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    full.rsplit('\\').next().unwrap_or(&full).to_string()
}

fn proc_mem(h: &Handle) -> u64 {
    let mut c = MemoryCounters {
        cb: std::mem::size_of::<MemoryCounters>() as u32,
        ..Default::default()
    };
    let ok =
        unsafe { GetProcessMemoryInfo(h.0, &mut c, std::mem::size_of::<MemoryCounters>() as u32) };
    if ok == 0 {
        0
    } else {
        c.working_set as u64
    }
}

fn cpu_ticks(h: &Handle) -> u64 {
    let (mut c, mut e, mut k, mut u) = (
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
        FileTime::default(),
    );
    let ok = unsafe { GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) };
    if ok == 0 {
        0
    } else {
        k.ticks() + u.ticks()
    }
}

struct Proc {
    pid: u32,
    name: String,
    mem_mb: u64,
    cpu: f64,
    hung: bool,
    group: &'static str,
}

fn group_of(name: &str) -> &'static str {
    let n = name.to_ascii_lowercase();
    let has = |p: &[&str]| p.iter().any(|x| n.contains(x));
    if has(&["claude"]) {
        "Claude Code"
    } else if has(&["taskkill", "tasklist", "sktask"]) {
        "Diagnostic litter"
    } else if has(&["msmpeng", "mpdefender", "securityhealth", "mpcmdrun"]) {
        "Defender"
    } else if has(&["chrome", "msedge", "webview", "firefox", "brave"]) {
        "Browsers/WebView2"
    } else if has(&["dell", "supportassist", "techhub", "optimizer"]) {
        "Dell agents"
    } else if has(&["intel", "dsaservice", "dsatray", "dsaupdate", "igfx"]) {
        "Intel agents"
    } else if has(&[
        "md-viewer",
        "sk-music",
        "sk-tools",
        "groupme-desktop",
        "tauri",
        "luach",
    ]) {
        "Your apps"
    } else if has(&[
        "explorer",
        "startmenu",
        "shellexperience",
        "dwm",
        "searchhost",
        "textinput",
        "lockapp",
        "ctfmon",
        "searchindexer",
        "clicktodo",
    ]) {
        "Windows shell"
    } else if has(&[
        "node",
        "python",
        "cargo",
        "rustc",
        "git",
        "code.exe",
        "link.exe",
        "pwsh",
        "powershell",
    ]) {
        "Dev tooling"
    } else if has(&[
        "svchost",
        "services",
        "lsass",
        "csrss",
        "wininit",
        "smss",
        "winlogon",
        "registry",
        "fontdrvhost",
        "conhost",
        "wmiprvse",
        "memcompression",
        "system",
        "audiodg",
        "dllhost",
        "runtimebroker",
        "taskhostw",
        "sihost",
        "backgroundtask",
    ]) {
        "Windows system"
    } else {
        "Other"
    }
}

/// Returns (processes, total PIDs on the system, PIDs that could not be opened).
/// The last two matter: protected processes such as MsMpEng cannot be opened by
/// a non-elevated caller, and silently omitting them under-reports memory.
fn collect(sample_cpu: bool) -> (Vec<Proc>, usize, usize) {
    let pids = all_pids();
    let hung = hung_pids();
    let cores = std::thread::available_parallelism()
        .map(|n| n.get() as f64)
        .unwrap_or(1.0);

    // CPU is a delta, so take a baseline, wait, then measure. Only opened
    // handles are kept between samples so the second pass is cheap.
    let mut baseline: HashMap<u32, u64> = HashMap::new();
    let interval = std::time::Duration::from_millis(300);
    if sample_cpu {
        for &pid in &pids {
            if let Some(h) = open(pid, 0) {
                baseline.insert(pid, cpu_ticks(&h));
            }
        }
        std::thread::sleep(interval);
    }

    let mut out = Vec::with_capacity(pids.len());
    let mut inaccessible = 0usize;
    for &pid in &pids {
        let Some(h) = open(pid, 0) else {
            inaccessible += 1;
            continue;
        };
        let name = proc_name(&h);
        if name.is_empty() {
            inaccessible += 1;
            continue;
        }
        let cpu = if sample_cpu {
            match baseline.get(&pid) {
                Some(&t0) => {
                    let d = cpu_ticks(&h).saturating_sub(t0) as f64; // 100ns ticks
                    (d / 10_000_000.0) / interval.as_secs_f64() / cores * 100.0
                }
                None => 0.0,
            }
        } else {
            0.0
        };
        out.push(Proc {
            pid,
            group: group_of(&name),
            name,
            mem_mb: proc_mem(&h) / 1_048_576,
            cpu,
            hung: hung.contains(&pid),
        });
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.mem_mb));
    (out, pids.len(), inaccessible)
}

fn ram() -> (u64, u64, u32) {
    let mut m = MemoryStatusEx {
        length: std::mem::size_of::<MemoryStatusEx>() as u32,
        ..Default::default()
    };
    unsafe { GlobalMemoryStatusEx(&mut m) };
    let total = m.total_phys / 1_048_576;
    let used = (m.total_phys - m.avail_phys) / 1_048_576;
    (used, total, m.memory_load)
}

/// `total` is the system-wide process count; `p.len()` is what survived any
/// filter. Reporting only the latter made filtered output read as if the machine
/// had one process on it.
fn summary(p: &[Proc], total: usize, inaccessible: usize) {
    let (used, total_mb, load) = ram();
    let hung = p.iter().filter(|x| x.hung).count();
    let warn = if load >= 85 { "  ** HIGH **" } else { "" };
    let hwarn = if hung > 0 { "  ** HUNG **" } else { "" };
    let shown = if p.len() == total {
        String::new()
    } else {
        format!("   shown {}", p.len())
    };
    let inacc = if inaccessible > 0 {
        format!("   inaccessible {inaccessible} (run elevated)")
    } else {
        String::new()
    };
    println!("RAM {used}/{total_mb} MB ({load}%){warn}   processes {total}{shown}   hung {hung}{hwarn}{inacc}");
}

fn trunc(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n - 1).collect::<String>() + "\u{2026}"
    }
}

fn table(p: &[Proc], n: usize, cpu: bool) {
    if cpu {
        println!(
            "{:>7}  {:>6}  {:>7}  {:<26}  GROUP",
            "PID", "CPU%", "MEM MB", "NAME"
        );
        for x in p.iter().take(n) {
            println!(
                "{:>7}  {:>6.1}  {:>7}  {:<26}  {}{}",
                x.pid,
                x.cpu,
                x.mem_mb,
                trunc(&x.name, 26),
                x.group,
                if x.hung { " [HUNG]" } else { "" }
            );
        }
    } else {
        println!("{:>7}  {:>7}  {:<26}  GROUP", "PID", "MEM MB", "NAME");
        for x in p.iter().take(n) {
            println!(
                "{:>7}  {:>7}  {:<26}  {}{}",
                x.pid,
                x.mem_mb,
                trunc(&x.name, 26),
                x.group,
                if x.hung { " [HUNG]" } else { "" }
            );
        }
    }
}

fn grouped(p: &[Proc]) {
    let mut g: HashMap<&str, (u64, f64, usize)> = HashMap::new();
    for x in p {
        let e = g.entry(x.group).or_insert((0, 0.0, 0));
        e.0 += x.mem_mb;
        e.1 += x.cpu;
        e.2 += 1;
    }
    let mut rows: Vec<_> = g.into_iter().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1 .0));
    println!(
        "{:<20}  {:>8}  {:>7}  {:>6}",
        "GROUP", "MEM MB", "CPU%", "PROCS"
    );
    for (name, (mem, cpu, count)) in rows {
        println!("{name:<20}  {mem:>8}  {cpu:>7.1}  {count:>6}");
    }
}

fn esc(s: &str) -> String {
    s.chars()
        .flat_map(|c| match c {
            '"' => vec!['\\', '"'],
            '\\' => vec!['\\', '\\'],
            c if (c as u32) < 0x20 => vec![' '],
            c => vec![c],
        })
        .collect()
}

fn json(p: &[Proc], n: usize, total_procs: usize, inaccessible: usize) {
    let (used, total, load) = ram();
    println!("{{");
    println!("  \"ram_used_mb\": {used}, \"ram_total_mb\": {total}, \"ram_pct\": {load},");
    // process_count is system-wide; listed_count is what survived any filter.
    // Conflating the two made filtered JSON claim the machine had one process.
    println!(
        "  \"process_count\": {total_procs}, \"listed_count\": {}, \"inaccessible_count\": {inaccessible}, \"hung_count\": {},",
        p.len(),
        p.iter().filter(|x| x.hung).count()
    );
    println!("  \"processes\": [");
    let t: Vec<_> = p.iter().take(n).collect();
    for (i, x) in t.iter().enumerate() {
        println!("    {{\"pid\":{},\"name\":\"{}\",\"mem_mb\":{},\"cpu\":{:.1},\"hung\":{},\"group\":\"{}\"}}{}",
            x.pid, esc(&x.name), x.mem_mb, x.cpu, x.hung, x.group,
            if i + 1 == t.len() { "" } else { "," });
    }
    println!("  ]");
    println!("}}");
}

fn kill(p: &[Proc], pattern: &str, force: bool, restart_shell: bool) {
    let targets: Vec<&Proc> = match pattern.parse::<u32>() {
        Ok(pid) => p.iter().filter(|x| x.pid == pid).collect(),
        Err(_) => {
            let pat = pattern.to_ascii_lowercase();
            p.iter()
                .filter(|x| x.name.to_ascii_lowercase().contains(&pat))
                .collect()
        }
    };
    if targets.is_empty() {
        println!("No match for '{pattern}'");
        return;
    }
    let mb: u64 = targets.iter().map(|x| x.mem_mb).sum();
    println!("Matched {} process(es), {mb} MB:", targets.len());
    for t in targets.iter().take(20) {
        println!("  {:>7}  {:>7} MB  {}", t.pid, t.mem_mb, t.name);
    }
    if targets.len() > 20 {
        println!("  ... and {} more", targets.len() - 20);
    }
    // A bare substring can match far more than intended. Killing 90 browser
    // processes because you typed "chrome" should be deliberate, not incidental.
    if targets.len() > 5 && !force {
        println!(
            "\nRefusing to kill {} processes without --force.",
            targets.len()
        );
        return;
    }
    let (mut asked, mut refused) = (0, 0);
    for t in &targets {
        match open(t.pid, PROCESS_TERMINATE) {
            Some(h) if unsafe { TerminateProcess(h.0, 1) } != 0 => asked += 1,
            _ => refused += 1,
        }
    }

    // TerminateProcess only *initiates* termination, so confirm rather than
    // claim success. Reporting "killed" for a process still running is worse
    // than reporting nothing.
    std::thread::sleep(std::time::Duration::from_millis(500));
    let alive = all_spids();
    let survived: Vec<&&Proc> = targets.iter().filter(|t| alive.contains(&t.pid)).collect();
    let dead = targets.len() - survived.len();

    println!("\nRequested {asked}, refused {refused}");
    println!("Confirmed dead: {dead} of {}", targets.len());
    if !survived.is_empty() {
        println!("Still running (usually protected system processes):");
        for s in survived.iter().take(10) {
            println!("  {:>7}  {}", s.pid, s.name);
        }
    }

    // Windows relaunches the shell when it *crashes* but treats a deliberate
    // kill as intentional and leaves it down - measured, not assumed: 75 seconds
    // of polling after a taskkill showed no explorer at all. So report the fact
    // and let the caller decide. Silently relaunching a process someone chose to
    // kill is the wrong default.
    if targets
        .iter()
        .any(|t| t.name.eq_ignore_ascii_case("explorer.exe"))
        && dead > 0
    {
        if restart_shell {
            println!("\nexplorer.exe killed - restarting shell (--restart-shell)");
            match std::process::Command::new("explorer.exe").spawn() {
                Ok(_) => println!("shell restart issued"),
                Err(e) => println!("could not restart shell: {e}"),
            }
        } else {
            println!(
                "\nexplorer.exe killed. Windows does NOT relaunch it after a deliberate kill.\n\
                 Start it yourself, or pass --restart-shell."
            );
        }
    }
}

/// Fresh PID snapshot, used to verify kills actually took effect.
fn all_spids() -> Vec<u32> {
    all_pids()
}

fn help() {
    println!(
        "\
sktask 0.1.0 - fast, zero-dependency task manager for Windows

  A task manager that answers instantly on a machine too loaded for PowerShell
  or WMI to respond. No dependencies, no WMI, no .NET - raw Win32 only.

USAGE
  sktask [OPTIONS]

DISPLAY
  -n <N>            show top N processes (default 20)
  -c                sample CPU over 300ms and sort by CPU instead of memory
  -g                group by application family instead of listing processes
  -j                emit JSON (for scripts and agents)
  -w                watch mode: clear and refresh every 2s until Ctrl+C

FILTERING
  -f <pattern>      only processes whose name contains <pattern>
  --hung            only processes with a window that has stopped responding

KILLING
  -k <pattern|pid>  kill by name substring or by exact PID
  --force           permit -k to kill more than 5 matches
  --restart-shell   relaunch explorer.exe after killing it

OTHER
  -h, --help        show this help

THE SUMMARY LINE
  RAM 20601/32325 MB (63%)   processes 257   hung 0

  ** HIGH ** appears above 85% RAM. ** HUNG ** appears when any process has
  stopped responding. 'inaccessible' counts processes that could not be opened -
  protected processes such as MsMpEng need an elevated shell to inspect.

EXAMPLES
  sktask                     what is running, biggest first
  sktask -g                  where is my memory actually going
  sktask -c -n 10            what is burning CPU right now
  sktask --hung              is the shell hung, or actually dead
  sktask -f chrome           every chrome process
  sktask -k 13624            kill one process by PID
  sktask -k chrome --force   kill every chrome process
  sktask -j | jq .ram_pct    scriptable output

NOTES
  Killing explorer.exe does NOT restart the shell - Windows only relaunches it
  after a crash, not a deliberate kill. Pass --restart-shell if you want it back.

  Kills are verified: TerminateProcess only requests termination, so sktask
  re-checks afterwards and reports what actually died."
    );
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let has = |f: &str| a.iter().any(|x| x == f);
    let val = |f: &str| {
        a.iter()
            .position(|x| x == f)
            .and_then(|i| a.get(i + 1))
            .cloned()
    };

    if has("-h") || has("--help") {
        help();
        return;
    }
    let n: usize = val("-n").and_then(|v| v.parse().ok()).unwrap_or(20);
    let cpu = has("-c") || has("-w");
    let watch = has("-w");

    loop {
        let (mut p, total, inaccessible) = collect(cpu);
        if let Some(f) = val("-f") {
            let f = f.to_ascii_lowercase();
            p.retain(|x| x.name.to_ascii_lowercase().contains(&f));
        }
        if has("--hung") {
            p.retain(|x| x.hung);
        }
        if cpu {
            p.sort_by(|x, y| {
                y.cpu
                    .partial_cmp(&x.cpu)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }

        if let Some(k) = val("-k") {
            kill(&p, &k, has("--force"), has("--restart-shell"));
            return;
        }
        if has("-j") {
            json(&p, n, total, inaccessible);
        } else if has("-g") {
            summary(&p, total, inaccessible);
            println!();
            grouped(&p);
        } else {
            summary(&p, total, inaccessible);
            println!();
            if p.is_empty() {
                println!("(none matching)");
            } else {
                table(&p, n, cpu);
            }
        }
        if !watch {
            return;
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        print!("\x1b[2J\x1b[H");
    }
}
