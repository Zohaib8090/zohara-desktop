#!/usr/bin/env python3
# test only: ffmpeg ... -vf fps=4,format=rgb24,crop=1:1:X:Y -f rawvideo -pix_fmt rgb24 - | timeline.py
# A letter a quarter of a second for the colour of that point: R, G or B for the test window's three, ? otherwise.
import sys

data = sys.stdin.buffer.read()


def letter(r, g, b):
    if r > 150 and g < 90:
        return "R"
    if g > 130 and r < 90:
        return "G"
    if b > 150 and r < 110:
        return "B"
    return "?"


print("".join(letter(*data[i:i + 3]) for i in range(0, len(data) - 2, 3)))
