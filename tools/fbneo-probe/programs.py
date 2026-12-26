# SPDX-License-Identifier: MIT
"""Seeded programs for the parts of the board that recorded play rarely reaches.

Each function returns a Case. `small` shortens the program so its bytes and
the pinned FBNeo result can be kept as a test fixture.
"""

from media import BIOS, DONE, Case, generator, sound_program, words

RESULTS = 0x9000        # work RAM the CPU programs write to
FROZEN_SEED = 1         # seed of the committed fixtures


def palettes(r):
    return [c for bank in r.sample([0x3a000f, 0x3a001f], 2)
            for c in (('w8', bank, 0), ('noise', 0x400000, 4096, r.getrandbits(16)))]


# High bytes of timer A periods that FBNeo's arithmetic truncates, with 3 below.
SHORT_A = [135 >> 2, 151 >> 2, 119 >> 2, 803 >> 2]


def sound(seed, small=False):
    """YM2610 registers, timers, flags and sound replies."""
    r = generator('sound', seed)
    out = []

    def register(bank, address, value):
        out.extend((1 + bank, address, value & 255))

    def delay(count):
        out.extend((3, count & 255, count >> 8))

    def square():
        for address in r.sample(range(14), r.randrange(1, 8)):
            value = r.randrange(256)
            if address == 7:
                value = r.choice([0x38, 0x3e, 0x36, 0x2d, 0, 7, value])
            elif address in (8, 9, 10):
                value = r.choice([15, 16, 16, r.randrange(32)])
            elif address in (1, 3, 5, 12):
                value = r.choice([0, 0, 1, value])
            register(0, address, value)

    def patch(bank, channel):
        register(bank, 0xb0 + channel, r.randrange(256))
        register(bank, 0xb4 + channel, r.choice([0xc0, 0x80, 0x40, 0xc0 | r.randrange(64)]))
        for slot in range(4):
            at = slot * 4 + channel
            for base, value in (
                (0x30, r.randrange(256)), (0x40, r.choice([0, 8, 20, r.randrange(128)])),
                (0x50, r.choice([31, 31, 0xdf, r.randrange(256)])),
                (0x60, r.choice([0x80 | r.randrange(32), r.randrange(256)])),
                (0x70, r.randrange(32)), (0x80, r.randrange(256)),
                (0x90, r.choice([0, 0, 8 + r.randrange(8), r.randrange(16)])),
            ):
                register(bank, base + at, value)
        register(bank, 0xa4 + channel, r.randrange(64))
        register(bank, 0xa0 + channel, r.randrange(256))

    def key():
        register(0, 0x28, r.choice([1, 2, 5, 6]) | r.choice([0xf0, 0xf0, 0, r.randrange(16) << 4]))

    def timers():
        address, value = r.choice([
            (0x22, r.choice([0, 8 | r.randrange(8)])), (0x24, r.choice([r.randrange(256), *SHORT_A])),
            (0x25, r.choice([r.randrange(4), 3])), (0x26, r.choice([r.randrange(256), 35])),
            (0x27, r.choice([0, 0x40, 0x80, 0xc0]) | r.randrange(64)),
            (0xa8 + r.randrange(3), r.randrange(256)), (0xac + r.randrange(3), r.randrange(64)),
        ])
        register(0, address, value)

    def samples():
        channel, start, length = r.randrange(6), r.randrange(0x7f0), r.randrange(12)
        register(1, 1, r.randrange(64))
        register(1, 8 + channel, r.choice([0xc0, 0x80, 0x40, 0]) | r.randrange(32))
        for base, value in ((0x10, start), (0x18, start >> 8), (0x20, start + length),
                            (0x28, start + length >> 8)):
            register(1, base + channel, value)
        register(1, 0, 1 << channel | r.choice([0, 0, 0, r.randrange(64), 0x80 | r.randrange(64)]))

    def delta():
        start, length = r.randrange(0x7f0), r.randrange(10)
        if r.random() < .5:
            register(0, 0x10, 1)
        for address, value in ((0x11, r.choice([0xc0, 0x80, 0x40, 0])), (0x12, start),
                               (0x13, start >> 8), (0x14, start + length),
                               (0x15, start + length >> 8), (0x19, r.randrange(256)),
                               (0x1a, r.randrange(256)), (0x1b, r.randrange(256)),
                               (0x10, r.choice([0x80, 0x90, 0x80, 0x90, r.randrange(256)]))):
            register(0, address, value)

    actions = [(square, 5), (lambda: patch(r.randrange(2), r.choice([1, 2])), 1), (key, 6),
               (timers, 3), (samples, 4), (delta, 3),
               (lambda: register(0, 0x1c, r.randrange(256)), 1),
               (lambda: out.extend((4, 0, 0)), 3),
               (lambda: register(r.randrange(2), r.randrange(256), r.randrange(256)), 2)]
    register(1, 1, 63)
    for channel in (1, 2):
        patch(0, channel)
        patch(1, channel)
    if r.random() < .6:
        out.extend((5, 0, 0))
    while len(out) < (1500 if small else 27000):
        r.choices([a for a, _ in actions], [n for _, n in actions])[0]()
        delay(r.choice([1, 5, 50, 400, 2000, r.randrange(1, 6000)]))
    commands = [('sr', 0x2000)]
    for _ in range(100 if small else 1500):
        if r.random() < .15:
            commands.append(('w8', 0x320000, r.randrange(256)))
        commands += [('r8', 0x320000), ('delay', r.randrange(20, 2500))]
    return Case(commands, 12 if small else 110, sound=sound_program(bytes(out) + bytes(3)))


