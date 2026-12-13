# The C core and its golden test. -ffp-contract=off: no fused multiply-add,
# so every platform rounds the same way as the spec (and the goldens).
CC      ?= cc
CFLAGS  ?= -std=c99 -O2 -Wall -Wextra -pedantic
CFLAGS  += -ffp-contract=off
LDLIBS  += -lm

all: test_golden

test_golden: test_golden.c bgcore.c bgcore.h
	$(CC) $(CFLAGS) -o $@ test_golden.c bgcore.c $(LDLIBS)

test: test_golden
	./test_golden ..

# Rewrite the golden frames (only after a deliberate change to SPEC.md).
golden: test_golden
	./test_golden .. --write

demo: demo.c bgcore.c bgcore.h
	$(CC) $(CFLAGS) -o $@ demo.c bgcore.c $(LDLIBS)

clean:
	rm -f test_golden demo

.PHONY: all test golden clean
