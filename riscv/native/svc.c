#include "svc.h"
#include "values.h"

#define STACK_LIMIT 65536u
#define FRAME_LIMIT 1024u
#define LOCAL_LIMIT 65536u
#define IO_LIMIT (4u * 1024u * 1024u)
#define FUEL_LIMIT 100000000u

typedef struct { Val value; unsigned char assigned; } Slot;
typedef struct { Slot *slots; uint32_t cap, used, base, line; } Frame;
typedef struct { const char *text; uint32_t len; Val cached; } Constant;

static Val stack[STACK_LIMIT];
static Frame frames[FRAME_LIMIT];
static uint32_t sp, nf, fuel, out_bytes;
static Constant *constants;
static uint32_t nc;
static char input[IO_LIMIT];
static uint32_t input_start, input_end;
static unsigned char input_eof;

static Frame *frame(void) { return &frames[nf-1]; }
uint32_t rv_line(void) { return nf ? frame()->line : 0; }

static void push(Val v) {
    if (sp==STACK_LIMIT) rv_fail("تجاوز مكدس القيم");
    stack[sp++]=v;
}
static uint32_t take(uint32_t n) {
    if (n>sp-frame()->base) rv_fail("وسائط ناقصة أو مكدس القيم فارغ");
    sp-=n;
    return sp;
}
static Val pop(void) { return stack[take(1)]; }

static void reserve(Frame *f, uint32_t want) {
    if (want>LOCAL_LIMIT) rv_fail("عدد المتغيرات يتجاوز الحد");
    if (want<=f->cap) return;
    uint32_t cap=f->cap?f->cap:4;
    while(cap<want) cap*=2;
    Slot *new_slots=rv_alloc((unsigned long)cap*sizeof(Slot));
    for(uint32_t i=0;i<f->used;i++) new_slots[i]=f->slots[i];
    for(uint32_t i=f->used;i<cap;i++) new_slots[i].assigned=0;
    f->cap=cap;
    f->slots=new_slots;
}

static void store(Frame *f,uint32_t n,Val v) {
    reserve(f,n+1);
    while(f->used<n) f->slots[f->used++].assigned=0;
    f->slots[n].value=v;
    f->slots[n].assigned=1;
    if(f->used==n) f->used++;
}

static Val load(const Frame *f,uint32_t n) {
    if(n>=f->used||!f->slots[n].assigned) rv_fail("قراءة متغير قبل تهيئته");
    return f->slots[n].value;
}

static Val constant(uint32_t n, unsigned quoted) {
    if(n>=nc) rv_fail("ثابت غير موجود");
    Constant *c=&constants[n];
    if(!c->len || quoted!=(c->text[0]=='"')) rv_fail("نوع ثابت غير صحيح");
    if(c->cached) return c->cached;
    const char *s=c->text;
    uint32_t len=c->len;
    if(!quoted){
        c->cached=v_num(v_text(s,len),0);
        return c->cached;
    }
    if(len<2 || s[len-1]!='"') rv_fail("نص ثابت غير مغلق");
    char *tmp=rv_alloc(len);
    uint32_t k=0;
    for(uint32_t i=1;i<len-1;i++){
        char x=s[i];
        if(x=='\\'){
            if(++i>=len-1) rv_fail("تهريب غير صالح");
            x=s[i];
            if(x=='n') x='\n';
            else if(x=='r') x='\r';
            else if(x=='t') x='\t';
            else if(x!='"' && x!='\\') rv_fail("تهريب غير صالح");
        }else if(x=='"') rv_fail("نص ثابت غير صالح");
        tmp[k++]=x;
    }
    c->cached=v_text(tmp,k);
    return c->cached;
}

static void print(const char *buf, uint32_t len){
    if(len>IO_LIMIT-out_bytes) rv_fail("تجاوز سعة الخرج");
    out_bytes+=len;
    if(len) rv_write(buf,len);
}

static Val read_value(unsigned all){
    uint32_t probe=input_start;
    for(;;){
        if(!all){
            while(probe<input_end && input[probe]!='\n') probe++;
            if(probe<input_end){
                uint32_t len=probe-input_start;
                if(len && input[probe-1]=='\r') len--;
                const char *base=input+input_start;
                input_start=probe+1;
                return v_text(base,len);
            }
        }
        if(input_eof){
            uint32_t len=input_end-input_start;
            if(!all&&!len)return 0;
            const char *base=input+input_start;
            input_start=input_end;
            return v_text(base,len);
        }
        if(input_end==IO_LIMIT){
            unsigned char over;
            int32_t got=rv_read(&over,1);
            if(got<0) rv_fail("تعذّرت قراءة المدخل");
            if(got) rv_fail("المدخل كبير جدا");
            input_eof=1;
            continue;
        }
        uint32_t cap=IO_LIMIT-input_end;
        if(cap>4096)cap=4096;
        int32_t got=rv_read(input+input_end,cap);
        if(got<0 || (uint32_t)got>cap) rv_fail("تعذّرت قراءة المدخل");
        if(!got) input_eof=1;
        input_end+=(uint32_t)got;
    }
}