def calendar(seed, small=False):
    """uPD4990A commands, shifts, valid dates and rollovers.

    Dates stay away from FBNeo's out-of-bounds month-table reads
    (docs/mvs-calendar.md): no day 31 in December, no month above 12.
    """
    r = generator('calendar', seed)
    port, read = 0x380051, ('r8', 0x320001)
    out = [('sr', 0x2000)]

    def shift(bits):
        for bit in bits:
            out.extend([('w8', port, bit), ('w8', port, bit | 2), read])

    def command(value):
        shift(value >> i & 1 for i in range(4))
        out.extend([('w8', port, 0), ('w8', port, 4), read, ('w8', port, r.choice([0, 4]))])

    def bcd(value):
        return value // 10 << 4 | value % 10

    for _ in range(14 if small else 60):
        action = r.randrange(8)
        if action < 2:
            # Command 2 would load whatever the register holds as a date.
            command(r.choice([0, 1, 3, *range(4, 16)]))
        elif action == 2:
            command(1)
            shift(r.getrandbits(1) for _ in range(r.choice([48, 48, 52, 7])))
        elif action == 3:
            month = r.randrange(1, 13)
            day = r.choice([1, 28, 29, 30, 31] if month < 12 else [1, 28, 29])
            fields = [bcd(r.choice([0, 58, 59])), bcd(r.choice([59, r.randrange(60)])),
                      bcd(r.choice([23, r.randrange(24)])), bcd(day),
                      r.randrange(7) | month << 4, bcd(r.choice([0, 96, 99, 18]))]
            value = sum(v << 8 * i for i, v in enumerate(fields))
            command(1)
            shift(value >> i & 1 for i in range(48))
            command(2)
        elif action == 4:
            command(3)
            command(1)
            shift(r.getrandbits(1) for _ in range(48))
        elif action == 5:
            out.extend([('w8', port, r.randrange(8) & 3), read])
        elif action == 6:
            out.extend([('w16', r.choice([0x380050, 0x3800d0]), r.randrange(8) & 3),
                        ('r16', 0x320000)])
        else:
            for _ in range(r.randrange(1, 30)):
                out.extend([('delay', r.randrange(60000)), read])
    return Case(out, 80 if small else 450)


def video(seed, small=False, game='puzzledp', name='video'):
    """Sprites, chains, shrink, auto-animation, text, IRQs and VRAM ports."""
    r = generator(name, seed)
    base = 0x3c0000
    out = palettes(r)

    def vram(address, values, step=1):
        out.extend([('w16', base + 4, step), ('w16', base, address), ('port', base + 2, values)])

    def sprites(count):
        chained, height = r.random() * .8, r.choice([1, 2, 8, 16, 32, 33, 63])
        vram(0x8000, [r.choice([0xfff, 0xfff, r.randrange(4096), r.getrandbits(16)])
                      for _ in range(count)])
        vram(0x8200, [r.randrange(512) << 7 | (64 if r.random() < chained else 0)
                      | r.choice([height, r.randrange(64)]) for _ in range(count)])
        vram(0x8400, [r.randrange(512) << 7 | r.randrange(128) for _ in range(count)])

    for address, count in ((0, 0x1800 if small else 0x7000), (0x7000, 0x500)):
        out.extend([('w16', base + 4, 1), ('w16', base, address),
                    ('portnoise', base + 2, count, r.getrandbits(16))])
    if r.random() < .5:
        vram(0x7500, [r.choice([0x200, 0xff00 | r.randrange(256), r.getrandbits(16)])
                      for _ in range(0x20 if small else 0x100)])
    sprites(96 if small else 384)
    out += [('w16', base + 6, r.choice([0, 0x1000, r.getrandbits(16) & 0xff0f])), ('sr', 0x2000)]
    latches = [0x3a000f, 0x3a001f, 0x3a0001, 0x3a0011, 0x3a000b, 0x3a001b, 0x3a0009, 0x3a0019]
    for _ in range(8 if small else 30):
        out.append(('vbl',))
        if r.random() < .6:
            control = r.choice([0x10, 0x30, 0x50, 0x90, 0xf0, 0x70])
            timer = r.randrange(0x18000)
            out += [('w16', base + 6, r.randrange(256) << 8 | control | r.randrange(16)),
                    ('w16', base + 8, timer >> 16), ('w16', base + 10, timer & 0xffff)]
        for _ in range(r.randrange(8)):
            action = r.randrange(10)
            if action == 0:
                vram(0x8000 + r.choice([0, 0x200, 0x400]) + r.randrange(380),
                     [r.getrandbits(16) for _ in range(r.randrange(1, 20))],
                     r.choice([1, 1, 0x200, 0xffff]))
            elif action == 1:
                out.append(('w16', 0x400000 + 2 * r.randrange(4096), r.getrandbits(16)))
            elif action == 2:
                out.append(('w8', r.choice(latches), 0))
            elif action == 3:
                out.append(('delay', r.randrange(4000)))
            elif action == 4:
                out.append(('r16', base + r.randrange(8) * 2))
            elif action == 5:
                out.append(('w8', base + r.randrange(16), r.randrange(256)))
            elif action == 6:
                out.append(('r32', base + 2 * r.randrange(4)))
            elif action == 7:
                vram(0x7000 + r.randrange(0x500), [r.getrandbits(16) for _ in range(8)])
            elif action == 8:
                out.append(('w32', base + r.choice([0, 2, 4]), r.getrandbits(32)))
            else:
                sprites(r.randrange(1, 24 if small else 96))
    return Case(out, 14 if small else 40, game=game)


# Alternately 304 and 320 pixels wide.
WIDTHS = ['neodrift', 'bjourney', 'zedblade', 'sonicwi2', 'moshougi', 'eightman', 'spinmast',
          'sengoku']


def widths(seed, small=False):
    """The same picture through other cartridge sizes and 320-pixel boards."""
    game = WIDTHS[seed % len(WIDTHS)]
    return video(seed, small, game, 'widths')


def cartridge_size(seed, small):
    """A banked 2 MiB cartridge, or on odd full seeds an unbanked one."""
    return 'puzzledp' if seed % 2 and not small else 'spinmast'


