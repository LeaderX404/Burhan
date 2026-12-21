import assert from 'node:assert/strict';
import test from 'node:test';
import { emulateElf } from './reference/riscv/run.mjs';
import { build, readBurhan } from './reference/riscv/build.mjs';

test('native ELF produced from Burhan runs in the Burhan emulator without QEMU', async () => {
  const image = await build(Buffer.from(await readBurhan('hello.burhan')));
  const result = await emulateElf(image);
  assert.equal(result.status, 0);
  assert.deepEqual(result.stdout, Buffer.from('سيادة\n'));
});

// Test ELF fixtures made independently of the production guest encoder.
const BASE = 0x10000;
const START = 0x1000;
function elf(words, flags = 7) {
  const image = Buffer.alloc(START + words.length * 4);
  image.set([127, 69, 76, 70, 1, 1, 1]);
  image.writeUInt16LE(2, 16);
  image.writeUInt16LE(243, 18);
  image.writeUInt32LE(1, 20);
  image.writeUInt32LE(BASE + START, 24);
  image.writeUInt32LE(52, 28);
  image.writeUInt16LE(52, 40);
  image.writeUInt16LE(32, 42);
  image.writeUInt16LE(1, 44);
  image.writeUInt32LE(1, 52);
  image.writeUInt32LE(BASE, 60);
  image.writeUInt32LE(BASE, 64);
  image.writeUInt32LE(image.length, 68);
  image.writeUInt32LE(image.length + 64, 72);
  image.writeUInt32LE(flags, 76);
  image.writeUInt32LE(0x1000, 80);
  words.forEach((word, i) => image.writeUInt32LE(word >>> 0, START + i * 4));
  return image;
}
const imm = (opcode, rd, rs, value, fn = 0) =>
  ((value & 0xfff) << 20) | (rs << 15) | (fn << 12) | (rd << 7) | opcode;
const addi = (rd, rs, value) => imm(0x13, rd, rs, value);
const reg = (fn, rd, a, b, high = 0) =>
  (high << 25) | (b << 20) | (a << 15) | (fn << 12) | (rd << 7) | 0x33;
const branch = (fn, a, b, n) =>
  ((n & 0x1000) << 19) | ((n & 0x7e0) << 20) | (b << 20) |
  (a << 15) | (fn << 12) | ((n & 30) << 7) | ((n & 0x800) >>> 4) | 0x63;
const j = (rd, n) =>
  ((n & 0x100000) << 11) | ((n & 0x7fe) << 20) |
  ((n & 0x800) << 9) | (n & 0xff000) | (rd << 7) | 0x6f;
const sw = (value, address, n) =>
  ((n & 0xfe0) << 20) | (value << 20) | (address << 15) |
  (2 << 12) | ((n & 31) << 7) | 0x23;
const lui = (rd, upper) => (upper << 12) | (rd << 7) | 0x37;
const auipc = (rd, upper) => (upper << 12) | (rd << 7) | 0x17;
const ecall = 0x73;
const exit = status => [addi(10, 0, status), addi(17, 0, 93), ecall];

test('Burhan RV32I implements every requested ALU, memory, branch and jump operation', async () => {
  const words = [];
  // Compare and trap with a distinct failure exit if register result differs.
  const check = (regNr, value, step, fn = 0) => {
    words.push(addi(8, 0, value), branch(fn, regNr, 8, 16), ...exit(step));
  };
  words.push(addi(0, 0, 42));  // x0 is still zero.
  check(0, 0, 1);
  words.push(addi(5, 0, -5), addi(6, 0, 4), reg(0, 7, 5, 6));
  check(7, -1, 2);
  words.push(reg(0, 7, 6, 5, 32));
  check(7, 9, 3);
  words.push(reg(7, 7, 5, 6));
  check(7, 0, 4);
  words.push(reg(6, 7, 5, 6));
  check(7, -1, 5);
  words.push(reg(4, 7, 5, 6));
  check(7, -1, 6);
  words.push(reg(1, 7, 5, 6));
  check(7, -80, 7);
  words.push(reg(5, 7, 5, 6, 32));
  check(7, -1, 8);
  words.push(addi(6, 0, 28), reg(5, 7, 5, 6));
  check(7, 15, 9);
  words.push(addi(6, 0, 60), reg(5, 7, 5, 6));  // Shift uses low five bits.
  check(7, 15, 10);
  check(7, 0, 11, 1);
  check(5, 0, 12, 4);
  check(7, -5, 13, 5);

  // Execute BNE backwards and only exit after a not-taken fallthrough.
  words.push(addi(9, 0, 3), addi(9, 9, -1), branch(1, 9, 0, -4));
  check(9, 0, 14);

  // JAL saves pc+4, JALR uses old rs1 even when rd=rs1 and clears bit zero.
  words.push(j(1, 8), j(0, 16), addi(1, 1, 1), imm(0x67, 1, 1, 0), 0);
  words.push(auipc(4, 0), reg(0, 7, 1, 4, 32));
  check(7, -4, 16);

  // Use LUI+ADDI for a guest address, SW/LW through BSS, then Linux write.
  const setup = words.length;
  words.push(0, 0, addi(7, 0, 90), sw(7, 11, -4), imm(0x03, 6, 11, -4, 2));
  check(6, 90, 17);
  words.push(addi(10, 0, 1), addi(11, 11, -4), addi(12, 0, 1), addi(17, 0, 64), ecall);
  check(10, 1, 18);
  words.push(...exit(0));
  const addr = BASE + START + words.length * 4 + 4;
  words[setup] = lui(11, (addr + 2048) >>> 12);
  words[setup + 1] = addi(11, 11, (addr << 20) >> 20);

  const result = await emulateElf(elf(words));
  assert.equal(result.status, 0);
  assert.equal(result.stdout.toString('utf8'), 'Z');
});

