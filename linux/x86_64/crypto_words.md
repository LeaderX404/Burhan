# Raw cryptographic word primitives (Linux/x86-64)

`core.burhan` contains fixed opcodes, as the original native word core.
The AES block primitive takes (key pointer, block pointer, output pointer);
arguments are popped in reverse order, results are one machine-stack slot.
All pointers originate in runtime-owned, checked byte-list buffers.

* 139: push RBX, CPUID EAX=1, ECX bit 25 (AES-NI), restore RBX, push boolean.
* 140: load input and key with MOVDQU, PXOR. For RCON =
  01,02,04,08,10,20,40,80,1b,36, expand a round key using
  AESKEYGENASSIST, PSHUFD ff, three PSLLDQ 4 and PXOR operations; AESENC
  for the first 9 rounds and AESENCLAST for the 10th. Store MOVDQU
  result and PXOR-zero the four XMM working registers.
* 141: accumulate zero-extended u32 × u32 into a raw u64 word.
* 142: multiply a raw u64 word by an unsigned u32 and accumulate into
  another raw u64 word.
* 143: logical right shift of a raw u64 word by 16 to obtain its carry.

AES is guarded by CPUID before instruction 140 is executed. In the X25519
convolution all limbs are 0..65535, at most 16 products per accumulator;
even after the factor 38 folding, the unsigned accumulator is below 2^43.
The carry fits the native i32-word return contract. The ladder has fixed
255 rounds and mask-based conditional swaps; inverse exponent is public.
Arithmetic and GHASH use fixed loops, not secret-indexed tables. These
properties and known-answer tests are not a formal proof of constant time
or secure erasure in the managed Burhan heap. Independent timing/security
review remains required.

Only fixed machine bytes and Burhan sources are used by the build.
