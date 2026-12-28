# Why sktask exists, and how it works

## The night it came from

This was written during a night spent diagnosing a Windows machine that kept
freezing. Every reading went through PowerShell, and PowerShell was the problem:
on a machine at 87% RAM with 873 processes, `Get-Process` took **over two
minutes** to return, `Get-CimInstance` failed outright with *"Call cancelled"*,
and each attempt spawned another process competing with the thing being
measured.

The diagnosis that mattered (350 orphaned processes holding 3.7 GB) was missed
three times because the output had to be scraped from formatted tables.

`sktask` exists so that never happens again. It is one small binary (326 KB in
v0.1.0) with no dependencies, and it can emit JSON.

## Decisions

**`--hung` is the feature worth having.** Distinguishing a *hung* shell from a
*crashed* one changes the fix entirely, and nothing in the portable process APIs
exposes it. `sktask` enumerates visible windows with `EnumWindows`, tests each
with `IsHungAppWindow`, and maps the results back to PIDs.

**CPU sampling is opt-in.** CPU time is a delta between two samples, so it costs
300 ms. The default path skips it, which is why plain `sktask` returns
immediately. For the same reason `-g` shows 0.0 in its CPU column unless you add
`-c`.

**Kills are verified.** `TerminateProcess` only *requests* termination and
returns straight away. `sktask` waits 500 ms, re-enumerates, and reports what
actually died, rather than reporting success for a process still running.

**Killing `explorer.exe` does not bring it back.** Windows relaunches the shell
after a crash, but not after a deliberate kill: 75 seconds of polling after one
showed no Explorer at all. `sktask` says so, and `--restart-shell` starts it
again.

**Grouping includes a `Diagnostic litter` category** for `taskkill`,
`tasklist` and `sktask` itself. Orphaned diagnostic processes are exactly the
kind of thing that hides in a flat process list. Groups come from a fixed list of
name fragments in `src/main.rs`; anything unknown is `Other`.

**JSON keeps its counts apart.** `process_count` is the whole system,
`listed_count` is what survived the filter, and `inaccessible_count` is what
could not be opened.

**No dependencies, deliberately.** A diagnostic tool you cannot build on a
broken machine is useless.
