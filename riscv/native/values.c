#include "values.h"

typedef unsigned long long U64;
enum { V_NULL, V_BOOL, V_INT, V_TEXT, V_LIST, V_MAP, V_REAL };
#define LIM (4UL * 1024 * 1024)
#define MAXI 9223372036854775807LL
#define MINI (-MAXI-1)
#define IDX "الفهرس خارج الحدود"
#define NUM "عدد غير صالح أو خارج المجال"
struct Entry { Val key, val; };
struct Value {
    int kind;
    VSize n, cap;
    union { VInt i; double f; char *s; Val *l; struct Entry *m; } at;
};
static VSize slen(const char *s) { VSize n=0; while(s[n]) ++n; return n; }
static void copy(void *dst, const void *src, VSize n) {
    char *d=dst; const char *s=src;
    for(VSize i=0;i<n;++i) d[i]=s[i];
}
static Val make(int kind) {
    Val x=rv_alloc(sizeof(*x)); x->kind=kind; x->n=x->cap=0; x->at.i=0; return x;
}
static int kind(Val x) { return x?x->kind:V_NULL; }
static Val realval(double n) {
    if (!(n<=1.7976931348623157e308 && n>=-1.7976931348623157e308))
        rv_fail("نتيجة عددية غير منتهية");
    Val x=make(V_REAL); x->at.f=n; return x;
}
Val v_bool(int b) {
    static const struct Value yes={.kind=V_BOOL,.at.i=1}, no={.kind=V_BOOL,.at.i=0};
    return (Val)(b?&yes:&no);
}
Val v_int(VInt n) { Val x=make(V_INT); x->at.i=n; return x; }
Val v_list(void) { return make(V_LIST); }
Val v_map(void) { return make(V_MAP); }
static Val textdest(VSize n) {
    if(n>LIM) rv_fail("تجاوز طول النص");
    Val x=make(V_TEXT); x->n=n; x->at.s=rv_alloc(n+1); x->at.s[n]=0; return x;
}
Val v_text(const char *s,VSize n) { Val x=textdest(n); copy(x->at.s,s,n); return x; }
static Val text(const char *s) { return v_text(s,slen(s)); }
const char *v_string(Val x,VSize *n) {
    if(kind(x)!=V_TEXT) rv_fail("توقعت نصا");
    if(n) *n=x->n;
    return x->at.s;
}
VInt v_integer(Val x) { if(kind(x)!=V_INT) rv_fail("توقعت عددا صحيحا"); return x->at.i; }
static int num(Val x) { return kind(x)==V_INT || kind(x)==V_REAL; }
static double real(Val x) { if(!num(x)) rv_fail("توقعت عددا"); return x->kind==V_INT?(double)x->at.i:x->at.f; }
int v_truth(Val x) {
    if(!x) return 0;
    if(x->kind==V_REAL) return x->at.f!=0;
    if(x->kind==V_BOOL || x->kind==V_INT) return x->at.i!=0;
    return x->n!=0;
}
static unsigned cp(const char *s,VSize n,VSize *p) {
    if(*p>=n) return 0;
    unsigned c=(unsigned char)s[(*p)++];
    if(c<128) return c;
    unsigned k=c>=0xf0?3:c>=0xe0?2:c>=0xc0?1:0, x=c&((1u<<(6-k))-1);
    if(!k || k>n-*p) return 0xfffd;
    for(unsigned i=0;i<k;++i) {
        unsigned t=(unsigned char)s[*p]; if((t&0xc0)!=0x80) return 0xfffd;
        ++*p; x=(x<<6)|(t&63);
    }
    return x;
}
static VSize cplen(Val x) {
    VSize i=0,n=0;
    while(i<x->n) { cp(x->at.s,x->n,&i); ++n; }
    return n;
}
static VSize cpskip(Val x,VSize i,VSize count) {
    for(VSize k=0;k<count;++k) {
        if(i>=x->n) rv_fail(IDX);
        cp(x->at.s,x->n,&i);
    }
    return i;
}
static int ws(unsigned c) {
    return c==32 || (c>=9&&c<=13) || c==0x85 || c==0xa0 || c==0x1680 ||
        (c>=0x2000&&c<=0x200a) || c==0x2028 || c==0x2029 || c==0x202f || c==0x205f || c==0x3000;
}
static void bounds(Val x,VSize *lo,VSize *hi) {
    VSize i=0; *lo=*hi=0; int begun=0;
    while(i<x->n) {
        VSize pos=i; unsigned c=cp(x->at.s,x->n,&i);
        if(!ws(c)) { if(!begun) { *lo=pos; begun=1; } *hi=i; }
    }
}
static int digit(unsigned c) {
    if(c>='0'&&c<='9') return c-'0';
    if(c>=0x660&&c<=0x669) return c-0x660;
    if(c>=0x6f0&&c<=0x6f9) return c-0x6f0;
    return -1;
}
Val v_num(Val t,int soft) {
    if(num(t)) return t;
    if(kind(t)!=V_TEXT) goto bad;
    VSize lo,hi; bounds(t,&lo,&hi);
    const char *s=t->at.s; VSize i=lo; int neg=0, seen=0, dot=0, overflow=0, fraction=0, exp=0;
    U64 n=0; unsigned c=cp(s,hi,&i);
    if(c=='+' || c=='-') { neg=c=='-'; c=cp(s,hi,&i); }
    for(;; c=cp(s,hi,&i)) {
        int z=digit(c);
        if(z<0) {
            if(!dot && (c=='.'||c==0x66b)) { dot=1; continue; }
            break;
        }
        seen=1;
        if(dot) { if(fraction<10000) ++fraction; }
        U64 limit=(U64)MAXI+neg;
        if(!overflow && n>(limit-(unsigned)z)/10) overflow=1;
        if(!overflow) n=n*10+(unsigned)z;
    }
    if(!seen) goto bad;
    if(c=='e'||c=='E') {
        int signed_exp=1, seen_exp=0; dot=1; c=cp(s,hi,&i);
        if(c=='+'||c=='-') { signed_exp=c=='-'?-1:1; c=cp(s,hi,&i); }
        for(;digit(c)>=0;c=cp(s,hi,&i)) { seen_exp=1; if(exp<10000) exp=exp*10+digit(c); }
        if(!seen_exp) goto bad;
        exp*=signed_exp;
    }
    /* U+0000 is a real invalid token, not end-of-input. */
    if(c || i!=hi || (hi>lo && s[hi-1]==0)) goto bad;
    if(dot) {
        /* The compiler mostly converts integer indices and opcodes; replay
           the mantissa only when the spelling called for a real number. */
        double d=0;
        i=lo;
        for(c=cp(s,hi,&i); c && c!='e' && c!='E'; c=cp(s,hi,&i)) {
            int z=digit(c);
            if(z>=0) d=d*10+z;
        }
        exp-=fraction;
        if(d==0) return realval(neg?-0.0:0.0);
        if(exp>4096) goto bad;
        if(exp<-4096) return realval(neg?-0.0:0.0);
        for(;exp>0;--exp) d*=10;
        for(;exp<0;++exp) d/=10;
        if(!(d<=1.7976931348623157e308)) goto bad;
        return realval(neg?-d:d);
    }
    if(overflow) goto bad;
    return v_int(neg?(n==(U64)MAXI+1?MINI:-(VInt)n):(VInt)n);
bad:
    if(soft) return 0;
    rv_fail(NUM);
}
static VSize indexof(Val x) {
    VInt i=v_integer(x); if(i<0 || (U64)i>(VSize)-1) rv_fail(IDX); return (VSize)i;
}
static int textcmp(Val a, Val b) {
    VSize n=a->n<b->n?a->n:b->n;
    for(VSize i=0;i<n;++i) {
        int d=(unsigned char)a->at.s[i]-(unsigned char)b->at.s[i];
        if(d) return d;
    }
    return (a->n>b->n)-(a->n<b->n);
}
static int numcmp(Val a,Val b) {
    if(a->kind==V_INT && b->kind==V_INT) return (a->at.i>b->at.i)-(a->at.i<b->at.i);
    if(a->kind==V_REAL && b->kind==V_REAL) return (a->at.f>b->at.f)-(a->at.f<b->at.f);
    if(a->kind==V_REAL) return -numcmp(b,a);
    double f=b->at.f;
    if(f>=9223372036854775808.0) return -1;
    if(f< -9223372036854775808.0) return 1;
    VInt i=(VInt)f;
    if(a->at.i!=i) return (a->at.i>i)-(a->at.i<i);
    return ((double)i>f)-((double)i<f);
}
static int equal(Val a,Val b) {
    if(a==b) return 1;
    if(num(a)&&num(b)) return !numcmp(a,b);
    if(kind(a)==V_TEXT&&kind(b)==V_TEXT) return !textcmp(a,b);
    return 0;
}
static int cmp(Val a,Val b) {
    if(num(a)&&num(b)) return numcmp(a,b);
    if(kind(a)==V_TEXT&&kind(b)==V_TEXT) return textcmp(a,b);
    rv_fail("المقارنة تتطلب عددين أو نصين");
}
static VSize keyindex(Val map,Val key) {
    v_string(key,0);
    for(VSize i=0;i<map->n;++i) if(!textcmp(map->at.m[i].key,key)) return i;
    return map->n;
}
static void grow(Val x) {
    if(x->n<x->cap) return;
    VSize cap=x->cap?x->cap*2:4;
    if(cap>1000000) { if(x->n>=1000000) rv_fail("تجاوز سعة القائمة"); cap=1000000; }
    VSize w=x->kind==V_LIST?sizeof(Val):sizeof(struct Entry);
    void *newspace=rv_alloc(cap*w);
    if(x->kind==V_LIST) { copy(newspace,x->at.l,x->n*w); x->at.l=newspace; }
    else { copy(newspace,x->at.m,x->n*w); x->at.m=newspace; }
    x->cap=cap;
}
void v_push(Val list,Val x) { if(kind(list)!=V_LIST) rv_fail("توقعت قائمة"); grow(list); list->at.l[list->n++]=x; }
Val v_get(Val a,Val key) {
    if(kind(a)==V_MAP) {
        VSize i=keyindex(a,key);
        if(i<a->n) return a->at.m[i].val;
        const char *prefix="مفتاح غير موجود «", *suffix="»";
        VSize p=slen(prefix), q=slen(suffix);
        char *message=rv_alloc(p+key->n+q+1);
        copy(message,prefix,p);
        copy(message+p,key->at.s,key->n);
        copy(message+p+key->n,suffix,q+1);
        rv_fail(message);
    }
    if(kind(a)==V_LIST) {
        VSize i=indexof(key); if(i>=a->n) rv_fail(IDX); return a->at.l[i];
    }
    if(kind(a)!=V_TEXT) rv_fail("توقعت قائمة أو قاموسا أو نصا");
    VSize i=cpskip(a,0,indexof(key)), end=cpskip(a,i,1);
    return v_text(a->at.s+i,end-i);
}
Val v_set(Val a,Val key,Val x) {
    if(kind(a)==V_MAP) {
        VSize i=keyindex(a,key);
        if(i==a->n) { grow(a); a->at.m[a->n++].key=key; }
        a->at.m[i].val=x;
    } else if(kind(a)==V_LIST) {
       VSize i=indexof(key); if(i>=a->n) rv_fail(IDX); a->at.l[i]=x;
    } else rv_fail("توقعت قائمة أو قاموسا");
    return x;
}
Val v_arith(int id,Val a,Val b) {
    if(id==10) return v_bool(equal(a,b));
    if(id==11) return v_bool(!equal(a,b));
    if(id>=12 && id<=15) {
        int c=cmp(a,b); return v_bool(id==12?c<0:id==13?c<=0:id==14?c>0:c>=0);
    }
    if(id==16 && kind(a)==V_TEXT && kind(b)==V_TEXT) {
        Val t=textdest(a->n+b->n); copy(t->at.s,a->at.s,a->n); copy(t->at.s+a->n,b->at.s,b->n); return t;
    }
    if(kind(a)==V_INT && kind(b)==V_INT && id!=19) {
        VInt x=a->at.i,y=b->at.i,r; int overflow=0;
        if(id==16) overflow=__builtin_add_overflow(x,y,&r);
        else if(id==17) overflow=__builtin_sub_overflow(x,y,&r);
        else if(id==18) overflow=__builtin_mul_overflow(x,y,&r);
        else {
            if(y==0) rv_fail("قسمة على صفر");
            if(x==MINI && y==-1) overflow=1;
            else r=id==20?x%y:x/y;
        }
        if(overflow) rv_fail("تجاوز مجال العدد الصحيح");
        return v_int(r);
    }
    double x=real(a), y=real(b);
    if(id==16) return realval(x+y);
    if(id==17) return realval(x-y);
    if(id==18) return realval(x*y);
    if(!y) rv_fail("قسمة على صفر");
    if(id==19) return realval(x/y);
    if(id==20) { /* Remainder via bounded binary scaling; no libc fmod. */
        double r=x<0?-x:x, d=y<0?-y:y, step=d;
        while(step<=r/2) step*=2;
        while(step>=d) { if(r>=step) r-=step; if(step==d) break; step/=2; }
        return realval(x<0?-r:r);
    }
    rv_fail("القسمة الصحيحة تتطلب عددين صحيحين");
}