test('Burhan RV32I rejects malformed ELF, unsupported services and misaligned branches', async () => {
  const bad = elf(exit(0));
  bad.writeUInt16LE(62, 18);
  await assert.rejects(emulateElf(bad), /ELF32/);
  await assert.rejects(emulateElf(elf([addi(17, 0, 62), ecall])), /ECALL/);
  await assert.rejects(emulateElf(elf([0x0])), /تعليمة غير مدعومة/);
  await assert.rejects(emulateElf(elf([j(0, 2)])), /محاذى/);
  await assert.rejects(emulateElf(elf([lui(1, 17), sw(0, 1, 0)], 5)), /للقراءة فقط/);
});

test('Burhan RV32I reassembles split branch and jump immediates', async () => {
  const words = Array(1032).fill(0);
  // Long JAL enters the middle; conditional branch crosses 2KiB in both directions.
  words[0] = j(0, 4096);
  words[1] = branch(1, 9, 0, 2052);
  words.splice(2, 3, ...exit(0));
  words[514] = addi(9, 0, 0);
  words[515] = branch(0, 9, 0, 4 - 515 * 4);
  words[1024] = addi(9, 0, 1);
  words[1025] = j(0, 4 - 1025 * 4);
  assert.equal((await emulateElf(elf(words))).status, 0);
});

function twoSegmentElf(words) {
  const image = Buffer.alloc(0x2004);
  image.set(elf(words, 5));
  image.writeUInt16LE(2, 44);
  image.writeUInt32LE(1, 84);
  image.writeUInt32LE(0x2000, 88);
  image.writeUInt32LE(0x22000, 92);
  image.writeUInt32LE(0x22000, 96);
  image.writeUInt32LE(4, 100);
  image.writeUInt32LE(16 * 1024 * 1024, 104);
  image.writeUInt32LE(6, 108);
  image.writeUInt32LE(0x1000, 112);
  image.writeUInt32LE(0x12345678, 0x2000);
  return image;
}

test('extended RV32I executes the compiler integer, byte and halfword operations', async () => {
  const words = [];
  const check = (regNr, value, status, fn = 0) =>
    words.push(addi(8, 0, value), branch(fn, regNr, 8, 16), ...exit(status));
  const store = (fn, value, address, offset) => sw(value, address, offset) ^ ((2 ^ fn) << 12);
  words.push(addi(5, 0, -128), store(0, 5, 2, -17), imm(3, 7, 2, -17, 0));
  check(7, -128, 1);
  words.push(imm(3, 7, 2, -17, 4));
  check(7, 128, 2);
  words.push(lui(5, 8), addi(5, 5, 1), store(1, 5, 2, -18), imm(3, 7, 2, -18, 1));
  words.push(lui(8, 0xffff8), addi(8, 8, 1), branch(0, 7, 8, 16), ...exit(3));
  words.push(imm(3, 7, 2, -18, 5), branch(0, 7, 5, 16), ...exit(4));
  words.push(addi(5, 0, -1), addi(6, 0, 1), reg(2, 7, 5, 6));
  check(7, 1, 5);
  words.push(reg(3, 7, 5, 6));
  check(7, 0, 6);
  words.push(imm(0x13, 7, 5, 1, 2));
  check(7, 1, 7);
  words.push(imm(0x13, 7, 6, -1, 3));
  check(7, 1, 8);
  words.push(imm(0x13, 7, 5, 0x5a, 7));
  check(7, 0x5a, 9);
  words.push(imm(0x13, 7, 7, 0x1, 6));
  check(7, 0x5b, 10);
  words.push(imm(0x13, 7, 7, -1, 4));
  check(7, -0x5c, 11);
  words.push(imm(0x13, 7, 6, 31, 1), imm(0x13, 9, 7, 31, 5));
  check(9, 1, 12);
  words.push(imm(0x13, 9, 7, 0x41f, 5));
  check(9, -1, 13);
  check(9, 1, 14, 7);
  check(7, -1, 15, 6);

  // High BSS address receives only one real page; neighbouring bytes start zero.
  words.push(lui(6, 0x101f), addi(5, 0, 0x7e), store(0, 5, 6, 0), imm(3, 7, 6, 0, 2));
  check(7, 0x7e, 16);
  words.push(lui(6, 0x22), imm(3, 7, 6, 0, 2), lui(8, 0x12345), addi(8, 8, 0x678));
  words.push(branch(0, 7, 8, 16), ...exit(17), ...exit(0));
  assert.equal((await emulateElf(twoSegmentElf(words))).status, 0);
});

test('guest read consumes only provided binary stdin and guest writes separate streams', async () => {
  const words = [
    addi(10, 0, 0), addi(11, 2, -16), addi(12, 0, 10), addi(17, 0, 63), ecall,
    addi(12, 10, 0), addi(10, 0, 2), addi(17, 0, 64), ecall,
    addi(10, 0, 1), ecall,
    addi(10, 0, 0), addi(17, 0, 63), ecall, addi(17, 0, 93), ecall,
  ];
  const input = Buffer.from([0, 0xff, 0x0a, 120]);
  const result = await emulateElf(twoSegmentElf(words), input);
  assert.equal(result.status, 0);
  assert.deepEqual(result.stdout, input);
  assert.deepEqual(result.stderr, input);
});

test('loader rejects overlapping mapped ranges and cannot execute a writable stack', async () => {
  const overlap = twoSegmentElf(exit(0));
  overlap.writeUInt32LE(BASE + START, 92);
  await assert.rejects(emulateElf(overlap), /متداخلة/);
  await assert.rejects(emulateElf(twoSegmentElf([imm(0x67, 0, 2, 0)])), /صلاحية/);
});
