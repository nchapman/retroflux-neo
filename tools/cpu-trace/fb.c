// Link only to the private, pinned FBNeo 68000 backend. No board or game data.
#include <stdio.h>
#include <stdlib.h>
#include "m68k.h"

static unsigned char ram[4096];
static int cycles;
static int running;

static void event(char kind, unsigned address, unsigned value) {
    printf("%d %c %x %x\n", cycles + (running ? m68k_cycles_run() : 0), kind, address, value);
}

unsigned M68KReadByte(unsigned address) {
    if (address >= sizeof ram) abort();
    event('b', address, ram[address]);
    return ram[address];
}

unsigned M68KReadWord(unsigned address) {
    if (address >= sizeof ram - 1) abort();
    unsigned value = ((unsigned)ram[address] << 8) | ram[address + 1];
    event('r', address, value);
    return value;
}

unsigned M68KReadLong(unsigned address) {
    unsigned high = M68KReadWord(address);
    return (high << 16) | M68KReadWord(address + 2);
}

unsigned M68KFetchByte(unsigned address) { return M68KReadByte(address); }
unsigned M68KFetchWord(unsigned address) { return M68KReadWord(address); }
unsigned M68KFetchLong(unsigned address) { return M68KReadLong(address); }

void M68KWriteByte(unsigned address, unsigned value) {
    if (address >= sizeof ram) abort();
    event('B', address, value & 255);
    ram[address] = value;
}

void M68KWriteWord(unsigned address, unsigned value) {
    if (address >= sizeof ram - 1) abort();
    event('w', address, value & 65535);
    ram[address] = value >> 8;
    ram[address + 1] = value;
}

void M68KWriteLong(unsigned address, unsigned value) {
    M68KWriteWord(address, value >> 16);
    M68KWriteWord(address + 2, value);
}

int M68KIRQAcknowledge(int level) {
    event('i', level, 0);
    m68k_set_irq(0);
    return M68K_INT_ACK_AUTOVECTOR;
}

void M68KResetCallback(void) { abort(); }
void M68KRTECallback(void) { abort(); }
void M68KcmpildCallback(unsigned value, int reg) { abort(); }
int M68KTASCallback(void) { abort(); }

int main(void) {
    if (fread(ram, 1, sizeof ram, stdin) != sizeof ram) return 1;
    m68k_init();
    m68k_set_cpu_type(M68K_CPU_TYPE_68000);
    m68k_pulse_reset();
    event('s', 0, 0);
    for (int step = 1; step <= 48; step++) {
        if (step == 45) m68k_set_irq(2);
        running = 1;
        cycles += m68k_execute(1);
        running = 0;
        event('s', step, 0);
    }
    return 0;
}
