<div align="center">

![kernel-ray banner](docs/assets/banner.svg)

<p>
  <img alt="Rust" src="https://img.shields.io/badge/Rust-1.101%2B-f97316?style=for-the-badge&logo=rust&logoColor=white"/>
  <img alt="Linux" src="https://img.shields.io/badge/Platform-Linux-38bdf8?style=for-the-badge&logo=linux&logoColor=white"/>
  <img alt="SQLite" src="https://img.shields.io/badge/Storage-SQLite%20WAL-34d399?style=for-the-badge&logo=sqlite&logoColor=white"/>
  <img alt="React + TypeScript" src="https://img.shields.io/badge/UI-React%20%2B%20TypeScript-c084fc?style=for-the-badge&logo=react&logoColor=white"/>
  <img alt="License: MIT" src="https://img.shields.io/badge/License-MIT-fbbf24?style=for-the-badge"/>
</p>

**Observe arbitrary Linux commands at the kernel boundary and explore every process, file descriptor, and syscall through synchronized visuals and plain-English explanations.**

[Quickstart](#-quickstart) · [CLI Demo](#-cli-in-action-kray) · [Visualizer UI](#-interactive-visualizer-studio) · [Architecture](#-how-it-works) · [Epistemic Model](#-observed-vs-inferred-vs-explained) · [Development](#-development--testing)

</div>

---

## Why `kernel-ray`?

Running `ls -la`, `grep`, `git status`, or `python3 script.py` shows what a command printed—not **what Linux actually did** to execute it:

- Which `clone3` / `vfork` and `execve` calls spawned child processes and replaced executables
- How dynamic linker (`ld.so`) startup noise differs from actual application I/O
- How file descriptors (`openat`, `pipe2`, `dup2`, `close`, `O_CLOEXEC`) wire processes to files, pipes, and sockets
- Which kernel subsystem each syscall enters—and what errors like `ENOENT` or `EINVAL` meant

Existing tools like `strace`, `perf`, and `bpftrace` expose raw kernel telemetry, assuming you already know Linux internals. **`kernel-ray` (`kray`)** bridges that gap:

> **Observe first → Correlate second → Explain & Visualize third.**

---

## ⚡ CLI in Action (`kray`)

`kray` wraps any Linux executable without per-command hardcoding, streams per-thread `strace -ff -ttt -T -yy` traces, separates stdout/stderr cleanly, persists a replayable `.kray.db` SQLite session, and prints a color-coded execution report:

<div align="center">
  <img src="docs/assets/kray-cli-demo.gif" alt="kray CLI live demo showing kray doctor and kray --explain ls" width="900"/>
</div>

---

## 🎨 Interactive Visualizer Studio

Launch `kray ui <session.kray.db>` to explore any recorded session across **5 synchronized views**, a docked **Inspector & Execution Replay** rail, and a **16-preset Theme & Developer UX Studio** (dark, light, and blueprint presets with configurable grid styles, border geometry, monospace typography, and animated flows):

<div align="center">
  <img src="docs/assets/ui-dashboard.png" alt="kernel-ray Interactive Visualizer Studio showing Execution Graph and Inspector Rail" width="960"/>
</div>

### 5 Synchronized Views + 16 Studio Themes

| View | Technology | What It Shows |
| :--- | :--- | :--- |
| **Execution Graph** | React Flow (`@xyflow/react`) | Entity-only dashed cards (`Process`, `Executable`, `File`, `Directory`, `Pipe`, `Socket`, `Signal`, `ExternalDaemon`) with synchronous layered layout, automatic `ld.so` runtime clustering (`Clean Architecture`), aggregated syscall edges (`reads ×85`), `<MiniMap />`, and `? Guide / Legend` |
| **Sequence** | Interactive SVG Lifelines | Chronological userspace-to-kernel hops across `Userspace`, `Scheduler`, `VFS / FS`, `Virtual Mem`, `IPC / Signals`, and `Net / Sockets` with `ld.so` folding and errno filtering |
| **Timeline Canvas** | Custom HTML5 Canvas | Smooth zoomable/pannable per-PID swimlanes, subsystem colors, `ld.so` startup shading, and synchronized replay cursor |
| **Processes & FDs** | Hierarchical Tree + FD Table | Parent-child PID hierarchy (`OBSERVED`), folded execution phases (`INFERRED`), and per-PID file descriptors (open, closed, `O_CLOEXEC`) |
| **Raw & Stdio** | Stream Inspector + Output Panes | Searchable raw `strace` event log synced to the active replay cursor alongside separated captured `STDOUT` and `STDERR` streams |
| **Inspector & Replay Rail** | Docked Right Panel + Knowledge Base | Collapsible **Execution Time-Slider** (play/pause, step, scrub, `Copy MD`, `JSON` download), structured syscall args, `OBSERVED` / `INFERRED` / `EXPLAINED` provenance badges, and `man7.org` references |

<div align="center">
  <img src="docs/assets/ui-themes.gif" alt="Tour across Execution Graph Dark, Clean Light, Sequence Lifelines, Timeline Canvas, Processes & FDs, and Raw & Stdio" width="900"/>
</div>

<details>
<summary><strong>16 Built-in Studio Themes &amp; Developer UX Controls</strong></summary>

- **Dark & Signature Palettes**: `Obsidian Cyan`, `Architecture Navy`, `GitHub Primer Dark`, `Tokyo Night`, `Catppuccin Mocha`, `Gruvbox Dark`, `Dracula`, `Nord Frost`, `Kanagawa Wave`, `Rose Pine`, `Matrix`, `Solar Flare`
- **Light & Sketch Palettes**: `Clean Light`, `GitHub Primer Light`, `Catppuccin Latte`, `Sketch Blueprint`
- **Studio UX Controls**: Grid (`dots`, `lines`, `cross`, `none`), Shape (`rounded`, `sharp`, `sketch`), Font (`sans`, `mono`, `sketch`), and `Animated Flows` toggle

</details>

---

## 🔍 Observed vs. Inferred vs. Explained

`kernel-ray` never blurs directly captured kernel telemetry with correlator heuristics or educational commentary. Every piece of data carries an explicit `EpistemicTag`:

| Badge | Tag | Meaning | Examples |
| :--- | :--- | :--- | :--- |
| 🟢 | **`OBSERVED`** | Directly emitted by the observation backend (`strace`) | `openat(..., O_RDONLY) = 3</etc/os-release> <19.0us>`, exit codes, signals |
| 🟡 | **`INFERRED`** | Reconstructed by correlating multiple observed events | Parent-child FD inheritance, `O_CLOEXEC` closure on `execve`, folded `ld.so` phases, aggregated graph edges |
| 🟣 | **`EXPLAINED`** | Educational context & kernel subsystem mapping (not proof of internal kernel call paths) | *"VFS / Filesystem: Reads directory entries from an open directory FD"* + `man7.org` reference |

---

## 🏗 How It Works

<div align="center">
  <img src="docs/assets/architecture.svg" alt="kernel-ray architecture pipeline" width="960"/>
</div>

<details>
<summary><strong>Click to expand the detailed Rust &amp; Frontend crate architecture</strong></summary>

```text
kernel-ray/
├── crates/
│   ├── kernel-ray-core/      # Epistemic models, winnow-agnostic events, correlator
│   │   │                     # (pid_tree, fd_table, phase_folder, graph), SQLite WAL,
│   │   │                     # Perfetto & UI JSON exporters, syscall knowledge base
│   ├── kernel-ray-strace/    # Replaceable TraceBackend: preflight doctor, process-group
│   │                         # strace runner, concurrent stdio drain, streaming winnow parser
│   └── kernel-ray-cli/       # `kray` binary: doctor, observe, inspect, export, localhost ui server
├── ui/                       # React + TypeScript + Vite + Tailwind + Zustand + React Flow + Canvas
├── fixtures/                 # Sanitized strace -ff dumps (ls, grep, multiprocess python3)
└── docs/assets/              # SVG diagrams, CLI GIF, and UI screenshots
```

```mermaid
flowchart LR
    Cmd["kray &lt;cmd&gt;"] --> Runner["strace -ff -ttt -T -yy -s 128"]
    Runner --> Parser["Streaming winnow Parser"]
    Parser --> Correlator["PID Tree · FD Table · Phase Folder · Entity Graph"]
    Correlator --> SQLite["SQLite WAL (.kray.db)"]
    Correlator --> Perfetto["Perfetto Trace JSON"]
    SQLite --> CLI["kray inspect --explain"]
    SQLite --> UI["kray ui (5-View Visualizer Studio)"]
```

</details>

---

## 🚀 Quickstart

### Prerequisites

- **Linux** (`x86_64` / `aarch64`) with `strace` installed (`strace --version` — tested on `strace 7.4`)
- **Rust toolchain** (`1.80+` / `cargo`)
- **Node.js 20+** (only needed if building `ui/` assets from source)

### Build from Source

```bash
git clone git@github.com:AdZard69/kernel-ray.git
cd kernel-ray

# Build the frontend bundle (served by `kray ui`)
cd ui && npm install && npm run build && cd ..

# Build the `kray` CLI binary
cargo build --release -p kernel-ray-cli
```

### Common Commands

```bash
# 1. Check host tracing readiness (strace, ptrace_scope, optional SUID target check)
./target/release/kray doctor --target ls

# 2. Observe any Linux command directly (saves .kernel-ray/sessions/<id>.kray.db)
./target/release/kray ls -la /tmp

# 3. Observe with plain-English syscall walkthroughs and expanded ld.so startup
./target/release/kray --explain --show-startup grep -n NAME /etc/os-release

# 4. Save to an explicit session file and inspect later (offline replay)
./target/release/kray --out session.kray.db python3 -c "import subprocess; subprocess.run(['true'])"
./target/release/kray inspect session.kray.db --errors-only --explain

# 5. Launch the interactive multi-theme web visualizer
./target/release/kray ui session.kray.db --port 7420

# 6. Export for Perfetto UI (ui.perfetto.dev) or standalone JSON
./target/release/kray export session.kray.db --format perfetto -o trace.perfetto.json
./target/release/kray export session.kray.db --format json -o session.ui.json
```

<details>
<summary><strong>Known Linux Tracing Boundaries (By Design)</strong></summary>

- **SUID/SGID binaries (`sudo`, `su`, `ping`)**: Under unprivileged `ptrace`, Linux suppresses SUID privilege elevation. `kray doctor --target <bin>` and preflight checks detect SUID/SGID mode bits and warn clearly.
- **Client-daemon CLIs (`docker ps`, `systemctl`)**: Tracing the CLI process observes its IPC communication with the daemon socket (modeled explicitly as `ExternalDaemon` nodes), not syscalls inside the background daemon itself.
- **Shell builtins (`cd`, `alias`, `export`)**: `kray` traces external executables directly using argument arrays (`execve`) without shell string interpolation.

</details>

---

## 🧪 Development & Testing

```bash
# Format, run all unit + fixture regression tests, and enforce strict Clippy lints
cargo fmt --check
cargo test --workspace
cargo clippy --workspace -- -D warnings

# Type-check and bundle the frontend
cd ui && npm run build
```

---

## 📄 License

Distributed under the [MIT License](LICENSE).
