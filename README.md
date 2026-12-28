# sktask

**A tiny task manager for Windows that still answers when the computer is too overloaded to.**
It shows what is eating your memory, spots frozen programs, and closes them.

[Try it in your browser](https://sktask.shalomkarr.com/) · [Download for Windows](https://github.com/Shalom-Karr/sktask/releases/download/v0.1.0/sktask-windows-x64.exe) (326 KB)

[![sktask on a pretend computer: one frozen program holds more than half of the memory](docs/screenshot.png)](https://sktask.shalomkarr.com/)

*The website's pretend computer, with made-up programs and numbers.*

## Quick start

1. Download [`sktask-windows-x64.exe`](https://github.com/Shalom-Karr/sktask/releases/download/v0.1.0/sktask-windows-x64.exe) into your Downloads folder.
2. Open PowerShell and move it to a folder Windows already searches for commands. This also shortens its name to `sktask`:

   ```powershell
   Move-Item "$HOME\Downloads\sktask-windows-x64.exe" "$env:LOCALAPPDATA\Microsoft\WindowsApps\sktask.exe"
   ```

3. Type `sktask`.

Any other folder on your `PATH` works too. To uninstall, delete that one file.

The file is not signed, so your browser or Windows may warn you. In the browser choose **Keep**; on "Windows protected your PC" choose **More info**, then **Run anyway**. Some work PCs, and Windows 11 with Smart App Control on, block unsigned programs completely.

## What to type

```
sktask                     what is running, biggest first
sktask -g                  where is my memory actually going
sktask -c -n 10            what is burning CPU right now
sktask --hung              is the shell hung, or actually dead
sktask -f chrome           every chrome process
sktask -k 13624            kill one process by PID
sktask -k chrome --force   kill every chrome process
sktask -j                  JSON, for scripts and agents
sktask -w                  watch mode, 2s refresh
sktask --help              full help
```

| Flag | Meaning |
| :--- | :--- |
| `-n <N>` | show top N (default 20) |
| `-c` | sample CPU over 300 ms, sort by CPU |
| `-g` | group by application family |
| `-f <pat>` | filter by name substring |
| `--hung` | only processes with a window that stopped responding |
| `-k <pat\|pid>` | kill by name substring or PID |
| `--force` | permit `-k` to kill more than 5 matches |
| `--restart-shell` | start `explorer.exe` again after killing it |
| `-j` | JSON output |
| `-w` | watch, refresh every 2 s |

## Why it is different

- **It asks Windows directly.** Raw Win32 calls only: no WMI, no .NET, no PowerShell, no dependencies.
- **It knows hung from crashed.** `--hung` finds windows that have stopped responding.
- **It checks its kills.** It lists the processes again afterwards and reports what actually died.
- **It is careful with broad matches.** More than five matches need `--force`.

The story behind it and the design decisions are in [docs/design.md](docs/design.md).

## Honest limits

- Killing a program loses its unsaved work, and with five matches or fewer there is no "are you sure?"
- `-k` with a name matches any part of the name. Use the PID to be exact.
- Protected processes, such as `MsMpEng` (Defender) and parts of `System`, cannot be opened without administrator rights. They are left out of the list, and the summary line says how many: `inaccessible 4 (run elevated)`.
- Programs share some memory, so the listed amounts do not add up exactly to the total.
- Windows only, 64-bit download only, and no graphical interface.

## Build it

With [Rust](https://rustup.rs) installed on Windows:

```powershell
cargo build --release
```

The program is then at `target\release\sktask.exe`. There are no dependencies to fetch, so the build needs no network.

The website is plain HTML, CSS and JavaScript in [`site/`](site/), with no build step.

## Licence

AGPL-3.0 with the Commons Clause. Source-available, free for personal and
non-commercial use; commercial use requires a separate agreement. See
[LICENSE](LICENSE).
