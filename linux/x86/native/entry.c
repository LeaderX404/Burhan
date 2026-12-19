#include "../../../riscv/native/svc.h"

#define ARENA (64u * 1024u * 1024u)
static unsigned char arena[ARENA] __attribute__((aligned(16)));
static uint32_t used;
static uint32_t argc;
static const char *const *argv;
extern const char burhan_meta[], burhan_meta_end[];
extern void burhan_code(void);

int32_t linux_sys(uint32_t id, uint32_t a, uintptr_t b, uint32_t c) {
    __asm__ volatile ("int $0x80" : "+a"(id) : "b"(a), "c"(b), "d"(c) : "memory","cc");
    return (int32_t)id;
}
__attribute__((noreturn)) void linux_exit(uint32_t status) {
    (void)linux_sys(1,status,0,0);
    __builtin_trap();
}
int32_t linux_read(uint32_t fd, void *ptr, uint32_t len) {
    int32_t r;
    do { r=linux_sys(3,fd,(uintptr_t)ptr,len); } while(r==-4);
    return r;
}
int linux_write(uint32_t fd, const void *ptr, uint32_t len) {
    const unsigned char *s=ptr;
    while(len) {
        int32_t n=linux_sys(4,fd,(uintptr_t)s,len);
        if(n==-4) continue;
        if(n<=0||(uint32_t)n>len) return 0;
        len-=(uint32_t)n;
        s+=(uint32_t)n;
    }
    return 1;
}
void rv_fail(const char *s) {
    uint32_t len=0;
    while(s[len]) ++len;
    (void)linux_write(2,s,len);
    (void)linux_write(2,"\n",1);
    linux_exit(1);
}
int32_t rv_read(void *ptr, uint32_t len) { return linux_read(0,ptr,len); }
void rv_write(const void *ptr, uint32_t len) {
    if(!linux_write(1,ptr,len)) rv_fail("Linux: فشلت كتابة الخرج.");
}
void *rv_alloc(unsigned long len) {
    if(len>ARENA-used) rv_fail("Linux: تجاوز مخزن تشغيل برهان.");
    void *out=arena+used;
    used+=(len+15u)&~15u;
    return out;
}
const char *linux_arg(uint32_t index) { return index<argc?argv[index]:0; }
__attribute__((noreturn)) void linux_entry(const uintptr_t *stack) {
    argc=stack[0];
    argv=(const char *const *)(stack+1);
#ifdef BURHAN_NATIVE_SLOT
    const uint32_t *header=(const uint32_t *)0x10000000u;
    uint32_t code=header[1], meta=header[2];
    if(header[0]!=0x314c5242u||!code||code>262144u||meta>4u*1024u*1024u||header[3]!=0)
        rv_fail("ترويسة حمولة Linux غير صالحة.");
    rv_init((const char *)(header+4)+code,meta,0);
    ((void (*)(void))(header+4))();
#else
    rv_init(burhan_meta,(uint32_t)((uintptr_t)burhan_meta_end-(uintptr_t)burhan_meta),0);
    burhan_code();
#endif
    rv_finish();
    linux_exit(0);
}
