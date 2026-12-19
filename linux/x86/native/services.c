/* Reuse exactly the same value machine as RV32I, without changing its source/seed.
   The Linux target adds its own service numbers without changing BFS semantics. */
#define svc shared_i386_svc
#include "../../../riscv/native/svc.c"
#undef svc

extern int32_t linux_sys(uint32_t,uint32_t,uintptr_t,uint32_t);
extern int32_t linux_read(uint32_t,void *,uint32_t);
extern int linux_write(uint32_t,const void *,uint32_t);
extern const char *linux_arg(uint32_t);
extern __attribute__((noreturn)) void linux_exit(uint32_t);

static int valid_utf8(const unsigned char *s, uint32_t size) {
    uint32_t i=0;
    while(i<size) {
        unsigned c=s[i++], n, lo=0x80, hi=0xbf;
        if(c<=0x7f) continue;
        if(c>=0xc2&&c<=0xdf) n=1;
        else if(c>=0xe0&&c<=0xef) { n=2; if(c==0xe0) lo=0xa0; if(c==0xed) hi=0x9f; }
        else if(c>=0xf0&&c<=0xf4) { n=3; if(c==0xf0) lo=0x90; if(c==0xf4) hi=0x8f; }
        else return 0;
        if(n>size-i||s[i]<lo||s[i]>hi) return 0;
        ++i;
        while(--n) if((s[i++]&0xc0)!=0x80) return 0;
    }
    return 1;
}
static uint32_t open_mode(Val name, uint32_t flags, uint32_t mode) {
    unsigned long len;
    const char *path=v_string(name,&len);
    if(!len||len>4095) rv_fail("Linux: طول المسار غير صالح.");
    for(uint32_t i=0;i<len;i++) if(!path[i]) rv_fail("Linux: المسار يحوي بايتًا صفريًا.");
    int32_t fd;
    do { fd=linux_sys(5,(uintptr_t)path,flags,mode); } while(fd==-4);
    if(fd<0) rv_fail("Linux: تعذّر فتح الملف.");
    return (uint32_t)fd;
}
static Val read_file(Val path) {
    uint32_t fd=open_mode(path,0,0), len=0;
    static unsigned char data[IO_LIMIT+1];
    for(;;) {
        int32_t count=linux_read(fd,data+len,IO_LIMIT+1-len);
        if(count<0) rv_fail("Linux: تعذّرت قراءة الملف.");
        if(!count) break;
        len+=(uint32_t)count;
        if(len>IO_LIMIT) rv_fail("Linux: الملف يتجاوز 4 ميغابايت.");
    }
    (void)linux_sys(6,fd,0,0);
    if(!valid_utf8(data,len)) rv_fail("Linux: الملف ليس نص UTF-8 صالحًا.");
    return v_text((const char *)data,len);
}
static Val write_file(Val path, Val text) {
    unsigned long len;
    const char *data=v_string(text,&len);
    if(!valid_utf8((const unsigned char *)data,len)) rv_fail("Linux: النص المراد حفظه ليس UTF-8 صالحًا.");
    uint32_t fd=open_mode(path,1u|64u|512u,0600); /* O_WRONLY | O_CREAT | O_TRUNC */
    int written=linux_write(fd,data,len);
    int32_t closed=linux_sys(6,fd,0,0);
    if(!written||closed<0) rv_fail("Linux: تعذّرت كتابة الملف.");
    return v_bool(1);
}
#ifdef BURHAN_NATIVE_SLOT
#include "slot-elf.h"
#endif
uint32_t linux_svc(uint32_t id) {
    if(id<58||id>62) {
        if(id>=50&&id<=52) rv_fail("BFS غير متاح في هدف Linux؛ استخدم دوال لينكس_ للملفات.");
        return shared_i386_svc(id);
    }
    if(!fuel) rv_fail("تجاوز حد خطوات التنفيذ");
    --fuel;
    if(id==58) { push(read_file(pop())); return 0; }
    if(id==59) { Val content=pop(), path=pop(); push(write_file(path,content)); return 0; }
    if(id==62) {
#ifdef BURHAN_NATIVE_SLOT
        Val payload=pop(), name=pop();
        push(linux_make_elf(name,payload));
        return 0;
#else
        rv_fail("خدمة البناء الذاتي متاحة في بذرة Linux فقط.");
#endif
    }
    VInt number=v_integer(pop());
    if(id==61) {
        if(number<0||number>255) rv_fail("Linux: حالة الخروج يجب أن تكون بين 0 و255.");
        linux_exit((uint32_t)number);
    }
    if(number<0||number>4294967295LL) rv_fail("Linux: رقم الوسيط خارج المجال.");
    const char *arg=linux_arg((uint32_t)number);
    uint32_t len=0;
    if(arg) {
        while(arg[len]) ++len;
        if(!valid_utf8((const unsigned char *)arg,len)) rv_fail("Linux: الوسيط ليس UTF-8 صالحًا.");
    }
    push(arg?v_text(arg,len):0);
    return 0;
}
