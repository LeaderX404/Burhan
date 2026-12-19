/* The compiler and CLI choose payload and destination. This adapter only
   transports bytes into the fixed Linux program slot. No compiler rules here. */
#define ELF_BASE 0x08048000u
#define ELF_HEAD 180u /* ELF32 header + four program headers */
#define AT_APP_PH (52u+64u)
static uint32_t read32(const unsigned char *p) {
    return (uint32_t)p[0]|((uint32_t)p[1]<<8)|((uint32_t)p[2]<<16)|((uint32_t)p[3]<<24);
}
static void put32(unsigned char *p,uint32_t n) {
    for(unsigned i=0;i<4;i++) { p[i]=(unsigned char)n; n>>=8; }
}
static int hex_nibble(unsigned char c) {
    if(c>='0'&&c<='9') return c-'0';
    if(c>='a'&&c<='f') return c-'a'+10;
    return -1;
}
static Val linux_make_elf(Val dest, Val text) {
    unsigned long total;
    const char *transport=v_string(text,&total);
    uint32_t line=0;
    while(line<total&&transport[line]!='\n') {
        if(hex_nibble((unsigned char)transport[line])<0) rv_fail("حمولة Linux السداسية غير صالحة.");
        ++line;
    }
    if(!line||line==total||line>524288u||(line&1u)) rv_fail("طول شيفرة Linux غير صالح.");
    uint32_t code=line/2, meta=total-line-1;
    const unsigned char *base=(const unsigned char *)ELF_BASE;
    uint32_t prefix=read32(base+52+16);
    if(read32(base)!=0x464c457fu||read32(base+AT_APP_PH+8)!=0x10000000u||prefix<ELF_HEAD||prefix>131072u)
        rv_fail("ترويسة قالب Linux غير صالحة.");
    uint32_t appoff=(prefix+4095u)&~4095u;
    unsigned char head[ELF_HEAD], slot[16]={0}, temp[512];
    for (uint32_t i=0;i<ELF_HEAD;i++) head[i]=base[i];
    put32(head+32,0);       /* section table not needed for execution */
    put32(head+46,0); put32(head+48,0);
    put32(head+AT_APP_PH+4,appoff);
    put32(head+AT_APP_PH+16,16+code+meta);
    put32(head+AT_APP_PH+20,16+code+meta);
    put32(slot,0x314c5242u); put32(slot+4,code); put32(slot+8,meta);
    uint32_t fd=open_mode(dest,1u|64u|128u,0700); /* O_EXCL: no overwrite */
    if(!linux_write(fd,head,ELF_HEAD)||!linux_write(fd,base+ELF_HEAD,prefix-ELF_HEAD))
        rv_fail("تعذّرت كتابة الملف التنفيذي.");
    for(uint32_t j=0;j<sizeof temp;j++) temp[j]=0;
    for(uint32_t pad=appoff-prefix;pad;) {
        uint32_t n=pad>sizeof temp?sizeof temp:pad;
        if(!linux_write(fd,temp,n)) rv_fail("تعذّرت كتابة حشو ELF.");
        pad-=n;
    }
    if(!linux_write(fd,slot,sizeof slot)) rv_fail("تعذّرت كتابة ترويسة الحمولة.");
    for(uint32_t at=0;at<code;) {
        uint32_t n=code-at>sizeof temp?sizeof temp:code-at;
        for(uint32_t i=0;i<n;i++) {
            uint32_t j=2*(at+i);
            temp[i]=(unsigned char)((hex_nibble(transport[j])<<4)|hex_nibble(transport[j+1]));
        }
        if(!linux_write(fd,temp,n)) rv_fail("تعذّرت كتابة تعليمات ELF.");
        at+=n;
    }
    if(!linux_write(fd,transport+line+1,meta)||linux_sys(6,fd,0,0)<0)
        rv_fail("تعذّرت كتابة ثوابت ELF.");
    return v_bool(1);
}
