#ifndef BURHAN_RV32_SVC_H
#define BURHAN_RV32_SVC_H
#include <stdint.h>
void rv_init(const char *meta, uint32_t len, _Bool capture_mode);
void rv_finish(void);
uint32_t svc(uint32_t id);
uint32_t rv_line(void);

/* Freestanding entry supplies these Linux/program transport hooks. */
int32_t rv_read(void *buf, uint32_t len);
void rv_write(const void *buf, uint32_t len);
void *rv_alloc(unsigned long n);
__attribute__((noreturn)) void rv_fail(const char *s);
#endif
