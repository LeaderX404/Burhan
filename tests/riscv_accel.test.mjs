import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import test from 'node:test';
import { emit } from './reference/riscv/build.mjs';
import { linkProgram } from './reference/riscv/link.mjs';
import { emulateElf } from './reference/riscv/run.mjs';

// A framing-only fixture. It deliberately supplies no C implementation:
// the real unaccelerated executable is tested by tools/burhan verify-rv32-emulator / QEMU.
function frameApp(transport) {
  const [mode, hex] = transport.split('\n', 2);
  assert.equal(mode, '0');
  const code = Buffer.from(hex, 'hex');
  const data = Buffer.from(transport.slice(mode.length + hex.length + 2), 'utf8');
  const start = 0x20000;
  const bytes = Buffer.alloc(start + 16 + code.length + data.length);
  bytes.set([0x7f, 0x45, 0x4c, 0x46, 1, 1, 1]);
  bytes.writeUInt16LE(2, 16);
  bytes.writeUInt16LE(243, 18);
  bytes.writeUInt32LE(1, 20);
  bytes.writeUInt32LE(0x11000, 24);
  bytes.writeUInt32LE(52, 28);
  bytes.writeUInt16LE(52, 40);
  bytes.writeUInt16LE(32, 42);
  bytes.writeUInt16LE(2, 44);
  const segment = (at, address, filesz, memsz, flags) =>
    [1, 0, address, address, filesz, memsz, flags, 4096]
      .forEach((word, i) => bytes.writeUInt32LE(word, at + i * 4));
  segment(52, 0x10000, bytes.length, bytes.length, 5);
  segment(84, 0x400000, 0, 0x4000000, 6);
  bytes.writeUInt32LE(0x6f, 0x1000);
  bytes.writeUInt32LE(0x6f, 0x1010);
  [0x31565242, 0, code.length, data.length]
    .forEach((word, i) => bytes.writeUInt32LE(word, start + i * 4));
  code.copy(bytes, start + 16);
  data.copy(bytes, start + 16 + code.length);
  return bytes;
}

const fixtures = [
  ['qiyas', 'كل إنسان فان\nسقراط إنسان\n',
    'النتيجة: سقراط فان\nالبرهان: 1) كل إنسان فان 2) سقراط إنسان 3) إذن سقراط فان\n'],
  ['muadalat', '2س + 3 = 7\n', 'الحل: س = 2\n'],
];

for (const [name, input, expected] of fixtures) {
  test(`optional pure-Burhan svc acceleration produces exact ${name} output`, async () => {
    const source = await readFile(new URL(`../apps/${name}.burhan`, import.meta.url), 'utf8');
    const image = frameApp(await emit(await linkProgram(source)));
    const options = { acceleratedSvc: true };
    const result = await emulateElf(image, Buffer.from(input), options);
    assert.deepEqual(result, { status: 0, stdout: Buffer.from(expected), stderr: Buffer.alloc(0) });
    // Compiler mode and payload inconsistent with its declared length must fail closed.
    const badMode = Buffer.from(image);
    badMode.writeUInt32LE(1, 0x20004);
    await assert.rejects(emulateElf(badMode, Buffer.from(input), options), /قالب تطبيق/);
    await assert.rejects(emulateElf(image.subarray(0, -1), Buffer.from(input), options), /قالب تطبيق/);
  });
}