static Val builtin(uint32_t id) {
    if(id==38||id==39) return read_value(id==39);
    if(id>=50 && id<=52) rv_fail("خدمات الملفات وBFS غير متاحة في هدف RV32I.");
    if(id==57) rv_fail("تجميع x86 غير متاح في هدف RV32I.");
    Val a,b=0,c=0;
    if(id==45||id==49)c=pop();
    if(id==33||id==35||id==37||id==42||id==44||id==45||id==46||id==49)b=pop();
    a=pop();
    return v_builtin((int)id,a,b,c);
}

void rv_init(const char *meta, uint32_t len, _Bool capture_mode){
    (void)capture_mode;
    if(len>IO_LIMIT)rv_fail("قسم الثوابت كبير");
    sp=out_bytes=input_start=input_end=input_eof=0;
    nf=1;
    fuel=FUEL_LIMIT;
    frames[0].used=frames[0].base=frames[0].line=0;
    nc=0;
    for(uint32_t i=0;i<len;i++)
        if(meta[i]=='\n')nc++;
    if(len && meta[len-1]!='\n')nc++;
    constants=nc?rv_alloc((unsigned long)nc*sizeof(Constant)):0;
    uint32_t pos=0;
    for(uint32_t i=0;i<nc;i++){
        uint32_t start=pos;
        while(pos<len && meta[pos]!='\n')pos++;
        constants[i].text=meta+start;
        constants[i].len=pos-start;
        constants[i].cached=0;
        if(pos<len)pos++;
    }
}

void rv_finish(void){
    if(nf!=1||sp)rv_fail("توقف غير سليم لبرنامج برهان");
}

uint32_t svc(uint32_t id){
    if(!fuel)rv_fail("تجاوز حد خطوات التنفيذ");
    fuel--;
    if(id==UINT32_MAX)return 0;
    if(id<1000000u){
        Val a,b,c;
        switch(id){
        case 0: pop(); return 0;
        case 1: push(0); return 0;
        case 2: case 3: push(v_bool(id==2)); return 0;
        case 4: a=pop();push(v_arith(17,v_int(0),a)); return 0;
        case 5: case 7: a=pop();push(v_bool(id==5?!v_truth(a):v_truth(a)));return 0;
        case 6: return (uint32_t)!!v_truth(pop());
        case 8: a=pop();push(a);push(a);return 0;
        case 10: case 11: case 12: case 13: case 14: case 15:
        case 16: case 17: case 18: case 19: case 20: case 21:
            b=pop();a=pop();push(v_arith((int)id,a,b));return 0;
        case 22: b=pop();a=pop();push(v_get(a,b));return 0;
        case 23: c=pop();b=pop();a=pop();v_set(a,b,c);return 0;
        case 25: {
            unsigned long len;
            const char *str=v_string(v_display(pop()), &len);
            if(len>IO_LIMIT)rv_fail("تجاوز طول النص");
            print(str,(uint32_t)len);
            return 0;
        }
        case 26: print("\n",1);return 0;
        default:
            if(id>=30 && id<=57){push(builtin(id));return 0;}
            rv_fail("خدمة غير معروفة");
        }
    }
    uint32_t family=id/1000000u,n=id%1000000u;
    switch(family){
    case 1:case 2: push(constant(n,family==1));return 0;
    case 3:case 5: push(load(family==3?frame():&frames[0],n));return 0;
    case 4: { Val v=pop();store(frame(),n,v);return 0; }
    case 6: {
        uint32_t at=take(n);
        Val list=v_list();
        for(uint32_t i=0;i<n;i++)v_push(list,stack[at+i]);
        push(list);return 0;
    }
    case 7: {
        if(nf>=FRAME_LIMIT)rv_fail("تجاوز عمق الاستدعاء");
        uint32_t at=take(n);
        Frame *f=&frames[nf++];
        f->base=sp;f->line=0;f->used=0;
        reserve(f,n);
        for(uint32_t i=0;i<n;i++)store(f,i,stack[at+i]);
        return 0;
    }
    case 8:
        if(n!=0||nf==1||sp!=frame()->base+1)rv_fail("عودة غير متوازنة");
        nf--;return 0;
    case 9: frame()->line=n;return 0;
    case 10: {
        uint32_t at=take(n*2);
        Val map=v_map();
        for(uint32_t i=0;i<n;i++)v_set(map,stack[at+i*2],stack[at+i*2+1]);
        push(map);return 0;
    }
    default: rv_fail("رقم خدمة غير صالح");
    }
}
