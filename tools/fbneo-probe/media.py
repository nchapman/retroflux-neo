# SPDX-License-Identifier: MIT
"""Generated MVS media: a scripted 68000 BIOS, a scripted Z80 program and noise.

Nothing here comes from a ROM. Both cores identify chips by size and CRC-32,
so each generated chip ends in four bytes that produce the catalog value.
"""

import io
from pathlib import Path
import random
import re
import struct
import zipfile
import zlib

ROOT = Path(__file__).resolve().parents[2]
CATALOG = (ROOT / 'src/catalog.rs').read_text()
BIOS = (0x20000, 0x91b64be3)
SM1 = (0x20000, 0x94416d67)
SFIX = (0x20000, 0xc2ea0cfd)
CRC = list(range(256))
for _ in range(8):
    CRC = [c >> 1 ^ (0xedb88320 if c & 1 else 0) for c in CRC]


def forge(size, crc, data):
    """Pad data and append the four bytes that give the chip this CRC."""
    if len(data) + 4 > size:
        raise ValueError(f'{len(data):#x} bytes do not fit a {size:#x} byte chip')
    data = bytes(data).ljust(size - 4, b'\0')
    want = crc ^ 0xffffffff
    for _ in range(4):
        index = next(i for i, v in enumerate(CRC) if v >> 24 == want >> 24)
        want = (want ^ CRC[index]) << 8 & 0xffffffff | index
    data += struct.pack('<I', want ^ zlib.crc32(data) ^ 0xffffffff)
    assert zlib.crc32(data) == crc
    return data


