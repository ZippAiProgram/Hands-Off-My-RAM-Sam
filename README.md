# Hands Off My RAM, Sam! (HOMRS)

**Windows 11 x64 · Rust · GNU GPLv3 · 0.3.8 Empty**

HOMRS shows where Windows keeps data in physical memory. Start with the overall totals, drill down to a process or file, then inspect individual 4 KiB pages. You can save snapshots and export a filtered view to CSV.

[Användarguide på svenska](README.txt) · [Bygg och testa](docs/BUILD.md) · [Arkitektur](docs/ARCHITECTURE.md) · [License](LICENSE)

## Try the demo

In the Windows package, extract the whole folder and start `HandsOffMyRAM.exe` as a regular user. The executable is unsigned. Choose **File → Open → DEMO.rvy**. This synthetic snapshot includes two files and a test process, so you can explore all seven views without requesting administrator rights.

1. In **Overview**, check the **Total** row under **Standby**. The demo shows 4 096 K.
2. Open **Priorities** to see how those pages are distributed. Use **F9** to check the totals.
3. Double-click a file in **File usage** to find its pages in **File pages**.
4. Press **Ctrl+E** to export the current view. Press **F5** to leave the demo and read live data.

> **Empty acts on the running computer.** When elevated, each command takes effect immediately, even with a demo or saved snapshot open. Use the optional `--win32-only` mode to disable these commands and in-app elevation.

## Inspect memory

| View | What it shows |
| --- | --- |
| Overview | Physical memory by usage and page state |
| Processes | PID, session, working set, private commit, page faults and other counters |
| Priorities | Standby pages grouped by priority from 0 to 7 |
| Page explorer | Individual physical pages, addresses and available ownership information |
| Address ranges | Physical memory intervals |
| File usage | Resident memory grouped by file path |
| File pages | Page state and offsets for individual files |

Full live page data depends on Windows build and privileges. A dash indicates missing data. Snapshots use the project's RVY format. Treat snapshots and CSV exports as private because they may include process names and paths.

## Build from source

Use the **x86_64-pc-windows-gnu** Rust toolchain with MinGW-w64 GCC and GNU windres on your PATH. Run the following in PowerShell from the directory containing `Cargo.toml`.

```powershell
cargo build --release --locked
.\target\release\HandsOffMyRAM.exe --open DEMO.rvy
```

For the regression suite and demo checks, run `.\Build.ps1`. The standalone source package uses Cargo's registry for two locked dependencies. The Windows package includes their full sources in `source/vendor`. From its `source` directory, use `.\Build.ps1 -Offline -VerifyRelease` to check a clean build with the reference toolchain. See [build instructions](docs/BUILD.md).

## Project files

- [src](src) contains the Rust implementation and tests. [build.rs](build.rs) embeds the Windows resources.
- [qa/icon.rs](qa/icon.rs) generates the project icon. Both demo files use synthetic data.
- [Privacy](PRIVACY.md) and [security](SECURITY.md) describe exported data, permissions and reporting.

## License

Copyright © 2026 Luna Karlsson. The HOMRS code, documentation and original assets are licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). There is no warranty. Retain the applicable notices when sharing the project. Third-party components have their own [licenses and notices](THIRD-PARTY.txt).

Developed by Luna Karlsson with AI assistance. HOMRS is independent of Microsoft and Sysinternals.
