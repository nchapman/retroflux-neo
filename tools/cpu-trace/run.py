"""Measure unmodified processor policies with a generated program, never a game."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile


HERE = Path(__file__).resolve().parent
FB = '88e7f4a5966d1f5f6e9a6ea889c406dce7b3d4ab'
GX = '4713de3f1a4f70e5087cd4d49ed01344845599e6'


def pinned(path, revision):
    root = Path(path).resolve(strict=True)
    git = ['git', '-C', root]
    if subprocess.check_output([*git, 'rev-parse', 'HEAD'], text=True).strip() != revision:
        raise SystemExit('expected trusted checkout at ' + revision)
    subprocess.run([*git, 'diff', '--quiet', 'HEAD', '--'], check=True)
    return root


def build(fb, gx, work):
    src = fb / 'src'
    cpu = src / 'cpu/m68k'
    subprocess.run([
        'cc', '-O2', '-D__fastcall=', '-DLSB_FIRST', '-DINLINE=static inline',
        '-I', src / 'burn', '-I', cpu, HERE / 'fb.c', cpu / 'm68kcpu.c',
        cpu / 'm68kops.c', '-lm', '-o', work / 'fb',
    ], check=True)
    z80 = src / 'cpu/z80'
    libretro = src / 'burner/libretro'
    subprocess.run([
        'c++', '-std=c++17', '-O2', '-DLSB_FIRST', '-D__fastcall=', '-D__cdecl=',
        '-DINLINE=static inline', '-Wno-write-strings', '-I', src / 'burn',
        '-I', src / 'burn/devices', '-I', libretro, '-I', libretro / 'libretro-common/include',
        '-I', z80, HERE / 'fb_z80.cpp', z80 / 'z80.cpp', '-o', work / 'fb_z80',
    ], check=True)
    # Let the guest's lockfile select the exact decoder and state artifacts.
    build_log = subprocess.check_output([
        'cargo', 'build', '--offline', '--release', '--locked', '--lib',
        '--message-format=json', '-p', 'retroflux-genesis',
    ], cwd=gx, text=True)
    libs = {}
    for line in build_log.splitlines():
        item = json.loads(line)
        if item['reason'] == 'compiler-artifact':
            for name in item['filenames']:
                if name.endswith('.rlib'):
                    libs[item['target']['name']] = Path(name)
    # Keep the guest's private modules and embedded notices in their own tree.
    for name in ('m68k.rs', 'm68k', 'z80.rs', 'z80'):
        (work / name).symlink_to(gx / 'src' / name)
    command = ['rustc', '--edition=2024', '-O']
    for name in ('retroflux_cpu', 'retroflux_state'):
        command.extend(['--extern', f'{name}={libs[name]}', '-L', f'dependency={libs[name].parent}'])
    for probe in ('gx', 'gx_z80'):
        source = probe + '.rs'
        (work / source).symlink_to(HERE / source)
        subprocess.run([*command, '-o', probe, source], cwd=work, check=True)


def program():
    ram = bytearray(4096)
    ram[:8] = bytes.fromhex('00000f00 00000100')  # SSP and reset PC
    ram[0x68:0x6c] = bytes.fromhex('00000200')  # level 2 autovector
    # Lower interrupt mask; moveq, addq, word store, long store; cross refresh.
    body = bytes.fromhex('46fc 2000 7003 5280 31c0 0400 21fc 11223344 0402')
    body += bytes.fromhex('4e71') * 48
    ram[0x100:0x100 + len(body)] = body
    ram[0x200:0x210] = bytes.fromhex('4e71') * 8
    return ram


def trace(exe, ram, count):
    result = subprocess.check_output([exe], input=ram, timeout=10)
    steps = []
    accesses = []
    for line in result.decode().splitlines():
        tick, kind, address, value = line.split()
        if kind == 's':
            if int(address, 16) != len(steps):
                raise ValueError('missing step boundary')
            steps.append((int(tick), accesses))
            accesses = []
        else:
            accesses.append((int(tick), kind, int(address, 16), int(value, 16)))
    if len(steps) != count + 1 or accesses:
        raise ValueError('incomplete trace')
    return steps


def relative(steps, index):
    start = steps[index - 1][0] if index else 0
    end, accesses = steps[index]
    return end - start, [(tick - start, op, addr, value) for tick, op, addr, value in accesses]


def check_main(fb, gx):
    if fb[0][1] != gx[0][1] or (fb[0][0], gx[0][0]) != (0, 40):
        raise ValueError('reset reads or reset cycle policy changed')
    for index in range(1, 45):
        a, b = relative(fb, index), relative(gx, index)
        if a[1] != b[1] or b[0] - a[0] != (2 if index in (12, 44) else 0):
            raise ValueError(f'68000 access or refresh policy changed at step {index}')
    if (relative(fb, 45)[0], relative(gx, 45)[0]) != (48, 56):
        raise ValueError('68000 interrupt cycle policy changed')
    if (44, 'r', 0x200, 0x4e71) not in relative(fb, 45)[1] or (0, 'r', 0x200, 0x4e71) not in relative(gx, 46)[1]:
        raise ValueError('68000 handler fetch timing changed')
    for name, steps in [('FBNeo', fb), ('Genesis', gx)]:
        writes = [(addr, value) for _, events in steps for _, kind, addr, value in events
                  if kind == 'w' and 0x400 <= addr < 0x406]
        if writes != [(0x400, 4), (0x402, 0x1122), (0x404, 0x3344)]:
            raise ValueError(f'{name}: bad stores {writes}')
        if not any(kind == 'i' and addr == 2 for _, kind, addr, _ in steps[45][1]):
            raise ValueError(f'{name}: missing level 2 acknowledge')


def check_sound(fb, gx):
    for index in range(1, 8):
        a, b = relative(fb, index), relative(gx, index)
        if a[0] != b[0] or [e[1:] for e in a[1]] != [e[1:] for e in b[1]]:
            raise ValueError(f'Z80 cycles or ordered accesses changed at step {index}')
    for step, vector, cycles in [(8, 0x38, 13), (10, 0x66, 11)]:
        a, b = relative(fb, step), relative(gx, step)
        if (a[0], b[0]) != (cycles + 4, cycles):
            raise ValueError(f'Z80 interrupt cycle policy changed at step {step}')
        if (cycles, 'r', vector, 0) not in a[1] or (4, 'r', vector, 0) not in relative(gx, step + 1)[1]:
            raise ValueError(f'Z80 handler entry changed at step {step}')
    for name, steps in [('FBNeo', fb), ('Genesis', gx)]:
        effects = [(op, addr, value) for _, events in steps[:8] for _, op, addr, value in events
                   if op != 'r']
        if effects != [('O', 0x1234, 0x12), ('I', 0x1256, 0xab), ('w', 0x4000, 0xab)]:
            raise ValueError(f'{name}: bad Z80 effects {effects}')


def report(fb, gx):
    print('step: FBNeo vs Genesis; elapsed cycles, ordered bus accesses (tick, op, address, value)')
    for index in range(len(fb)):
        a, b = relative(fb, index), relative(gx, index)
        if a != b or index < 6:
            print(f'{index}: {a}')
            print('    ' + ('same' if a == b else str(b)))


if __name__ == '__main__':
    if len(sys.argv) != 3 or sys.byteorder != 'little':
        raise SystemExit('Usage on little-endian hosts: run.py TRUSTED_FBNEO TRUSTED_GENESIS')
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp)
        build(pinned(sys.argv[1], FB), pinned(sys.argv[2], GX), path)
        data = program()
        print('68000')
        pair = [trace(path / cpu, data, 48) for cpu in ('fb', 'gx')]
        check_main(*pair)
        report(*pair)
        print('Z80')
        sound = bytearray(65536)
        # Stack, LD A, OUT/IN, store, EI, HALT. IRQ arrives before EI; NMI later.
        sound[:14] = bytes.fromhex('3100f0 3e12 d334 db56 320040 fb 76')
        pair = [trace(path / cpu, sound, 12) for cpu in ('fb_z80', 'gx_z80')]
        report(*pair)
        check_sound(*pair)
        print('Verified the pinned 68000 and Z80 policy differences; not board parity.')