def bus(seed, small=False, card=False):
    """Reads and writes across the whole map, mirrors and unmapped space."""
    r = generator('card' if card else 'bus', seed)
    ports = [0x300000, 0x300001, 0x300080, 0x300081, 0x320000, 0x320001, 0x340000, 0x340001,
             0x380000, 0x380001, 0x3c0000, 0x3c0002, 0x3c0004, 0x3c0006]
    outputs = [0x300001, 0x320000, 0x320001, 0x380001, 0x380021, 0x380031, 0x380041, 0x380051,
               0x380061, 0x380063, 0x380065, 0x380067, 0x3800e1, 0x3800e3, 0x3800e5, 0x3800e7]
    outputs += [0x3a0000 + i for i in range(32) if i & 15 not in (2, 3)]
    readable = [(0xd00000, 0x20000), (0x400000, 0x4000), (0x800000, 0x40000), (0xc00000, 0x1000),
                (0, 0x400), (0x100000, 0x8000), (0x200000, 0x100000), (0x500000, 0x1000),
                (0x3e0000, 0x100), (0xe00000, 0x100), (0x120000, 0x100), (0xf0000, 0x10000)]
    writable = [(0xd00000, 0x20000), (0x400000, 0x4000), (0x800000, 0x40000), (0x200000, 0x2000),
                (0, 0x400), (0xc00000, 0x400), (0x108000, 0x4000), (0x2ffff0, 16)]

    def inside(regions):
        start, size = r.choice(regions)
        return start + r.choice([r.randrange(size), r.randrange(min(64, size)),
                                 size - 1 - r.randrange(8)])

    out = [('w8', 0x3a001f, 0), *palettes(r), ('sr', r.choice([0x2700, 0x2000]))]
    used = 0
    for _ in range(420 if small else 3500):
        action = r.randrange(8)
        if action < 4 and used < 0x6000:
            if r.random() < .45:
                address = r.choice(ports) + r.choice([0, 0, 0, r.randrange(0x20000) & ~1])
            else:
                address = inside(readable)
            size = r.choice(['r8', 'r16', 'r32'])
            out.append((size, address if size == 'r8' else address & ~1))
            used += 4
        elif action < 6:
            size, address = r.choice(['w8', 'w16', 'w32']), inside(writable)
            value = r.getrandbits(32 if size == 'w32' else 16)
            out.append((size, address if size == 'w8' else address & ~1, value))
        elif action == 6:
            out.append(('w8', r.choice(outputs), r.randrange(256)))
        else:
            out.append(('delay', r.randrange(300)))
    program = r.randbytes(64 if small else 0x7e000)
    return Case(out, 8 if small else 40, program=program, card=card,
                game=cartridge_size(seed, small))


def edges(seed, small=False):
    """Words and longs across every region boundary, at odd addresses too.

    An odd word write to the last SRAM byte is left out: FBNeo spills it into
    the buffer of a card that isn't there. See docs/m68k-parity.md.
    """
    r = generator('edges', seed)
    bounds = [0x000080, 0x000400, 0x100000, 0x110000, 0x120000, 0x200000,
              *range(0x300000, 0x440000, 0x20000), 0x402000, 0x500000, 0x800000, 0xc00000,
              0xc20000, 0xd00000, 0xd10000, 0xe00000, 0xf00000, 0x1000000]
    probes = [(size, bound + offset) for bound in bounds for size, offsets in
              (('16', (-2, -1, 0, 1)), ('32', (-4, -3, -2, -1, 0, 1))) for offset in offsets]
    spill = {(size, base + offset) for base in (0xd00000, 0xdf0000)
             for size, offset in (('16', 0xffff), ('32', 0xfffd), ('32', 0xffff))}
    # The results themselves live at the start of work RAM and its mirrors.
    results = range(0x100000, 0x100010), range(0x110000, 0x110010), range(0x120000, 0x120010)
    out = [('w8', 0x3a001f, 0), ('w8', 0x3a001d, 0), ('noise', 0x400000, 4096, r.getrandbits(16)),
           ('sr', 0x2700)]
    for size, address in r.sample(probes, len(probes)):
        address &= 0xffffff
        if any(address in window for window in results):
            continue
        if r.random() < .5 and (size, address) not in spill:
            out.append(('w' + size, address, r.getrandbits(int(size))))
        out.append(('r' + size, address))
    return Case(out, 4, program=r.randbytes(64), game=cartridge_size(seed, small))


def card(seed, small=False):
    """The bus program with a memory card in the slot."""
    return bus(seed, small, card=True)


