#ifndef BURHAN_RISCV_VALUES_H
#define BURHAN_RISCV_VALUES_H
typedef struct Value *Val;
typedef unsigned long VSize;
typedef long long VInt;

void *rv_alloc(VSize n);
__attribute__((noreturn)) void rv_fail(const char *s);

Val v_bool(int b);
Val v_int(VInt n);
Val v_text(const char *s, VSize n);
Val v_num(Val x, int soft);
Val v_list(void);
Val v_map(void);
Val v_get(Val a, Val key);
Val v_set(Val a, Val key, Val x);
Val v_arith(int id, Val a, Val b);
Val v_builtin(int id, Val a, Val b, Val c);
Val v_display(Val x);
void v_push(Val list, Val x);
int v_truth(Val x);
VInt v_integer(Val x);
const char *v_string(Val x, VSize *len);
#endif