typedef struct { char *s; VSize n, cap; } Buf;
static void put(Buf *o,const char *s,VSize n) {
    if(!n) return;
    if(n>LIM-o->n) rv_fail("تجاوز طول النص");
    if(o->cap<o->n+n) {
        VSize cap=o->cap?o->cap:64;
        while(cap<o->n+n) cap*=2;
        char *p=rv_alloc(cap); copy(p,o->s,o->n); o->s=p; o->cap=cap;
    }
    copy(o->s+o->n,s,n); o->n+=n;
}
static void putsb(Buf *o,const char *s) { put(o,s,slen(s)); }
static void putint(Buf *o,VInt n) {
    U64 u=n<0?(U64)0-(U64)n:(U64)n;
    char tmp[32]; VSize p=sizeof(tmp);
    do { tmp[--p]='0'+u%10; u/=10; } while(u);
    if(n<0) tmp[--p]='-';
    put(o,tmp+p,sizeof(tmp)-p);
}
static void putreal(Buf *o,double f) {
    union { double f; U64 u; } sign={.f=f};
    if(sign.u>>63) { put(o,"-",1); f=-f; }
    if(f==0) { put(o,"0",1); return; }
    int exp=0;
    while(f>=10) { f/=10; ++exp; }
    while(f<1) { f*=10; --exp; }
    U64 m=(U64)(f*100000000000000.0+0.5);
    if(m==1000000000000000ULL) { m/=10; ++exp; }
    char digits[15];
    for(int i=14;i>=0;--i) { digits[i]='0'+m%10; m/=10; }
    int n=15;
    while(n>1 && digits[n-1]=='0') --n;
    if(exp<0) {
        put(o,"0.",2);
        for(int i=-1;i>exp;--i) put(o,"0",1);
        put(o,digits,n);
    } else {
        for(int i=0;i<=exp;++i) put(o,i<n?digits+i:"0",1);
        if(exp+1<n) { put(o,".",1); put(o,digits+exp+1,n-exp-1); }
    }
}
static void sort(Val t) {
    for(VSize i=1;i<t->n;++i) {
        Val x=t->at.l[i]; VSize k=i;
        while(k && cmp(t->at.l[k-1],x)>0) { t->at.l[k]=t->at.l[k-1]; --k; }
        t->at.l[k]=x;
    }
}
static Val keys(Val x) {
    if(kind(x)!=V_MAP) rv_fail("توقعت قاموسا");
    Val t=v_list(); for(VSize i=0;i<x->n;++i) v_push(t,x->at.m[i].key);
    sort(t); return t;
}
static void show(Buf *o,Val x,unsigned depth) {
    if(depth>32) rv_fail("بنية دورية أو كبيرة");
    switch(kind(x)) {
    case V_NULL: putsb(o,"لاشيء"); break;
    case V_BOOL: putsb(o,x->at.i?"حق":"باطل"); break;
    case V_INT: putint(o,x->at.i); break;
    case V_REAL: putreal(o,x->at.f); break;
    case V_TEXT: put(o,x->at.s,x->n); break;
    case V_LIST:
        putsb(o,"["); for(VSize i=0;i<x->n;++i) { if(i) putsb(o,"، "); show(o,x->at.l[i],depth+1); }
        putsb(o,"]"); break;
    default: {
        Val k=keys(x); putsb(o,"{");
        for(VSize i=0;i<k->n;++i) {
            Val name=k->at.l[i]; if(i) putsb(o,"، ");
            show(o,name,depth+1); putsb(o,": "); show(o,v_get(x,name),depth+1);
        }
        putsb(o,"}"); break;
    }
    }
}
Val v_display(Val x) {
    if(kind(x)==V_TEXT) return x;
    Buf b={0};
    show(&b,x,0); return v_text(b.s,b.n);
}
static VSize find(Val a,Val b,VSize at) {
    if(b->n>a->n) return a->n+1;
    for(VSize i=at;i<=a->n-b->n;++i) {
        VSize j=0;
        while(j<b->n && a->at.s[i+j]==b->at.s[j]) ++j;
        if(j==b->n) return i;
    }
    return a->n+1;
}
static Val split(Val a,Val b) {
    v_string(a,0); if(b) v_string(b,0);
    Val out=v_list();
    if(!b||!b->n) {
        VSize i=0; while(i<a->n) { VSize start=i; cp(a->at.s,a->n,&i); v_push(out,v_text(a->at.s+start,i-start)); }
    } else {
        VSize at=0;
        for(;;) {
            VSize next=find(a,b,at), end=next<=a->n?next:a->n;
            v_push(out,v_text(a->at.s+at,end-at));
            if(next>a->n) break;
            at=next+b->n;
        }
    }
    return out;
}
static Val join(Val a,Val sep) {
    if(kind(a)!=V_LIST) rv_fail("توقعت قائمة");
    v_string(sep,0);
    if(a->n>1 && sep->n>LIM/(a->n-1)) rv_fail("تجاوز طول النص");
    VSize n=a->n?(a->n-1)*sep->n:0;
    for(VSize i=0;i<a->n;++i) {
        VSize l; v_string(a->at.l[i],&l);
        if(l>LIM-n) rv_fail("تجاوز طول النص");
        n+=l;
    }
    Val out=textdest(n); VSize k=0;
    for(VSize i=0;i<a->n;++i) {
        if(i) { copy(out->at.s+k,sep->at.s,sep->n); k+=sep->n; }
        Val t=a->at.l[i]; copy(out->at.s+k,t->at.s,t->n); k+=t->n;
    }
    return out;
}
static Val replace(Val s,Val from,Val to) {
    v_string(s,0); v_string(from,0); v_string(to,0);
    if(!from->n) {
        VSize count=cplen(s)+1;
        if(to->n && count>(LIM-s->n)/to->n) rv_fail("تجاوز طول النص");
        Val out=textdest(s->n+count*to->n); VSize p=0,k=0;
        for(;;) {
            copy(out->at.s+k,to->at.s,to->n); k+=to->n;
            if(p==s->n) break;
            VSize i=p; cp(s->at.s,s->n,&p);
            copy(out->at.s+k,s->at.s+i,p-i); k+=p-i;
        }
        return out;
    }
    return join(split(s,from),to);
}
Val v_builtin(int id,Val a,Val b,Val c) {
    switch(id) {
    case 30: return v_int(kind(a)==V_TEXT?(VInt)cplen(a):kind(a)==V_LIST||kind(a)==V_MAP?(VInt)a->n:(rv_fail("لا طول لهذه القيمة"),0));
    case 31: return v_display(a);
    case 32: return v_num(a,0);
    case 33: v_push(a,b); return 0;
    case 34: return keys(a);
    case 35:
        switch(kind(a)) {
        case V_TEXT: v_string(b,0); return v_bool(find(a,b,0)<=a->n);
        case V_MAP: return v_bool(keyindex(a,b)<a->n);
        case V_LIST:
            for(VSize i=0;i<a->n;++i) if(equal(a->at.l[i],b)) return v_bool(1);
            return v_bool(0);
        default: rv_fail("توقعت قائمة أو قاموسا أو نصا");
        }
    case 36: return split(a,0);
    case 37: return join(a,b);
    case 40: rv_fail(v_string(a,0));
    case 41: {
        switch(kind(a)) {
        case V_BOOL: return text("منطق");
        case V_INT: return text("صحيح");
        case V_TEXT: return text("نص");
        case V_LIST: return text("قائمة");
        case V_MAP: return text("قاموس");
        case V_REAL: return text("عشري");
        default: return text("لاشيء");
        }
    }
    case 42:
        if(kind(a)==V_LIST) {
            VSize i=indexof(b); if(i>=a->n) rv_fail(IDX);
            Val old=a->at.l[i]; --a->n; for(;i<a->n;++i) a->at.l[i]=a->at.l[i+1];
            return old;
        }
        if(kind(a)==V_MAP) {
            VSize i=keyindex(a,b); if(i>=a->n) return 0;
            Val old=a->at.m[i].val; --a->n; for(;i<a->n;++i) a->at.m[i]=a->at.m[i+1];
            return old;
        }
        rv_fail("توقعت قائمة أو قاموسا");
    case 43: {
        if(kind(a)!=V_LIST) rv_fail("توقعت قائمة");
        Val out=v_list();
        for(VSize i=0;i<a->n;++i) { cmp(a->at.l[0],a->at.l[i]); v_push(out,a->at.l[i]); }
        sort(out); return out;
    }
    case 44: v_string(b,0); return split(a,b);
    case 45: {
        VSize lo=indexof(b),hi=indexof(c); if(lo>hi) rv_fail(IDX);
        if(kind(a)==V_LIST) {
            if(hi>a->n) rv_fail(IDX);
            Val t=v_list(); for(VSize i=lo;i<hi;++i) v_push(t,a->at.l[i]); return t;
        }
        v_string(a,0); VSize start=cpskip(a,0,lo),end=cpskip(a,start,hi-lo);
        return v_text(a->at.s+start,end-start);
    }
    case 46: {
        VInt lo=v_integer(a),hi=v_integer(b);
        if(hi>lo && (U64)hi-(U64)lo>1000000) rv_fail("مدى أكبر من المسموح");
        Val t=v_list(); for(VInt i=lo;i<hi;++i) v_push(t,v_int(i)); return t;
    }
    case 47: {
        v_string(a,0); if(!a->n) rv_fail("توقعت حرفا");
        VSize pos=0; unsigned u=cp(a->at.s,a->n,&pos);
        if(digit(u)>=0) return text("عدد");
        int alphabetic=(u>='a'&&u<='z') || (u>='A'&&u<='Z') || u=='_' ||
            (u>=0x620&&u<=0x65f) || (u>=0x671&&u<=0x6d3) ||
            (u>=0xc0&&u<=0x2af&&u!=0xd7&&u!=0xf7) ||
            (u>=0x370&&u<=0x52f) || (u>=0x3041&&u<=0x9fff);
        return text(alphabetic?"اسم":"آخر");
    }
    case 48: {
        v_string(a,0); VSize lo,hi; bounds(a,&lo,&hi); return v_text(a->at.s+lo,hi-lo);
    }
    case 49: return replace(a,b,c);
    case 53: {
        double x=real(a);
        if(x<0) rv_fail("نتيجة عددية غير منتهية");
        if(!x) return realval(x);
        union { double f; U64 u; } guess={.f=x};
        guess.u=(guess.u>>1)+0x1ff8000000000000ULL;
        for(int i=0;i<32;++i) guess.f=(guess.f+x/guess.f)/2;
        return realval(guess.f);
    }
    case 54:
        if(kind(a)==V_INT) {
            if(a->at.i==MINI) rv_fail("تجاوز مجال العدد الصحيح");
            return a->at.i<0?v_int(-a->at.i):a;
        }
        return realval(real(a)<0?-real(a):real(a));
    case 55: {
        if(kind(a)==V_INT) return a;
        double x=real(a), y=x<0?-x:x;
        if(y>=4503599627370496.0) return a;
        VInt i=(VInt)y; if(y-i>=0.5) ++i; return realval(x<0?-(double)i:(double)i);
    }
    case 56: return v_num(a,1);
    default: rv_fail("خدمة غير معروفة");
    }
}