def arithmetic(seed, small=False):
    """68000 data operations, addressing modes and flags."""
    r = generator('arithmetic', seed)

    def operand():
        # Never An itself: a lost pointer would send later writes anywhere.
        mode = r.choice([0, 0, 2, 3, 4, 5])
        return mode << 3 | r.randrange(8 if mode == 0 else 4)

    def extension(mode):
        return [r.randrange(-64, 64) * 2] if mode >> 3 == 5 else []

    def indexed():
        return 0x30 | r.randrange(4), [r.randrange(8) << 12 | r.randrange(-32, 32) * 2 & 0xff]

    def one():
        kind, ea, d, size = r.randrange(17), operand(), r.randrange(8), r.randrange(3)
        memory = ea if ea >= 16 else 0x10 | r.randrange(4)
        immediate = [r.getrandbits(16) for _ in range(2 if size == 2 else 1)]
        move = 0x1000 * [1, 3, 2][size]
        tail = extension(ea)
        # Two registers, or two predecremented pointers below A4.
        pair = r.choice([d << 9 | r.randrange(8), (d & 3) << 9 | 8 | r.randrange(4)])
        if kind in (0, 2, 10) and r.random() < .3:
            ea, tail = indexed()
        if kind == 0:
            return [move | d << 9 | ea, *tail]
        if kind == 1:
            to = operand()
            return [move | (to & 7) << 9 | to >> 3 << 6 | ea, *tail, *extension(to)]
        if kind in (2, 3):
            group = r.choice([0x8000, 0x9000, 0xb000, 0xc000, 0xd000])
            if kind == 2:
                return [group | d << 9 | size << 6 | ea, *tail]
            return [group | d << 9 | size + 4 << 6 | memory, *extension(memory)]
        if kind == 4:
            group = r.choice([0, 0x200, 0x400, 0x600, 0xa00, 0xc00])
            return [group | size << 6 | ea, *immediate, *tail]
        if kind == 5:
            return [0x5000 | d << 9 | r.randrange(2) << 8 | size << 6 | ea, *tail]
        if kind == 6:
            return [r.choice([0x4000, 0x4200, 0x4400, 0x4600, 0x4a00]) | size << 6 | ea, *tail]
        if kind == 7:
            return [0xe000 | d << 9 | r.randrange(2) << 8 | size << 6 | r.randrange(64)]
        if kind == 8:
            return [0xe0c0 | r.randrange(8) << 8 | memory, *extension(memory)]
        if kind == 9:
            return [r.choice([0xc100, 0x8100]) | pair]
        if kind == 10:
            return [r.choice([0x80c0, 0x81c0, 0xc0c0, 0xc1c0, 0x4180]) | d << 9 | ea, *tail]
        if kind == 11:
            return [0x0100 | d << 9 | r.randrange(4) << 6 | ea, *tail]
        if kind == 12:
            return [0x0108 | d << 9 | r.randrange(4) << 6 | r.randrange(4), r.randrange(64)]
        if kind == 13:
            return [r.choice([0x4840, 0x4880, 0x48c0]) | d]
        if kind == 14:
            return [0x50c0 | r.randrange(16) << 8 | ea, *tail]
        if kind == 15:
            return [r.choice([0x4800, 0x4ac0]) | ea, *tail]
        return r.choice([
            [0x4e71], [0x44fc, r.randrange(32)], [0x4e76], [0x4e40 | r.randrange(15)],
            [0xa000 | r.randrange(4096)], [0x003c, r.randrange(32)], [0x0a3c, r.randrange(32)],
            [0x48d0 | r.randrange(4), r.randrange(256)], [0x4cd0 | r.randrange(4), r.randrange(256)],
            [0xc140 | d << 9 | r.randrange(8)], [0x9100 | size << 6 | pair],
            [0xd100 | size << 6 | pair],
            [0xb108 | (d & 3) << 9 | size << 6 | r.randrange(4)],
        ])

    code = []
    for block in range(20 if small else 60):
        for register, base in enumerate((0x8000 + r.randrange(64) * 2, 0x8100 + r.randrange(64) * 2,
                                         0x8200, 0x8300)):
            code += [0x41f9 | register << 9, 0x10, base]
        body = [w for _ in range(r.choice([1, 2, 3, 20])) for w in one()]
        for register in range(8):
            if r.random() < .4:
                code += [0x203c | register << 9, r.getrandbits(16), r.getrandbits(16)]
        if r.random() < .7 and len(body) < 56:
            # Loops let the fast paths engage. The counter lives in work RAM.
            code += [0x33fc, r.choice([3, 20, 60]), 0x10, 0xf01e, *body, 0x5379, 0x10, 0xf01e,
                     0x6600, -(2 * len(body) + 8)]
        else:
            code += body
        code += [0x33fc, block + 1, 0x10, 0xf01c]
        # Save SR and every register, using the stack so flags survive.
        code += [0x40e7, 0x48e7, 0xfffe, 0x4fef, 62, 0x48f9, 0x7fff, 0x10, RESULTS + block * 64,
                 0x40f9, 0x10, 0xa000 + block * 2]
    commands = [('w8', 0x3a001f, 0), ('sr', 0x2000), ('noise', 0x108000, 1024, r.getrandbits(16)),
                ('call', 0x1000)]
    return Case(commands, 6 if small else 20, program=words(*code, 0x4e75), blocks=block + 1)


def system(seed, small=False):
    """68000 privilege, exceptions, STOP, RESET, branches and odd operands."""
    r = generator('system', seed)
    im = lambda: r.getrandbits(16)
    flags = lambda: r.randrange(32)
    privileged = [(0x4e70,), (0x4e72, 0x2000), (0x46fc, 0x2000), (0x007c, 0x2000), (0x4e68,),
                  (0x4e60,), (0x4e73,), (0x46c0,), (0x40c1,), (0x0a7c, 0x2000), (0x3f00, 0x301f)]

    def condition(skip):
        value = r.randrange(16)
        return 6 if value == skip else value

    def one():
        kind = r.randrange(24)
        if kind == 0:
            return [0x4e72, r.choice([0x2000, 0x2000, 0x2004, 0x201f])]
        if kind == 1:
            return [0x4e70]
        if kind == 2:                                   # RTR over the pushed PC
            return [0x487a, 8, 0x3f3c, im(), 0x4e77]
        if kind == 3:
            return [0x487a, 8, 0x3f3c, 0x2000 | flags(), 0x4e73]
        if kind == 4:                                   # user mode until TRAP #15
            faults = [w for _ in range(r.randrange(1, 4)) for w in r.choice(privileged)]
            return [0x027c, 0xdfff, *faults, 0x4e4f]
        if kind == 5:
            return [r.choice([0xf000 | r.randrange(0x620), 0xf628 | r.randrange(0x9d0),
                              0xa000 | r.randrange(4096), 0x4afc, 0xf518])]
        if kind == 6:                                   # MOVE16, which FBNeo's core accepts
            return [0x267c, 0x10, 0x8000 + 16 * r.randrange(16), 0x287c, 0x10,
                    0x8400 + 16 * r.randrange(16), 0xf623, 0xc000]
        if kind == 7:
            return [0x44fc, flags(), 0x4e76]
        if kind == 8:
            return [0x303c, im(), 0x41bc, im()]
        if kind == 9:
            return [0x243c, im(), im(), r.choice([0x84fc, 0x85fc]), r.choice([0, 1, 0xffff, im()])]
        if kind == 10:
            moves = [w for mode in r.sample(range(4), 4)
                     for w in (0x0108 | r.randrange(3) << 9 | mode << 6 | 3, r.randrange(64))]
            return [0x267c, 0x10, 0x8100 + r.randrange(32), *moves]
        if kind == 11:
            return [0x267c, 0x10, 0x8200 + r.randrange(32),
                    r.choice([0x4ad3, 0x4ac0, 0x4adb, 0x4ae3, 0x4813, 0x4800, 0x4823])]
        if kind == 12:
            return [0x4e56, -r.randrange(64) * 2, 0x4e5e]
        if kind == 13:
            return [0x44fc, flags(), 0x6002 | condition(1) << 8, 0x5280,
                    0x6000 | condition(1) << 8, 4, 0x5281]
        if kind == 14:
            return [0x343c, r.randrange(6), 0x5281, 0x44fc, flags(), 0x50ca | r.randrange(16) << 8,
                    -8]
        if kind == 15:
            return [0x6102, 0x6004, 0x5280, 0x4e75]
        if kind == 16:
            return [0x203a, -r.randrange(2, 40) * 2,
                    0x323b, r.choice([0, 0x800]) | -r.randrange(2, 30) * 2 & 255,
                    0x3438, 0x400 + r.randrange(64) * 2]
        if kind == 17:
            return [0x267c, 0x10, 0x8100, 0x48d3, r.randrange(1, 256), 0x4c93, r.randrange(1, 8)]
        if kind == 18:                                  # odd word and long operands
            return [0x267c, 0x10, 0x8101 + 2 * r.randrange(16),
                    r.choice([0x3013, 0x2013, 0x3681, 0x2681, 0x3223, 0x26c1, 0xd193])]
        if kind == 19:
            return [0x46fc, 0x2000 | r.choice([0, 0, 0x100, 0x700]), 0x4e71, 0x46fc, 0x2000]
        if kind == 20:
            return [0x4e40 | r.randrange(15)]
        if kind == 21:
            return [0x003c, flags(), 0x023c, flags(), 0x0a3c, flags()]
        if kind == 22:
            return [0x7400 | r.randrange(1, 90), 0x5381, 0x51ca, 0xfffc]
        return [0x4eba, 4, 0x6004, 0x4a40, 0x4e75, 0x4e71]

    code = [0x41f9, 0x10, RESULTS, 0x4e71, 0x227c, 0x10, 0xe000, 0x4e61]
    for block in range(100 if small else 330):
        if r.random() < .3:
            code += [0x203c | r.randrange(3) << 9, im(), im()]
        code += one()
        # SR, D0-D2 and the raster counter, so timing is compared too.
        code += [0x40c5, 0x20c5, 0x20c0, 0x20c1, 0x20c2, 0x30f9, 0x3c, 6]
        code += [0x33fc, block + 1, 0x10, 0xf01c]
        if block % 8 == 0:
            code += [0x13fc, 0, 0x30, 1]
    code += [0x46fc, 0x2000]
    if not small and r.random() < .2:
        code += [0x4e72, 0x2700]                        # only the watchdog ends this
    commands = [('w8', 0x3a001f, 0), ('w16', 0x3c0006, 0),
                ('noise', 0x108000, 1024, r.getrandbits(16)), ('sr', 0x2000), ('call', 0x1000)]
    return Case(commands, 24 if small else 70, program=words(*code, 0x4e75), blocks=block + 1)


