# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

A Windows CE 5.0 ARM userland emulator. `wince/` holds the emulator (Rust workspace plus a TypeScript web shell);
`apps/apple/` holds the native macOS and iOS client. `wince/ARCHITECTURE.md` describes the crates, packages and
design.

## Commands

Run from `wince/`:

- `cargo test --workspace` — Rust tests (core, hle, ffi, runner)
- `cargo build --release -p wince-runner` — the headless runner, `target/release/wince-run`
- `npm run wasm` — build `wince_ffi.wasm` into `public/` and check its ABI
- `npm run check` — TypeScript type check; `npm run build` — wasm plus the web shell
- `wince-run --mount "\Storage Card=DIR" --run "\Storage Card\Bin\APP.exe" --seconds 25 --frames OUT` — run an app
  headlessly, writing screen frames as PNG; `--trace-api`, `--tap X,Y@S`, `--profile-pc N` help debugging

## Generic Emulator Rule

This is a **generic Windows CE emulator**, not an emulator for one application. Every fix and every API
implementation must benefit **all** executables, never just one. Never add app-specific hacks or workarounds. When
something doesn't work for a particular app, find out what Windows CE actually does (Microsoft docs, public headers,
the real DLL's code) and implement the correct behavior. The app's misbehavior is a symptom — fix the root cause in
the emulator.

## Code Style Rules

1. **File size limit**: Keep each hand-written file under 500 lines. When a file grows beyond this, split
   independent functionality into separate files. Generated tables (such as `hle/src/mfc/ordinals.rs`) are exempt.
2. **Constants in shared locations**: Define Windows constants (message codes, style flags, struct sizes and
   offsets) in shared constants/layout modules, not scattered across handler files.
3. **Never guess constants**: Look up values, argument counts and struct layouts in Microsoft documentation or
   public headers, and define them as named constants instead of magic numbers.

## Shell Command Rules

1. **No multi-command bash lines**: Never chain multiple commands on a single line (`&&`, `||`, `;`, `|`). On this
   system, multi-command bash lines always require explicit user approval, which is slow and disruptive. Instead,
   write a temporary script that performs all the steps and run it with a single command. If bash is absolutely
   necessary, always use the same filename `temp_script.sh` so that only one approval is needed.
2. **Never use `sed`** to edit files: use the Edit tool, or handle text transformations in scripts.
