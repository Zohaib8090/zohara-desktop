#!/usr/bin/env python3
# test only: ffmpeg ... -f rawvideo -pix_fmt rgb24 - | pixels.py WIDTH HEIGHT R G B [TOLERANCE]
# For each picture, how many of its pixels are near the colour. Prints: pictures, pictures with any, the most in one.
import sys

width, height, r, g, b = (int(n) for n in sys.argv[1:6])
tolerance = int(sys.argv[6]) if len(sys.argv) > 6 else 45
size = width * height * 3
pictures = having = most = 0
while True:
    data = sys.stdin.buffer.read(size)
    if len(data) < size:
        break
    found = sum(1 for i in range(0, size, 3)
                if abs(data[i] - r) <= tolerance and abs(data[i + 1] - g) <= tolerance and abs(data[i + 2] - b) <= tolerance)
    pictures += 1
    having += found > 3
    most = max(most, found)
print(pictures, having, most)