def z80(seed, small=False):
    """Z80 data operations, including undocumented ones, and flags."""
    r = generator('z80', seed)
    control = {0x10, 0x18, 0x20, 0x28, 0x30, 0x31, 0x33, 0x38, 0x3b, 0x76, 0xcb, 0xd3, 0xdb,
               0xdd, 0xe3, 0xe9, 0xeb, 0xed, 0xf3, 0xf9, 0xfb, 0xfd}
    control |= {v for v in range(0xc0, 256) if v & 7 in (0, 2, 4, 7)} | {0xc3, 0xc9, 0xcd}
    plain = [v for v in range(256) if v not in control or v == 0xeb]
    extended = [0x44, 0x4c, 0x47, 0x4f, 0x57, 0x5f, 0x67, 0x6f, 0x42, 0x4a, 0x52, 0x5a, 0x62, 0x6a,
                0x72, 0x7a, 0x43, 0x4b, 0x53, 0x5b, 0x63, 0x6b, 0xa0, 0xa1, 0xa8, 0xa9, 0xb1, 0xb9,
                0x40, 0x48, 0x50, 0x58, 0x77]
    index = [0x34, 0x35, 0x36, 0x46, 0x4e, 0x56, 0x5e, 0x66, 0x6e, 0x7e, 0x70, 0x77, 0x86, 0x8e,
             0x96, 0x9e, 0xa6, 0xae, 0xb6, 0xbe, 0x09, 0x19, 0x29, 0x24, 0x25, 0x2c, 0x2d, 0x44,
             0x4d, 0x60, 0x6f, 0x84, 0x8d, 0xe5, 0xe1, 0x23, 0x2b]
    byte = lambda: r.randrange(256)
    memory = lambda: [byte(), 0xf8 | r.randrange(5)]

    def one():
        kind = r.randrange(12)
        if kind < 6:
            code = r.choice(plain)
            if code in (0x22, 0x2a, 0x32, 0x3a, 0x01, 0x11, 0x21):
                return [code, *memory()]
            return [code, byte()] if code & 0xc7 in (6, 0xc6) else [code]
        if kind < 8:
            return [0xcb, byte()]
        if kind == 8:
            code = r.choice(extended)
            if code in (0xb1, 0xb9):    # a full-length search would use up the run
                return [1, byte() | 1, 0, 0xed, code]
            return [0xed, code, *(memory() if code & 0xc7 == 0x43 else [])]
        prefix = r.choice([0xdd, 0xfd])
        if kind == 9:
            return [prefix, 0xcb, byte(), byte()]
        code = r.choice(index)
        displaced = code & 7 == 6 or code in (0x34, 0x35, 0x70, 0x77)
        return [prefix, code, *([byte()] if displaced else []), *([byte()] if code == 0x36 else [])]

    # Copy noise to RAM, then report a digest of AF, BC, DE, HL, IX and IY.
    code = [0xf3, 0x31, 0xfe, 0xff, 0xd3, 8, 0x21, 0, 0x10, 0x11, 0, 0xf8, 1, 0, 6, 0xed, 0xb0]
    while len(code) < (0x900 if small else 0x6500):
        code += [0xdd, 0x21, 0x80, 0xf9, 0xfd, 0x21, 0x80, 0xfb, 0x21, byte(), 0xf9, 0x11, byte(),
                 0xfa, 1, byte(), 0xf8 | r.randrange(4)]
        for _ in range(r.randrange(1, 9)):
            code += one()
        code += [0x31, 0xe0, 0xff, 0xf5, 0xc5, 0xd5, 0xe5, 0xdd, 0xe5, 0xfd, 0xe5, 0xe1, 0xd1]
        code += [0x19, 0xd1] * 4 + [0xed, 0x5a, 0x7c, 0xad, 0xd3, 12]
    code += [0x18, 0xfe]
    image = bytearray(0x1800)
    image[:3] = [0xc3, 0, 0x18]
    image[0x1000:0x1600] = bytes(r.randbytes(0x40)) * 24 if small else r.randbytes(0x600)
    # Let the first copy finish, then poll faster than digests arrive.
    commands = [('sr', 0x2700), ('delay', 9000)]
    commands += [('r8', 0x320000), ('delay', 12)] * (500 if small else 5500)
    return Case(commands, 6 if small else 20, sound=bytes(image) + bytes(code))


