# mvnsmart

A Windows CE 5.0 ARM userland emulator, built to run Korean car navigation software without the device.

- [`wince/`](wince/) is the emulator: an ARMv4T interpreter and a reimplementation of what a CE process sees
  (loader, kernel, file system, registry, GWES, CRT, and the MFC for CE runtime), in Rust. It runs in the browser
  (WebAssembly plus a TypeScript shell), headless (`wince-run`), and natively through a C API. See
  [`wince/ARCHITECTURE.md`](wince/ARCHITECTURE.md).
- [`apps/apple/`](apps/apple/) is the native macOS and iOS client.

## Building

```
cd wince
cargo test --workspace        # Rust core, HLE, FFI and runner
npm install
npm run build                 # wasm core + web shell into wince/dist
npm run dev                   # web shell dev server
```

`wince-run --help` (in `wince/target/release` after `cargo build --release`) lists the headless runner's options.

This project started as a fork of RetroTick, a browser x86 emulator; its code has since been removed.