def noise(seed, size):
    """Repeat one 4096-byte xorshift block. The Rust replay does the same."""
    x, block = (seed * 0x9e3779b9 | 1) & 0xffffffff, bytearray()
    for _ in range(4096):
        x ^= x << 13 & 0xffffffff
        x ^= x >> 17
        x ^= x << 5 & 0xffffffff
        block.append(x & 255)
    return (bytes(block) * (size // 4096 + 1))[:size]


def swap(data):
    data = bytearray(data)
    data[0::2], data[1::2] = data[1::2], data[0::2]
    return bytes(data)


def padded(data, size):
    """Fill a sound chip with noise, so that every bank reads differently."""
    return data + noise(50, size)[len(data):]


def words(*values):
    return b''.join(struct.pack('>H', v & 0xffff) for v in values)


def catalog_sets():
    sets = {}
    for block in re.split(r'\n    Set \{', (ROOT / 'src/catalog/sets.rs').read_text())[1:]:
        def chips(field):
            row = re.search(field + r': (.*?),\n', block)
            return [(int(s, 16), int(c, 16)) for s, c in
                    re.findall(r'Member::new\((0x\w+), (0x\w+)\)', row[1] if row else '')]
        name = re.search('id: "(.*?)"', block)[1]
        sets[name] = [m for f in ('program', 'sprites', 'samples', 'delta', 'bios', 'fixed', 'sound')
                      for m in chips(f)]
    return sets


def bios_name(crc):
    """The Rust option value for a system ROM."""
    rows = re.findall(r'\(\s*"([^"]+)",\s*Member::new\(0x\w+, (0x\w+)\)', CATALOG)
    return next(name for name, value in rows if int(value, 16) == crc)


SETS = catalog_sets()

# The BIOS interprets a script at 0xc01000. A0 walks it, A1 walks the results
# in work RAM and A2 holds each operand address. Handlers count interrupts and
# exceptions at 0x10f000 and above.
OPS = {}
DONE = 0x10f028                # set when the script reaches its end
RANDOM = (0xeb5a, 0xd441)      # rotate D2 by five, then add the counter
HANDLERS = {
    'w8': (0x2458, 0x3218, 0x1481), 'w16': (0x2458, 0x3218, 0x3481),
    'w32': (0x2458, 0x2218, 0x2481), 'r8': (0x2458, 0x1212, 0x32c1),
    'r16': (0x2458, 0x32d2), 'r32': (0x2458, 0x22d2),
    'delay': (0x3218, 0x51c9, 0xfffe), 'sr': (0x46d8,),
    'vbl': (0x2239, 0x10, 0xf000, 0xb2b9, 0x10, 0xf000, 0x67f8),
    'call': (0x2458, 0x48e7, 0xc0, 0x4e92, 0x4cdf, 0x300),
    'copy': (0x2458, 0x3218, 0x34d8, 0x51c9, 0xfffc),
    'port': (0x2458, 0x3218, 0x3498, 0x51c9, 0xfffc),
    # Generated words to memory, or to one port. The board's watchdog limits
    # one command to about 0x9000 words.
    'noise': (0x2458, 0x3218, 0x3418, *RANDOM, 0x34c2, 0x51c9, 0xfff8),
    'portnoise': (0x2458, 0x3218, 0x3418, *RANDOM, 0x3482, 0x51c9, 0xfff8),
}


def monitor():
    code = words(0x41f9, 0xc0, 0x1000, 0x43f9, 0x10, 0)
    # Kick the watchdog, then jump through the next script word.
    loop = words(0x13fc, 0, 0x30, 1, 0x3018, 0x4efb, 2)
    body = b''
    for name, opcodes in HANDLERS.items():
        OPS[name] = len(body)
        body += words(*opcodes)
        body += words(0x6000, -(len(loop) + len(body) + 2))
    OPS['end'] = len(body)
    body += words(0x13fc, 0, 0x30, 1, 0x60f6)
    code += loop + body
    assert len(code) <= 0x200
    count = lambda at: (0x52b9, 0x10, at)
    handlers = {
        0x600: (*count(0xf000), 0x33fc, 4, 0x3c, 0xc, 0x4e73),
        0x640: (*count(0xf004), 0x33f9, 0x3c, 6, 0x10, 0xf008, 0x33fc, 2, 0x3c, 0xc, 0x4e73),
        0x680: (0x23ef, 2, 0x10, 0xf014, *count(0xf00c), 0x4e73),
        # Step over an opcode whose stacked PC is its own address.
        0x6c0: (0x23ef, 2, 0x10, 0xf018, *count(0xf00c), 0x54af, 2, 0x4e73),
        # TRAP #15 returns in supervisor mode.
        0x700: (*count(0xf010), 0x0057, 0x2000, 0x4e73),
    }
    vectors = [0x10f800, 0xc00400] + [0xc00680] * 62
    vectors[25], vectors[26], vectors[47] = 0xc00600, 0xc00640, 0xc00700
    for fault in (4, 8, 10, 11):
        vectors[fault] = 0xc006c0
    image = bytearray(0x1000)
    image[:256] = struct.pack('>64I', *vectors)
    image[0x400:0x400 + len(code)] = code
    for at, opcodes in handlers.items():
        image[at:at + 2 * len(opcodes)] = words(*opcodes)
    return bytes(image)


MONITOR = monitor()


def script(commands):
    out = b''
    for name, *args in [*commands, ('w16', DONE, 0x55aa), ('end',)]:
        out += words(OPS[name])
        if name in ('w8', 'w16'):
            out += struct.pack('>IH', args[0], args[1] & 0xffff)
        elif name == 'w32':
            out += struct.pack('>II', *args)
        elif name in ('r8', 'r16', 'r32', 'call'):
            out += struct.pack('>I', args[0])
        elif name in ('delay', 'sr'):
            out += words(args[0])
        elif name in ('copy', 'port'):
            out += struct.pack('>IH', args[0], len(args[1]) - 1) + words(*args[1])
        elif name in ('noise', 'portnoise'):
            address, count, seed = args
            out += struct.pack('>IHH', address, count - 1, seed)
    return out


def sound_program(commands=b''):
    """Interpret three-byte commands at 0x0200 in ROM.

    1/2: write a YM2610 bank register. 3: delay. 4: read both status ports.
    5: enable interrupts. 0: stop.
    """
    image = bytearray(0x200)
    start = bytes([0xf3, 0x31, 0xfe, 0xff, 0xed, 0x56, 0xd3, 8, 0x21, 0, 2])
    fetch = bytes([0x7e, 0x23, 0x4e, 0x23, 0x46, 0x23, 0xc3, 0, 1])
    image[:len(start + fetch)] = start + fetch
    again = bytes([0xc3, len(start), 0])
    blocks = [
        bytes([0x79, 0xd3, 4, 0x78, 0xd3, 5]), bytes([0x79, 0xd3, 6, 0x78, 0xd3, 7]),
        bytes([0x0b, 0x78, 0xb1, 0x20, 0xfb]),
        bytes([0xdb, 4, 0xd3, 12, 0xdb, 6, 0xd3, 12]), bytes([0xfb]),
    ]
    tail, entries = b'', []
    for block in blocks:
        entries.append(0x80 + len(tail))
        tail += block + again
    stop = 0x80 + len(tail)
    tail += bytes([0x18, 0xfe])
    dispatch = bytes([0xb7, 0xca, stop, 0])
    for entry in entries:
        dispatch += bytes([0x3d, 0xca, entry, 0])
    dispatch += again
    irq = bytes([0xf5, 0x3a, 0, 0xf8, 0x3c, 0x32, 0, 0xf8, 0xd3, 12, 0x3e, 0x27, 0xd3, 4,
                 0x3e, 0x3f, 0xd3, 5, 0xf1, 0xfb, 0xed, 0x4d])
    nmi = bytes([0xf5, 0xdb, 0, 0x32, 1, 0xf8, 0xd3, 12, 0xf1, 0xed, 0x45])
    for at, code in ((0x38, irq), (0x66, nmi), (0x80, tail), (0x100, dispatch)):
        image[at:at + len(code)] = code
    return bytes(image) + commands


def cartridge(program):
    """Program ROM from 0x1000 up, with TRAP vectors the BIOS can't supply."""
    traps = struct.pack('>16I', *[0xc00680] * 15, 0xc00700)
    return bytes(0x80) + traps + bytes(0xf40) + program


def zipped(files):
    out = io.BytesIO()
    with zipfile.ZipFile(out, 'w') as archive:
        for index, data in enumerate(files):
            archive.writestr(zipfile.ZipInfo(f'part-{index}'), data)
    return out.getvalue()


class Case:
    """One generated machine and everything its host does to it."""

    def __init__(self, commands, frames, *, program=b'', sound=None, system_sound=None,
                 game='puzzledp', panel='standard', bios=BIOS, card=False, reset_at=None,
                 blocks=0):
        self.bios = MONITOR + script(commands)
        self.cart = cartridge(program)
        self.sound = sound_program() if sound is None else sound
        self.system_sound = self.sound if system_sound is None else system_sound
        self.frames, self.game, self.panel = frames, game, panel
        self.bios_chip, self.card, self.reset_at = bios, card, reset_at
        self.blocks = blocks        # a CPU program's last progress report
        self.beside = False         # neogeo.zip is with the game, not in system
        self.wraps = None           # the program that reset or firmware runs

    def firmware(self, extra=()):
        """neogeo.zip. Both cores require the default BIOS, whichever they run."""
        chips = list(dict.fromkeys([self.bios_chip, BIOS, *extra]))
        return zipped([*(forge(*chip, swap(self.bios)) for chip in chips),
                       forge(*SM1, padded(self.system_sound, SM1[0] - 4)),
                       forge(*SFIX, noise(100, 0x1fff0))])

    def content(self, chips):
        """The cartridge ZIP. The first chip is the program, the last the Z80."""
        last = len(chips) - 1
        return zipped([forge(*chip, swap(self.cart) if i == 0
                             else padded(self.sound, chip[0] - 4) if i == last
                             else noise(i + 1, chip[0] - 4)) for i, chip in enumerate(chips)])


def hashed(value):
    """Ten unpredictable bits. The Rust replay presses the same contacts."""
    return (value * 0x9e3779b1 & 0xffffffff) >> 22


SELECT = 10                     # the pad button that this core reads as Select


def pad(frame, port, panel):
    """Held buttons. FBNeo binds nothing to Service, Test or a gambling cabinet's keys."""
    mask = {'trackball': 0x00c, 'paddle': 0x1ff}.get(panel, 0x3ff)
    # FBNeo offers no Select on the sets that have these two panels.
    wired = panel not in ('gambling', 'trackball')
    select = wired and hashed(0x10000 + frame * 8 + port) & 1
    return hashed(frame * 8 + port + 1) & mask | select << SELECT


def motion(frame, port, axis):
    return (hashed(frame * 8 + 5 + port * 2 + axis) >> 3) - 64


def generator(name, seed):
    return random.Random(f'{name}/{seed}')
