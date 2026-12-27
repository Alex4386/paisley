// Disassembles an ARM range of a PE with Xcode's llvm-objdump (macOS; ../disasm.mjs needs rustup's llvm-tools):
// wraps the bytes in a minimal ELF32 (EM_ARM).
// usage: node dis.mjs <pe> <rva|va> <bytes> [thumb]
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { loadPe } from './pe.mjs';
const [file, at, nStr, mode] = process.argv.slice(2);
const pe = loadPe(file);
let rva = Number(at); if (rva >= pe.base) rva -= pe.base;
const n = Number(nStr);
const code = pe.img.subarray(rva, rva + n);
const shstr = Buffer.from('\0.text\0.shstrtab\0', 'latin1');
const ehsz = 52, shsz = 40;
const codeOff = ehsz, strOff = codeOff + code.length, shOff = (strOff + shstr.length + 3) & ~3;
const elf = Buffer.alloc(shOff + shsz * 3);
elf.write('\x7fELF', 0, 'latin1'); elf[4] = 1; elf[5] = 1; elf[6] = 1;
elf.writeUInt16LE(1, 16); elf.writeUInt16LE(40, 18); elf.writeUInt32LE(1, 20);
elf.writeUInt32LE(shOff, 32); elf.writeUInt32LE(0x05000000, 36);
elf.writeUInt16LE(ehsz, 40); elf.writeUInt16LE(shsz, 46); elf.writeUInt16LE(3, 48); elf.writeUInt16LE(2, 50);
code.copy(elf, codeOff); shstr.copy(elf, strOff);
const sh = (i, name, type, flags, addr, off, size) => { const o = shOff + i * shsz; elf.writeUInt32LE(name, o); elf.writeUInt32LE(type, o + 4); elf.writeUInt32LE(flags, o + 8); elf.writeUInt32LE(addr, o + 12); elf.writeUInt32LE(off, o + 16); elf.writeUInt32LE(size, o + 20); elf.writeUInt32LE(4, o + 32); };
sh(1, 1, 1, 6, pe.base + rva, codeOff, code.length);
sh(2, 7, 3, 0, 0, strOff, shstr.length);
const tmp = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'dis-')), 'code.elf');
fs.writeFileSync(tmp, elf);
const objdump = execFileSync('xcrun', ['--find', 'llvm-objdump']).toString().trim();
const out = execFileSync(objdump, ['-d', `--triple=${mode === 'thumb' ? 'thumbv4t' : 'armv4t'}`, tmp]).toString();
for (const line of out.split('\n').filter((l) => /^\s+[0-9a-f]+:/.test(l))) {
  const m = /^\s+([0-9a-f]+):\s+([0-9a-f ]+?)\s{2,}(.*)$/.exec(line);
  console.log(m ? `${m[1]}  ${m[3]}` : line);
}
