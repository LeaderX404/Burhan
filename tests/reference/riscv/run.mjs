import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { compile, runModule, runRV32Native } from '../wasm/build.mjs';

const modules = new Map();
async function emulatorModule(source, acceleratedSvc) {
  if (!modules.has(acceleratedSvc)) {
    modules.set(acceleratedSvc, (async () => {
      const seed = await readFile(new URL('../../../wasm/compiler.wasm', import.meta.url));
      return WebAssembly.compile(await compile(seed, source));
    })());
  }
  return modules.get(acceleratedSvc);
}

export async function emulateElf(image, stdin = new Uint8Array(), { acceleratedSvc = false } = {}) {
  if (!(image instanceof Uint8Array) || image.length > 524288) {
    throw new Error('RV32I: حجم صورة ELF خارج الحد.');
  }
  if (!(stdin instanceof Uint8Array) || stdin.length > 524288) {
    throw new Error('RV32I: حجم الإدخال خارج الحد.');
  }
  let source = await readFile(new URL('../../../riscv/emulator.burhan', import.meta.url), 'utf8');
  const binary = Buffer.from(image);
  let input = binary.toString('hex') + '\n';
  if (acceleratedSvc) {
    const start = 0x20000;
    if (binary.length < start + 20 || binary.readUInt32LE(start) !== 0x31565242
        || binary.readUInt32LE(start + 4) !== 0
        || binary.readUInt32LE(24) !== 0x11000
        || binary.readUInt32LE(28) !== 52 || binary.readUInt16LE(44) !== 2
        || binary.readUInt32LE(52) !== 1 || binary.readUInt32LE(56) !== 0
        || binary.readUInt32LE(60) !== 0x10000
        || binary.readUInt32LE(68) !== binary.length || binary.readUInt32LE(72) !== binary.length
        || binary.readUInt32LE(76) !== 5
        || binary.readUInt32LE(84) !== 1 || binary.readUInt32LE(92) !== 0x400000
        || binary.readUInt32LE(100) !== 0 || binary.readUInt32LE(108) !== 6
        || (binary.readUInt32LE(0x1000) & 4095) !== 0x6f
        || (binary.readUInt32LE(0x1010) & 4095) !== 0x6f) {
      throw new Error('RV32I: تسريع svc يدعم قالب تطبيق برهان، لا قالب بذرة المترجم.');
    }
    const size = binary.readUInt32LE(start + 8);
    const data = start + 16 + size;
    if (size < 4 || size % 4 || data > binary.length
        || data + binary.readUInt32LE(start + 12) !== binary.length) {
      throw new Error('RV32I: حدود قالب تطبيق التسريع غير صالحة.');
    }
    const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
    const metadata = decoder.decode(binary.subarray(data));
    input += '\n' + size + '\n' + [...metadata].length + '\n' + metadata + decoder.decode(stdin);
    const services = await readFile(new URL('../../../riscv/services.burhan', import.meta.url), 'utf8');
    const stub = /# @rv32-svc-standalone\n[\s\S]*?# @rv32-svc-end/u;
    if (!stub.test(source)) throw new Error('RV32I: نقطة ربط تسريع svc غير موجودة.');
    source = source.replace(stub, () => services.trimEnd());
  } else {
    input += Buffer.from(stdin).toString('hex') + '\n';
  }
  const module = await emulatorModule(source, acceleratedSvc);
  const result = await (acceleratedSvc ? runModule : runRV32Native)(module, input);
  const match = /^(0|[1-9][0-9]{0,2})\n((?:[0-9a-f]{2})*)\n((?:[0-9a-f]{2})*)\n([\s\S]*)$/u.exec(result);
  if (!match || Number(match[1]) > 255 || (!acceleratedSvc && match[4])) {
    throw new Error('RV32I: صيغة خرج المحاكي غير صالحة.');
  }
  return {
    status: Number(match[1]),
    stdout: acceleratedSvc ? Buffer.from(match[4], 'utf8') : Buffer.from(match[2], 'hex'),
    stderr: Buffer.from(match[3], 'hex'),
  };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    const args = process.argv.slice(2);
    const acceleratedSvc = args[0] === '--accelerated-svc';
    if (acceleratedSvc) args.shift();
    if (args.length !== 1) throw new Error('node riscv/run.mjs [--accelerated-svc] PROGRAM.riscv');
    const stdin = [];
    let bytes = 0;
    if (!process.stdin.isTTY) {
      for await (const chunk of process.stdin) {
        bytes += chunk.length;
        if (bytes > 524288) throw new Error('RV32I: حجم الإدخال خارج الحد.');
        stdin.push(chunk);
      }
    }
    const result = await emulateElf(await readFile(args[0]), Buffer.concat(stdin, bytes), { acceleratedSvc });
    process.stdout.write(result.stdout);
    process.stderr.write(result.stderr);
    process.exitCode = result.status;
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
