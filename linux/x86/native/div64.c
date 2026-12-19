/* The i386 target does not need a 32-bit libc or libgcc installation.
   Implements the two freestanding GCC helpers required by values.c. */
typedef unsigned long long U64;
typedef long long I64;
static U64 magnitude(I64 x) { return x<0 ? 0ULL-(U64)x : (U64)x; }
static U64 divmod(U64 a, U64 b, U64 *remainder) {
    if(!b) __builtin_trap();
    U64 q=0, bit=1;
    while(b<=a>>1) { b<<=1; bit<<=1; }
    do {
        if(a>=b) { a-=b; q|=bit; }
        b>>=1; bit>>=1;
    } while(bit);
    *remainder=a;
    return q;
}
I64 __divdi3(I64 a,I64 b) {
    U64 r,q=divmod(magnitude(a),magnitude(b),&r);
    return (I64)(((a<0)!=(b<0))?0ULL-q:q);
}
I64 __moddi3(I64 a,I64 b) {
    U64 r;
    (void)divmod(magnitude(a),magnitude(b),&r);
    return (I64)(a<0?0ULL-r:r);
}
