# PARALLAX 0.6

[![Rust](https://shields.io)](https://rust-lang.org)
[![Platform](https://shields.io)]()
[![Performance](https://shields.io)](docs/REPORT-0.6.ru.md)
[![Документация](https://shields.io)](README.ru.md)

**PARALLAX** is a high-performance local source code navigator and static analysis visualizer built in Rust. Explore **AST**, **CFG**, and **DFG** graphs, inspect **LSP** semantics, and audit **Git commit diffs** at ~180 FPS (tested up to 1,000,000 nodes).

> 🇷🇺 **Русская версия документации:** [README.ru.md](README.ru.md) | 📊 **Отчет о тестировании и бенчмарках:** [docs/REPORT-0.6.ru.md](docs/REPORT-0.6.ru.md)

---

##  Visual Tour

### Interactive Graph Overview & Call Links

| Graph Overview | Explicit Links & Dependencies |
| :---: | :---: |
| ![Overview](docs/qa06/%D0%9E%D0%B1%D0%B7%D0%BE%D1%80.png) | ![Links](docs/qa06/%D0%A1%D0%B2%D1%8F%D0%B7%D0%B8.png) |

### Static Analysis Models (AST, CFG, DFG)

| Abstract Syntax Tree (AST) | Control Flow Graph (CFG) | Data Flow Graph (DFG) |
| :---: | :---: | :---: |
| ![AST](docs/qa06/AST.png) | ![CFG](docs/qa06/CFG.png) | ![DFG](docs/qa06/DFG.png) |

---

##  Key Features

* **Blazing Fast Rendering:** Built with `egui` / `eframe` and hardware-accelerated `glow` backend. Renders **1,000,000 nodes at ~180 FPS** with full index readiness in under 9.7s (`docs/qa06/fps-1000000.log`).
* **Multi-Level Static Analysis:**
  * **AST:** Named syntax tree navigation with exact line and byte ranges.
  * **CFG:** Control flow visualization including branches (`if/else`), loops (`for`), and exception handling (`try/except`, `may throw`).
  * **DFG:** Variable read/write tracking (`def-use`) and cross-file data transfers.
* **20+ Languages Out of the Box:** Powered by **Tree-sitter** (`Rust`, `C`, `C++`, `Python`, `Go`, `Java`, `TypeScript`, `JavaScript`, `C#`, `Kotlin`, `PHP`, `Lua`, `Bash`, `PowerShell`, etc.).
* **Isolated LSP Semantics:** Queries the bundled TypeScript language server (`lsp/`) on a single virtual document on demand, keeping semantic evidence outside the core syntax index.
* **Git History & Structural Diff:** Inspect repository evolution and compare code structures between commits via GUI or CLI.

---

##  Quick Start

### Option 1: Pre-built Windows Binary (Recommended)
1. Download `PARALLAX 0.6 win64.zip` from the **[Releases](https://github.com)** page.
2. Extract the archive and run `parallax.exe` (or `Start.cmd`).
3. Open `controls/sample.ts` and select `square`:
   * Click **AST** to open the named syntax tree.
   * Click **LSP** to query the bundled TypeScript server.
   * Press **3** to switch to the graph overview *(toggle `RU / EN` in the top-right corner)*.
4. Open `examples/deep` as a folder and select `app` to inspect **CFG**, **DFG**, and explicit import links.

### Option 2: Build from Source
**Requirements:** Rust (2024 Edition), C and C++ compilers, and Git (required for running tests).

```bash
git clone https://github.com
cd PARALLAX
cargo build --release
cargo test
```

> **LSP Helper Setup:** The LSP helper requires a sibling `lsp/` directory containing `node.exe`, `query.mjs`, and installed dependencies from `package-lock.json` (`npm install`). No automatic server installation is performed.

---

##  CLI Usage

```bash
# Inspect control/data flow for a specific module
parallax flow examples/deep app

# View repository commit history
parallax history <PATH>

# Compare structural diffs between two Git commits
parallax diff <PATH> <HASH_A> <HASH_B>
```

---

##  Adapter API & Architecture

To extend PARALLAX with a custom language:

1. Implement `parallax::languages::LanguageAdapter`.
2. Register it in `Registry::builtin()` via `register` (later adapters take precedence).
3. Pass the registry to `scan_with`.

* **Grammar & IR:** `Grammar` accepts an extension list and a Tree-sitter `Language` factory. `FileIr` records language, levels, errors, fact hierarchy, line/byte ranges, and limited definition-use pairs.
* **Honest Call Graph:** `Symbols` and `calls` are separate indexed records. A name match is strictly an inference, never assumed as an exact binding.
* **Scoped Semantics:** `SEMANTIC` evidence is scoped to the requested symbol and kept outside the fast syntax index.