def interrupts(seed, small=False):
    """Z80 HALT, interrupt modes, NMI, restarts, calls and block I/O."""
    def image(r):
        m = bytearray(0x2000 if small else 0x1fffc)
        if not small:
            m[:] = r.randbytes(len(m))

        def put(at, *code):
            m[at:at + len(code)] = bytes(v & 255 for v in code)

        def counting(at):
            return (0xf5, 0x3a, at, 0xf8, 0x3c, 0x32, at, 0xf8, 0xd3, 12, 0x3e, 0x27, 0xd3, 4,
                    0x3e, 0x3f, 0xd3, 5, 0xf1, 0xfb, 0xed, 0x4d)

        byte = lambda: r.randrange(256)
        put(0, 0xc3, 0, 2)
        for vector in range(1, 7):
            stub = 0x80 + (vector << 4)
            put(8 * vector, 0xc3, stub, 0)
            put(stub, 0xf5, 0x3a, 0x10 + vector, 0xf8, 0x3c, 0x32, 0x10 + vector, 0xf8, 0xf1, 0xc9)
        put(0x38, 0xc3, 0x50, 1)
        put(0x150, *counting(0))
        put(0xd0d, *counting(2))
        put(0xe00, *[0x0d] * 0x101)                     # every mode 2 vector is 0x0d0d
        put(0x66, 0xc3, 0x70, 1)
        put(0x170, 0xf5, 0xdb, 0, 0x32, 1, 0xf8, 0xd3, 12, 0xf1, 0xed, 0x45)
        put(0x190, 0xb7, r.choice([0xc0, 0xc8, 0xd0, 0xd8, 0xe0, 0xe8, 0xf0, 0xf8]), 0x3c, 0xc9)
        code = [0xf3, 0x31, 0xe0, 0xff, 0x21, 0, 0x02, 0x11, 0, 0xf8, 1, 0, 6, 0xed, 0xb0,
                0x3e, 0x0e, 0xed, 0x47]
        for address, value in ((0x24, r.choice([byte() | 0xc0, 803 >> 2])), (0x25, 3), (0x26, 0xf0 | byte()),
                               (0x27, 0x3f)):
            code += [0x3e, address, 0xd3, 4, 0x3e, value, 0xd3, 5]
        code += [0xd3, 8, 0xfb]
        # Fold A into a running digest, so one wrong byte changes every later reply.
        reply = [0xf5, 0xe5, 0x21, 0x30, 0xf8, 0x86, 0x07, 0x77, 0xd3, 12, 0xe1, 0xf1]
        for port, pages in ((8, (0xf0, 0xf4)), (9, (0xe0, 0xe8)), (10, (0xc0, 0xd0)),
                            (11, (0x80, 0xa0))):
            for page in pages:                          # both halves of every bank window
                code += [1, port, byte(), 0xed, 0x78, 0x3a, byte(), page | r.randrange(4)] + reply
        while len(code) < (0x800 if small else 0xb00):
            code += one(r, byte) + reply
        put(0x1000, *code, 0xc3, 0x13, 0x10)
        put(0x200, 0xc3, 0, 0x10)
        return bytes(m)

    def one(r, byte):
        kind, prefix = r.randrange(16), r.choice([0xdd, 0xfd])
        if kind == 0:
            modes = [0x46, 0x56, 0x56, 0x5e, 0x5e, 0x4e, 0x66, 0x6e, 0x76, 0x7e]
            return [0xed, r.choice(modes), 0xfb, 0x76]
        if kind == 1:
            return [0xfb, 0x76]
        if kind == 2:
            return [0xc7 | r.randrange(1, 7) << 3]
        if kind == 3:
            return [0x21, byte(), 0xf9, 1, r.choice([4, 6, 0, 1, 2]), r.randrange(1, 20), 0xed,
                    r.choice([0xa2, 0xaa, 0xb2, 0xba])]
        if kind == 4:
            return [0x21, byte(), 0xf9, 1, r.choice([0x0c, 0x10, 0x20, 0x0c]), r.randrange(1, 20),
                    0xed, r.choice([0xa3, 0xab, 0xb3, 0xbb])]
        if kind == 5:                                   # LD SP from an index register
            return [prefix, 0x21, 0xc0 + r.randrange(16) * 2, 0xff, prefix, 0xf9, prefix, 0xe5,
                    prefix, 0xe1, 0x21, 0xd0, 0xff, 0xf9, 0x31, 0xe0, 0xff]
        if kind == 6:
            return [0xe5, prefix, 0xe5, 0xe3, prefix, 0xe3, 0xe1, prefix, 0xe1]
        if kind == 7:
            return [r.choice([0xf3, 0xfb]), 0, 0xed, r.choice([0x57, 0x5f]), 0xf5, 0xe1, 0x7d, 0xfb]
        if kind == 8:                                   # select a bank, then read it
            return [1, r.choice([8, 9, 10, 11]), byte(), 0xed, r.choice([0x78, 0x70, 0x40, 0x50]),
                    0x3a, byte(), r.choice([0x80, 0xa0, 0xc0, 0xe0, 0xe8, 0xf0, 0xf4])]
        if kind == 9:
            return [prefix, r.choice([0xdd, 0xfd]), prefix, 0, prefix, 0xfb, prefix, 0x3c]
        if kind == 10:
            return [0xed, r.choice([0, 0x77, 0x7f, 0x3f, 0x80, 0xff, 0xa4])]
        if kind == 11:
            return [6, r.randrange(1, 20), 0x3c, 0x10, 0xfd]
        if kind == 12:
            return [0x3e, byte(), 0xb7, r.choice([0x20, 0x28, 0x30, 0x38]), 1, 0x3c]
        if kind == 13:
            return [0xfe, byte(), r.choice([0xc4, 0xcc, 0xd4, 0xdc, 0xe4, 0xec, 0xf4, 0xfc, 0xcd]),
                    0x90, 1]
        if kind == 14:
            return [0x21, byte(), 0xf9, 0x7e, 0xed, r.choice([0x67, 0x6f]), 0x86, 0x27, 0xed, 0x44,
                    0x8e, 0x27, 0x2f, 0x37, 0x3f]
        return [0xdb, r.choice([0, 4, 6, 1, 2])] if r.random() < .8 else \
            [0xd3, r.choice([0x18, 8])]

    r = generator('interrupts', seed)
    commands = [('sr', 0x2700)]
    for _ in range(300 if small else 4500):
        action = r.random()
        if action < .08:
            commands.append(('w8', 0x320000, r.randrange(256)))
        elif action < .082:
            commands.append(('w8', r.choice([0x3a000b, 0x3a001b]), 0))
        elif action < .4:
            commands.append(('delay', r.randrange(3000 if small else 300)))
        commands.append(('r8', 0x320000))
    return Case(commands, 10 if small else 40, sound=image(r),
                system_sound=None if small else image(r))


