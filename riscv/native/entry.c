/* Native Linux startup and deterministic ELF32 transport. */
#include <stdint.h>
#define BASE 0x10000u
#define APP 0x30000u
#define ARENA 0x400000u
#define HEAPEND 0x4400000u
#define PREFIX (APP - BASE)
#define MAGIC 0x31565242u
#define CAP (4u * 1024u * 1024u)
#define HEAD 116u

extern void rv_init(const char *, uint32_t, _Bool);
extern void rv_finish(void);
extern char __rv_heap_start[];
static unsigned char *captured;
static uint32_t used;
static uintptr_t heap_next;

static int32_t syscall3(uint32_t id, uint32_t a, uintptr_t b, uint32_t c) {
    register uint32_t a7 __asm__("a7") = id;
    register uint32_t a0 __asm__("a0") = a;
    register uintptr_t a1 __asm__("a1") = b;
    register uint32_t a2 __asm__("a2") = c;
    __asm__ volatile ("ecall" : "+r"(a0) : "r"(a1), "r"(a2), "r"(a7) : "memory");
    return (int32_t)a0;
}
__attribute__((noreturn)) static void leave(uint32_t status) {
    (void)syscall3(93, status, 0, 0);
    for (;;) { __asm__ volatile (""); }
}
__attribute__((noreturn)) void rv_fail(const char *s) {
    uint32_t n = 0;
    while (s[n]) ++n;
    (void)syscall3(64, 2, (uintptr_t)s, n);
    (void)syscall3(64, 2, (uintptr_t)"\n", 1);
    leave(1);
}
int32_t rv_read(void *ptr, uint32_t len) {
    int32_t n;
    do { n = syscall3(63, 0, (uintptr_t)ptr, len); } while (n == -4);
    return n;
}
static void write_fd(uint32_t fd, const void *ptr, uint32_t len) {
    const unsigned char *bytes = ptr;
    while (len) {
        int32_t written = syscall3(64, fd, (uintptr_t)bytes, len);
        if (written == -4) continue;
        if (written <= 0 || (uint32_t)written > len) rv_fail("فشلت كتابة الخرج.");
        bytes += (uint32_t)written;
        len -= (uint32_t)written;
    }
}
void rv_write(const void *ptr, uint32_t len) {
    if (!captured) { write_fd(1, ptr, len); return; }
    if (len > CAP - used) rv_fail("خرج وسيط المترجم أكبر من الحد.");
    const unsigned char *bytes = ptr;
    for (uint32_t i = 0; i < len; ++i) captured[used + i] = bytes[i];
    used += len;
}
void *rv_alloc(unsigned long len) {
    uintptr_t next = heap_next ? heap_next : (uintptr_t)__rv_heap_start;
    if (len > HEAPEND - next) rv_fail("تجاوز مخزن تشغيل برهان.");
    uintptr_t end = (next + len + 15u) & ~(uintptr_t)15u;
    if (end > HEAPEND) rv_fail("تجاوز مخزن تشغيل برهان.");
    heap_next = end;
    return (void *)next;
}
static int nibble(unsigned char c) {
    if (c >= '0' && c <= '9') return c - '0';
    if (c >= 'a' && c <= 'f') return c - 'a' + 10;
    if (c >= 'A' && c <= 'F') return c - 'A' + 10;
    return -1;
}
static void put_u32(unsigned char *bytes, uint32_t value) {
    for (uint32_t i = 0; i < 4; ++i) { bytes[i] = (unsigned char)value; value >>= 8; }
}
static void package(void) {
    if (used < 8u || (captured[0] != '0' && captured[0] != '1') || captured[1] != '\n')
        rv_fail("وضع ملف ELF مفقود في خرج المترجم.");
    uint32_t end = 2;
    while (end < used && captured[end] != '\n') {
        if (nibble(captured[end]) < 0) rv_fail("خرج تعليمات ELF السداسي غير صالح.");
        ++end;
    }
    uint32_t digits = end - 2;
    if (end == used || !digits || (digits & 7u)) rv_fail("طول خرج تعليمات RV32I غير صالح.");
    uint32_t code = digits >> 1, meta = used - (end + 1u);
    if (code + meta > ARENA - APP - 16u) rv_fail("خرج التطبيق يتجاوز مجال ELF.");
    uint32_t size = PREFIX + 16u + code + meta;
    const unsigned char *template = (const unsigned char *)BASE;
    unsigned char elf[HEAD], header[16];
    for (uint32_t i = 0; i < HEAD; ++i) elf[i] = template[i];
    put_u32(elf + 68, size);
    put_u32(elf + 72, size);
    put_u32(header, MAGIC);
    put_u32(header + 4, captured[0] - '0');
    put_u32(header + 8, code);
    put_u32(header + 12, meta);
    write_fd(1, elf, HEAD);
    write_fd(1, template + HEAD, PREFIX - HEAD);
    write_fd(1, header, 16);
    unsigned char chunk[512];
    for (uint32_t start = 0; start < code;) {
        uint32_t n = code - start;
        if (n > sizeof chunk) n = sizeof chunk;
        for (uint32_t i = 0; i < n; ++i) {
            uint32_t j = 2u + ((start + i) << 1);
            chunk[i] = (unsigned char)((nibble(captured[j]) << 4) | nibble(captured[j + 1]));
        }
        write_fd(1, chunk, n);
        start += n;
    }
    write_fd(1, captured + end + 1u, meta);
}
__attribute__((noreturn)) void rv_entry(void) {
    const volatile uint32_t *h = (const volatile uint32_t *)APP;
    uint32_t mode = h[1], code = h[2], meta = h[3];
    if (h[0] != MAGIC || mode > 1u || !code || (code & 3u) ||
        code > ARENA - APP - 16u || meta > ARENA - APP - 16u - code)
        rv_fail("ترويسة تطبيق برهان RV32I غير صالحة.");
    if (mode) captured = rv_alloc(CAP);
    rv_init((const char *)(APP + 16u + code), meta, (_Bool)mode);
    void (*run)(void) = (void (*)(void))(APP + 16u);
    run();
    rv_finish();
    if (mode) package();
    leave(0);
}
