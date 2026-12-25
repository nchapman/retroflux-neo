# SPDX-License-Identifier: MIT
"""Run one libretro core in this process and collect its output per frame."""

import ctypes as C
from ctypes import POINTER as P
import os
from pathlib import Path
import pickle
import sys

import media

MOUSE_BALL = 0x305  # RETROMOUSE_BALL in FBNeo's retro_input.h


class Variable(C.Structure):
    _fields_ = [('key', C.c_char_p), ('value', C.c_char_p)]


class Game(C.Structure):
    _fields_ = [('path', C.c_char_p), ('data', C.c_void_p), ('size', C.c_size_t),
                ('meta', C.c_char_p)]


class AvInfo(C.Structure):
    _fields_ = [(n, C.c_uint) for n in ('width', 'height', 'max_width', 'max_height')] + [
        ('aspect', C.c_float), ('fps', C.c_double), ('rate', C.c_double)]


def play(core, content, system, options, frames, panel, reset_at, mouse, select):
    lib = C.CDLL(core)
    options = {k.encode(): v.encode() for k, v in options.items()}
    system = system.encode()
    now, image, audio = [0], [None], bytearray()
    kept = {}  # unchanged pictures and RAM are stored once

    @C.CFUNCTYPE(C.c_bool, C.c_uint, C.c_void_p)
    def environment(command, data):
        command &= 0xffff
        if command == 15:  # GET_VARIABLE
            variable = C.cast(data, P(Variable)).contents
            variable.value = options.get(variable.key)
            return variable.value is not None
        if command == 16:  # SET_VARIABLES: take each first choice as its default
            rows, index = C.cast(data, P(Variable)), 0
            while rows[index].key:
                choices = rows[index].value.split(b'; ', 1)[1]
                options.setdefault(rows[index].key, choices.split(b'|')[0])
                index += 1
            return True
        if command in (9, 31):  # system and save directories
            C.cast(data, P(C.c_char_p))[0] = system
            return True
        if command == 10:  # SET_PIXEL_FORMAT
            return C.cast(data, P(C.c_int))[0] == 1
        if command == 17:  # GET_VARIABLE_UPDATE
            C.cast(data, P(C.c_bool))[0] = False
            return True
        return False

    @C.CFUNCTYPE(None, C.c_void_p, C.c_uint, C.c_uint, C.c_size_t)
    def video(data, width, height, pitch):
        image[0] = None
        if data:
            pixels = bytearray(b''.join(
                C.string_at(data + y * pitch, width * 4) for y in range(height)))
            pixels[3::4] = bytes(width * height)
            image[0] = bytes(pixels)

    @C.CFUNCTYPE(C.c_size_t, P(C.c_int16), C.c_size_t)
    def batch(data, count):
        audio.extend(C.string_at(data, count * 4))
        return count

    @C.CFUNCTYPE(None, C.c_int16, C.c_int16)
    def sample(left, right):
        audio.extend(left.to_bytes(2, 'little', signed=True))
        audio.extend(right.to_bytes(2, 'little', signed=True))

    @C.CFUNCTYPE(C.c_int16, C.c_uint, C.c_uint, C.c_uint, C.c_uint)
    def contact(port, device, _index, which):
        if device & 255 == 1 and port < 4:
            held = media.pad(now[0], port, panel)
            if held >> media.SELECT & 1:
                held = held & ~(1 << media.SELECT) | 1 << select
            return held if which == 256 else held >> which & 1 if which < 16 else 0
        if device & 255 == 2 and port < 2 and which < 2:
            return media.motion(now[0], port, which)
        return 0

    poll = C.CFUNCTYPE(None)(lambda: None)
    lib.retro_set_environment(environment)
    lib.retro_init()
    lib.retro_set_video_refresh(video)
    lib.retro_set_audio_sample(sample)
    lib.retro_set_audio_sample_batch(batch)
    lib.retro_set_input_poll(poll)
    lib.retro_set_input_state(contact)
    data = Path(content).read_bytes()
    buffer = C.create_string_buffer(data, len(data))
    lib.retro_load_game.restype = C.c_bool
    game = Game(content.encode(), C.cast(buffer, C.c_void_p), len(data), None)
    if not lib.retro_load_game(C.byref(game)):
        raise SystemExit('the core refused the generated media')
    info = AvInfo()
    lib.retro_get_system_av_info(C.byref(info))
    if mouse:
        for port in (0, 1):
            lib.retro_set_controller_port_device(port, MOUSE_BALL)
    lib.retro_get_memory_data.restype = C.c_void_p
    lib.retro_get_memory_size.restype = C.c_size_t
    result = []
    for frame in range(frames):
        if frame == reset_at:
            # The hidden reset interval still polls nothing. Hosts then ask
            # for AV info, which suppresses one image.
            lib.retro_reset()
            lib.retro_get_system_av_info(C.byref(info))
        now[0], image[0] = frame, None
        audio.clear()
        lib.retro_run()
        ram = C.string_at(lib.retro_get_memory_data(2), lib.retro_get_memory_size(2))
        for channel, data in (('image', image[0]), ('ram', ram)):
            if data is not None and kept.get(channel) != data:
                kept[channel] = data
        shown = kept['image'] if image[0] is not None else None
        result.append((shown, bytes(audio), kept['ram']))
    return result


if __name__ == '__main__':
    job = Path(sys.argv[1])
    result = play(**pickle.loads(job.read_bytes()))
    job.with_suffix('.out').write_bytes(pickle.dumps(result))
    # Neither core needs its teardown, and an instrumented one needs exit().
    if 'LLVM_PROFILE_FILE' not in os.environ:
        os._exit(0)
