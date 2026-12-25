#!/usr/bin/env python3
"""test only: a screen program (wlr-output-management) speaking the wire protocol itself, so the VM needs no download.

  randr.py list
  randr.py apply|test [NAME:option,option ...]     options: off  pos=X;Y  scale=S  mode=WxH  custom=WxH  transform=N
  randr.py stale                                   applies with an old serial

Screens not named are kept as they are."""
import os, socket, struct, sys

sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
sock.settimeout(10)
sock.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
ids = 1
def new():
    global ids
    ids += 1
    return ids

def word(n):
    return struct.pack('<i', n)

def text(s):
    b = s.encode() + b'\0'
    return struct.pack('<I', len(b)) + b + b'\0' * (-len(b) % 4)

def send(obj, op, body=b''):
    sock.sendall(struct.pack('<II', obj, (8 + len(body)) << 16 | op) + body)

buf = b''
def receive():
    global buf
    while True:
        if len(buf) >= 8:
            obj, head = struct.unpack('<II', buf[:8])
            size = head >> 16
            if len(buf) >= size:
                body, buf = buf[8:size], buf[size:]
                return obj, head & 0xffff, body
        more = sock.recv(65536)
        if not more:
            raise SystemExit('disconnected')
        buf += more

def read_text(body, at=0):
    n = struct.unpack_from('<I', body, at)[0]
    return body[at + 4:at + 4 + n - 1].decode(), at + 4 + n + (-n % 4)

def num(body, at=0):
    return struct.unpack_from('<i', body, at)[0]

registry = new()
send(1, 1, word(registry))
sync = new()
send(1, 0, word(sync))
found = None
while True:
    obj, op, body = receive()
    if obj == sync:
        break
    if obj == registry and op == 0:
        interface, at = read_text(body, 4)
        if interface == 'zwlr_output_manager_v1':
            found = (num(body), num(body, at))
if not found:
    print('no manager')
    sys.exit()
manager = new()
send(registry, 0, word(found[0]) + text('zwlr_output_manager_v1') + word(min(found[1], 4)) + word(manager))
heads, modes, serial = {}, {}, None
while serial is None:
    obj, op, body = receive()
    if obj == manager and op == 0:
        heads[num(body) & 0xffffffff] = {'modes': [], 'enabled': 0, 'mode': None, 'pos': (0, 0), 'scale': 1.0}
    elif obj == manager and op == 1:
        serial = num(body) & 0xffffffff
    elif obj in heads:
        h = heads[obj]
        if op == 0: h['name'] = read_text(body)[0]
        elif op == 3:
            m = num(body) & 0xffffffff
            h['modes'].append(m)
            modes[m] = [0, 0]
        elif op == 4: h['enabled'] = num(body)
        elif op == 5: h['mode'] = num(body) & 0xffffffff
        elif op == 6: h['pos'] = (num(body), num(body, 4))
        elif op == 8: h['scale'] = num(body) / 256
    elif obj in modes and op == 0:
        modes[obj] = [num(body), num(body, 4)]

command = sys.argv[1]
if command == 'list':
    for h in heads.values():
        size = '%dx%d' % tuple(modes[h['mode']]) if h['enabled'] and h['mode'] else '-'
        print(f"head {h['name']} enabled={h['enabled']} mode={size} pos={h['pos'][0]},{h['pos'][1]} scale={h['scale']:g} "
              f"modes={','.join('%dx%d' % tuple(modes[m]) for m in h['modes'])}")
    sys.exit()

wanted = {a.split(':', 1)[0]: a.split(':', 1)[1].split(',') for a in sys.argv[2:]}
config = new()
send(manager, 0, word(config) + struct.pack('<I', serial - 1 if command == 'stale' else serial))
for obj, h in heads.items():
    options = dict(o.split('=', 1) if '=' in o else (o, '') for o in wanted.get(h['name'], []))
    if 'off' in options or (not options and not h['enabled']):
        send(config, 1, struct.pack('<I', obj))
        continue
    one = new()
    send(config, 0, word(one) + struct.pack('<I', obj))
    if 'mode' in options:
        size = [int(v) for v in options['mode'].split('x')]
        send(one, 0, struct.pack('<I', next(m for m in h['modes'] if modes[m] == size)))
    if 'custom' in options:
        w, t = options['custom'].split('x')
        send(one, 1, word(int(w)) + word(int(t)) + word(0))
    # a screen that stays on keeps its place unless told otherwise, as wlr-randr does it
    if 'pos' in options:
        send(one, 2, b''.join(word(int(v)) for v in options['pos'].split(';')))
    elif h['enabled']:
        send(one, 2, word(h['pos'][0]) + word(h['pos'][1]))
    if 'transform' in options:
        send(one, 3, word(int(options['transform'])))
    if 'scale' in options:
        send(one, 4, word(round(float(options['scale']) * 256)))
send(config, 3 if command == 'test' else 2)
while True:
    obj, op, body = receive()
    if obj == config:
        print(('succeeded', 'failed', 'cancelled')[op])
        break
    if obj == 1 and op == 0:
        print('protocol error', read_text(body, 8)[0])
        break