def reset(seed, small=False):
    """Reset from the host with contacts held, during other programs."""
    r = generator('reset', seed)
    source = r.choice([bus, video, sound, calendar, interrupts]) if not small else bus
    case = source(seed, small)
    case.wraps = source.__name__
    case.reset_at = r.randrange(3, 6 if small else 20)
    case.frames += case.reset_at        # time for the program to finish again
    return case


def watchdog(seed, small=False):
    """Stop kicking after some setup, so the board restarts itself."""
    r = generator('watchdog', seed)
    latch = r.choice([0x3a000b, 0x3a000f, 0x3a0011, 0x3a0013, 0x380001, 0x3a001b])
    commands = [('w8', 0x3a001f, 0), ('w8', 0x3a001d, 0),
                ('w16', 0xd00000 + 2 * r.randrange(64), r.getrandbits(16)),
                ('w8', latch, r.randrange(256)), ('noise', 0x400000, 256, r.getrandbits(16)),
                ('w8', 0x320000, r.randrange(256)), ('sr', r.choice([0x2000, 0x2700])),
                ('call', 0x1000)]
    # Count starts in SRAM, which survives the restart.
    started = words(0x5279, 0xd0, 0xfff0, 0x33f9, 0xd0, 0xfff0, 0x10, 0xf024)
    # Spin on the raster counter, or stop with every interrupt masked.
    hang = words(0x5279, 0x10, 0xf020, 0x3039, 0x3c, 6, 0x33c0, 0x10, 0xf022, 0x60ec) \
        if small or r.random() < .6 else words(0x4e72, r.choice([0x2700, 0x2000]), 0x60fa)
    return Case(commands, 24 if small else 60, program=started + hang,
                sound=None if small else sound(seed).sound)


# FBNeo's mode option picks one of these positions; its choice depends on which are present.
MODES = {
    'MVS_USA': [0xe72943de, 0x62f021f4, 0x2723a5b5, 0x1179a30f, 0x2025b7a2],
    'MVS_JAP': [0xf0e8f27d, 0xacede59c, 0x9fb0abe4, 0xdff6d41f, 0xfbc6d469],
    'UNIBIOS': [0xa7aab458, 0x24858466, 0xa4e8b9b3, 0x0c58093f, 0xa97c89a9, 0x27664eb5, 0x601720ae,
                0x2d50996a, 0x8dabf76b, 0x0c12c2ad, 0xb24b44a0, 0x4fa698e9, 0xe19d3ce9],
}


def positioned(name, seed, small, positions):
    r = generator(name, seed)
    source = r.choice([bus, video, sound, system])
    case = source(seed, small)
    case.wraps = source.__name__
    case.bios_chip = (BIOS[0], positions[seed % len(positions)])
    return case


def firmware(seed, small=False):
    """Other original BIOS positions."""
    return positioned('firmware', seed, small, MODES['MVS_USA'] + MODES['MVS_JAP'])


def universe(seed, small=False):
    """Universe BIOS positions, in a neogeo.zip beside the game."""
    case = positioned('universe', seed, small, MODES['UNIBIOS'])
    case.beside = True
    return case


# Each other panel needs an FBNeo set wired for it. Its media differ from the Rust
# side's, so only work RAM is comparable. FBNeo wires no set to mahjong keys.
PANELS = {
    'paddle': 'popbounc', 'trackball': 'irrmaze', 'mahjong': 'minasan',
    'gambling': 'vliner', 'ftc1b': 'kizuna4p', 'four-player': '4play', 'neotap': 'bpanicdx',
}

