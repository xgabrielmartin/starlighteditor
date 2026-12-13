# The C++ core (header only) and its golden test. -ffp-contract=off: no
# fused multiply-add, so results match the spec's goldens bit for bit.
CXX      ?= c++
CXXFLAGS ?= -std=c++17 -O2 -Wall -Wextra -pedantic
CXXFLAGS += -ffp-contract=off

all: test_golden

test_golden: test_golden.cpp bgcore.hpp
	$(CXX) $(CXXFLAGS) -o $@ test_golden.cpp

test: test_golden
	./test_golden ..

clean:
	rm -f test_golden

.PHONY: all test clean
