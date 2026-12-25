# PARALLAX 0.6

[![Rust](https://shields.io)](https://rust-lang.org)
[![Platform](https://shields.io)]()
[![Russian Docs](https://shields.io)](README.ru.md)

Local Windows preview for source navigation and static analysis visualization (AST, CFG, DFG, LSP, Git diffs).

| Abstract Syntax Tree (AST) | Control Flow Graph (CFG) | Data Flow Graph (DFG) |
| :---: | :---: | :---: |
| ![AST](docs/qa06/AST.png) | ![CFG](docs/qa06/CFG.png) | ![DFG](docs/qa06/DFG.png) |

## Quick Preview

Run `parallax.exe`, open `controls/sample.ts` and select `square`:
* **AST** opens the named syntax tree.
* **LSP** queries the bundled TypeScript server on a single virtual document.
* Click **3** to switch to the graph overview. *(The new tools currently use Russian labels).*

Open `examples/deep` as a folder and select `app` to inspect **CFG**, **DFG** and explicit import links. 

Run `parallax flow examples/deep app` or use `parallax history PATH` followed by `parallax diff PATH HASH_A HASH_B` in a Git repository. The test suite requires Git.

## Adapter API

Implement `parallax::languages::LanguageAdapter`, register it in `Registry::builtin()` via `register`, and pass the registry to `scan_with`. Later adapters take precedence. 

* `Grammar` accepts an extension list and a Tree-sitter `Language` factory.
* `FileIr` records language, levels, errors, fact hierarchy, line and byte ranges and limited definition-use pairs.
* `Symbols` and `calls` are separate indexed records. A name match is only an inference.
* `SEMANTIC` evidence is scoped to the requested symbol and kept outside the syntax index.

## Build & Requirements

Build with **Rust 2024**, C and C++ compilers. Use `cargo test`. 

The LSP helper requires a sibling `lsp` directory containing `node.exe`, `query.mjs` and installed dependencies from `package-lock.json` (no automatic server installation). 

See [README.ru.md](README.ru.md) for operating limits and [docs/REPORT-0.6.ru.md](docs/REPORT-0.6.ru.md) for performance benchmarks.
