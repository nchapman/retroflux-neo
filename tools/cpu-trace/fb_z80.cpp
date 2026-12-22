// Minimal bus for the pinned FBNeo Z80. This fixture has no daisy chain.
#include <cstdio>
#include <cstdlib>
#include "burnint.h"
#include "z80.h"

INT32 (*BurnAcb)(struct BurnArea*) = nullptr;
INT32 (*bprintf)(INT32, TCHAR*, ...) = nullptr;
INT32 z80daisy_has_ctc = 0;
void z80daisy_exit() { abort(); }
void z80daisy_reset(const z80_irq_daisy_chain*) { abort(); }
void z80daisy_scan(int) { abort(); }
void z80daisy_call_reti_device(const z80_irq_daisy_chain*) { abort(); }
int z80daisy_call_ack_device(const z80_irq_daisy_chain*) { abort(); }
int z80daisy_update_irq_state(const z80_irq_daisy_chain*) { abort(); }
void z80ctc_timer_update(int) { abort(); }

static unsigned char ram[65536];
static int cycles;

static void event(char kind, unsigned address, unsigned value) {
    printf("%d %c %x %x\n", cycles + z80TotalCycles(), kind, address, value);
}

static unsigned char load(unsigned address) {
    if (address >= sizeof ram) abort();
    event('r', address, ram[address]);
    return ram[address];
}

static void store(unsigned address, unsigned char value) {
    if (address >= sizeof ram) abort();
    event('w', address, value);
    ram[address] = value;
}

static unsigned char input(unsigned port) {
    event('I', port, 0xab);
    return 0xab;
}

static void output(unsigned port, unsigned char value) { event('O', port, value); }

int main() {
    // tchar.h can redirect stdio to the frontend; use the standard stream here.
    for (auto &byte : ram) {
        int value = getchar();
        if (value == EOF) return 1;
        byte = value;
    }
    Z80Init();
    Z80SetProgramReadHandler(load);
    Z80SetProgramWriteHandler(store);
    Z80SetCPUOpReadHandler(load);
    Z80SetCPUOpArgReadHandler(load);
    Z80SetIOReadHandler(input);
    Z80SetIOWriteHandler(output);
    Z80Reset();
    event('s', 0, 0);
    for (unsigned step = 1; step <= 12; step++) {
        if (step == 6) Z80SetIrqLine(0, 1);
        if (step == 9) Z80SetIrqLine(0, 0);
        if (step == 10) Z80SetIrqLine(Z80_INPUT_LINE_NMI, 1);
        cycles += Z80Execute(1);
        event('s', step, 0);
    }
    Z80Exit();
}
