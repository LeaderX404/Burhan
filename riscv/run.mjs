import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { runBurhan } from './build.mjs';

export async function emulateElf(image) {
  if (!(image instanceof Uint8Array) || image.length > 16384) {
    throw new Error('RV32I: حجم صورة ELF خارج الحد.');
  }
  const source = await readFile(new URL('./emulator.burhan', import.meta.url), 'utf8');
  const input = Buffer.from(image).toString('hex') + '\n';
  const result = await runBurhan(source, input);
  const match = /^(0|[1-9][0-9]{0,2})\n((?:[0-9a-f]{2})*)\n$/u.exec(result);
  if (!match || Number(match[1]) > 255) {
    throw new Error('RV32I: صيغة خرج المحاكي غير صالحة.');
  }
  return { status: Number(match[1]), stdout: Buffer.from(match[2], 'hex') };
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  try {
    if (process.argv.length !== 3) throw new Error('node riscv/run.mjs hello.riscv');
    const result = await emulateElf(await readFile(process.argv[2]));
    process.stdout.write(result.stdout);
    process.exitCode = result.status;
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