# Factual socket sizes and CRCs of those sets, from d_neogeo.cpp at the pin.
PANEL_CHIPS = {
    'popbounc': [
        (0x100000, 0xbe96e44f), (0x20000, 0xb61cf595), (0x200000, 0xeda42d66),
        (0x200000, 0x5e633c65), (0x20000, 0xd4c946dd), (0x200000, 0xedcb1beb),
    ],
    'irrmaze': [
        (0x200000, 0x4c2ff660), (0x20000, 0x5d1ca640), (0x400000, 0xc1d47902),
        (0x400000, 0xe15f972e), (0x20000, 0x880a1abd), (0x200000, 0x5f89c3b4),
        (0x100000, 0x72e3add7),
    ],
    'minasan': [
        (0x80000, 0xc8381327), (0x20000, 0xe5824baa), (0x100000, 0xd0086f94),
        (0x100000, 0xda61f5a6), (0x100000, 0x08df1228), (0x100000, 0x54e87696),
        (0x20000, 0xadd5a226), (0x100000, 0x59ad4459), (0x100000, 0xdf5b4eeb),
    ],
    'vliner': [
        (0x80000, 0x052f93ed), (0x20000, 0x972d8c31), (0x80000, 0x5118f7c0),
        (0x80000, 0xefe9b33e), (0x10000, 0x9b92b7d1),
    ],
    'kizuna4p': [
        (0x200000, 0x75d2b3de), (0x20000, 0xefdc72d7), (0x200000, 0x763ba611),
        (0x200000, 0xe05e8ca6), (0x400000, 0x665c9f16), (0x400000, 0x7f5d03db),
        (0x200000, 0x59013f9e), (0x200000, 0x1c8d5def), (0x200000, 0xc88f7035),
        (0x200000, 0x484ce3ba), (0x20000, 0x1b096820), (0x200000, 0x530c50fd),
        (0x200000, 0x03667a8d), (0x200000, 0x7038c2f9), (0x200000, 0x31b99bd6),
    ],
    '4play': [
        (0x100000, 0x3c3d741b), (0x20000, 0xde828076), (0x20000, 0x7ee8cdcd),
        (0x20000, 0x5132580e),
    ],
    'bpanicdx': [
        (0x80000, 0x8f59134f), (0x20000, 0x387a8f43), (0x80000, 0x9463af81),
        (0x80000, 0xa290a403), (0x20000, 0xd74159c0), (0x80000, 0x55185687),
        (0x80000, 0x7211595d), (0x80000, 0xe08afa9f), (0x80000, 0x5a9d8d69),
    ],
}


def panel(name, seed, small=False):
    """Selector writes, strobes and every input port, with contacts moving."""
    r = generator('panel-' + name, seed)
    # vliner installs no word handler at 0x320000 and FBNeo would crash. The
    # splitter sets ship with a hard DIP on, which the Rust core leaves off.
    wide, dips = name != 'gambling', name not in ('neotap', 'ftc1b')
    out = [('w8', 0x3a001f, 0), ('sr', 0x2000)]
    for _ in range(10 if small else 34):
        for _ in range(3 if small else 6):
            action = r.randrange(10)
            if action < 7:
                out.append(('w8', 0x380001, r.choice(
                    [0, 1, 2, 4, 5, 0x12, 0x24, 0x36, 0x09, 0x1b, r.randrange(256)])))
            elif action == 7:
                strobes = [0x380061, 0x3800e1, 0x380063, 0x3800e3, 0x380065, 0x380067]
                out.append(('w8', r.choice(strobes), r.randrange(256)))
            elif wide:
                out.append(('w16', 0x380000, r.getrandbits(16)))
            for address in (0x300000, 0x300001, 0x300081, 0x340000, 0x380000, 0x320000):
                if address == 0x300001 and not dips:
                    continue
                word = wide and address & 1 == 0 and (dips or address != 0x300000)
                out.append((r.choice(['r8', 'r8', 'r16']) if word else 'r8', address))
        if name == 'gambling':
            for _ in range(4):
                address = 0x200000 + r.randrange(0x2000)
                out += [('w8', address, r.randrange(256)), ('r8', address ^ r.randrange(2)),
                        (r.choice(['r16', 'r32']), 0x200000 + r.randrange(0x1f00) & ~1)]
            out += [('r8', 0x280001), ('r8', 0x2c0001), ('r16', 0x280000), ('r16', 0x2c0000),
                    (r.choice(['r8', 'r16', 'r32']), 0x202000 + r.randrange(0xfdf00) & ~1)]
        out.append(('vbl',))
    reset_at = 7 if small else r.choice([None, 20])
    return Case(out, (14 if small else 38) + (reset_at or 0), panel=name, reset_at=reset_at)


def panel_program(name):
    return lambda seed, small=False: panel(name, seed, small)


PROGRAMS = {
    'sound': sound, 'calendar': calendar, 'video': video, 'widths': widths, 'bus': bus,
    'edges': edges, 'card': card, 'arithmetic': arithmetic, 'system': system, 'z80': z80,
    'interrupts': interrupts, 'reset': reset, 'watchdog': watchdog, 'firmware': firmware,
    'universe': universe,
    **{'panel-' + name: panel_program(name) for name in ('standard', *PANELS)},
}


def idle(name, case, frames):
    """Why a result proves nothing, or None. Two stuck machines also match."""
    name = case.wraps or name
    word = lambda ram, at: ram[at + 1] << 8 | ram[at]
    images = len({image for image, _, _ in frames if image})
    audible = sum(any(audio) for _, audio, _ in frames)
    replies = [frames[-1][2][i] for i in range(0, 0xb000, 2)]
    changes = sum(a != b for a, b in zip(replies, replies[1:]))
    written = max(sum(map(bool, ram[:0xb000])) for _, _, ram in frames)
    if name in ('video', 'widths') and images < 4:
        return f'only {images} different images'
    if name == 'sound' and audible < len(frames) // 2:
        return f'only {audible} audible frames'
    # A host reset clears work RAM, so the program must finish again after it.
    last = frames[case.reset_at or 0:]
    if name != 'watchdog' and not any(
            word(ram, DONE & 0xffff) == 0x55aa for _, _, ram in last):
        # A masked STOP at the end leaves only the block counter.
        blocks = max(word(ram, 0xf01c) for _, _, ram in last)
        if not case.blocks or blocks != case.blocks:
            return 'the program did not finish'
    # Each block of Z80 code ends by replying with a digest.
    if name == 'z80' and changes < case.sound.count(b'\xad\xd3\x0c') * .8:
        return f'only {changes} different Z80 digests in a row'
    if name == 'interrupts' and changes < 100:
        return f'only {changes} changes of the Z80 reply'
    if name == 'watchdog' and max(word(ram, 0xf024) for _, _, ram in frames) < 2:
        return 'the watchdog did not restart the program'
    if case.reset_at is not None and frames[case.reset_at][0] is not None:
        return 'the reset did not hide an image'
    if name != 'watchdog' and images < 4 and audible < 4 and written < 100:
        return f'only {written} bytes of results'
    return None
