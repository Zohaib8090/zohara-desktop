#!/usr/bin/env python3
"""Test only: a stand-in for iio-sensor-proxy (net.hadess.SensorProxy) on a private bus, so that no real accelerometer is
read. fake_sensor.py ADDRESS LOG FIFO. Lines written to FIFO: "orient WORD" (normal, left-up, bottom-up, right-up, or
anything else), "absent" (no accelerometer: HasAccelerometer false), "present".
Logs: "claim", "release", "orient WORD" (as sent), "get NAME" (a property asked). D-Bus is spoken by hand, as in
fake_logind.py: only what the compositor's calls need."""
import array, os, select, socket, struct, sys

address, log_path, fifo = sys.argv[1:4]
log_file = open(log_path, 'a', buffering=1)
def log(*a): print(*a, file=log_file)
NAME, PATH, IFACE = 'net.hadess.SensorProxy', '/net/hadess/SensorProxy', 'net.hadess.SensorProxy'

def pad(b, n): return b + b'\0' * (-len(b) % n)
def s_(t): t = t.encode(); return struct.pack('<I', len(t)) + t + b'\0'
def g_(t): return bytes([len(t)]) + t.encode() + b'\0'

serial = 0
def send(kind, fields, sig='', body=b''):
    global serial
    serial += 1
    out = b''
    for code, type_, value in fields + ([(8, 'g', sig)] if sig else []):
        out = pad(out, 8) + bytes([code]) + g_(type_)
        if type_ == 'u':
            out = pad(out, 4) + struct.pack('<I', value)
        elif type_ == 'g':
            out += g_(value)
        else:
            out = pad(out, 4) + s_(value)
    msg = pad(struct.pack('<cBBBII', b'l', kind, 1, 1, len(body), serial) + struct.pack('<I', len(out)) + out, 8) + body
    bus.sendmsg([msg], [])

def parse(msg):
    """(kind, serial, {field: value}, body)"""
    kind, body_len, number, fields_len = msg[1], *struct.unpack('<III', msg[4:16])
    at, fields = 16, {}
    while at < 16 + fields_len:
        at += -at % 8
        if at >= 16 + fields_len:
            break
        code, n = msg[at], msg[at + 1]
        type_ = msg[at + 2:at + 2 + n].decode()
        at += 3 + n
        if type_ == 'g':
            n = msg[at]
            fields[code], at = msg[at + 1:at + 1 + n].decode(), at + 2 + n
        else:
            at += -at % 4
            n = struct.unpack('<I', msg[at:at + 4])[0]
            if type_ == 'u':
                fields[code], at = n, at + 4
            else:
                fields[code], at = msg[at + 4:at + 4 + n].decode(), at + 5 + n
    start = 16 + fields_len + (-fields_len % 8)
    return kind, number, fields, msg[start:start + body_len]

def strings(body):
    """The strings of a body of 's' or 'ss' (the second follows the first, four-byte aligned)."""
    out, at = [], 0
    while at + 4 <= len(body):
        n = struct.unpack('<I', body[at:at + 4])[0]
        out.append(body[at + 4:at + 4 + n].decode())
        at = at + 4 + n + 1
        at += -at % 4
    return out

path = address.split('path=', 1)[1].split(',')[0]
bus = socket.socket(socket.AF_UNIX)
bus.connect(path)
bus.sendall(b'\0AUTH EXTERNAL ' + str(os.getuid()).encode().hex().encode() + b'\r\n')
assert bus.recv(256).startswith(b'OK')
bus.sendall(b'BEGIN\r\n')
def to_bus(member, sig='', body=b''):
    send(1, [(1, 'o', '/org/freedesktop/DBus'), (2, 's', 'org.freedesktop.DBus'), (3, 's', member), (6, 's', 'org.freedesktop.DBus')], sig, body)
to_bus('Hello')
to_bus('RequestName', 'su', pad(s_(NAME), 4) + struct.pack('<I', 0))

present = True
orientation = 'normal'
buf = b''

def reply(to, sig='', body=b''):
    send(2, [(5, 'u', to[0]), (6, 's', to[1])], sig, body)

def variant(kind, value):
    if kind == 'b':
        return pad(g_('b'), 4) + struct.pack('<I', 1 if value else 0)
    return pad(g_('s'), 4) + s_(value)

def call(number, fields, body):
    member, to = fields.get(3), (number, fields.get(7))
    if member in ('ClaimAccelerometer', 'ReleaseAccelerometer'):
        log('claim' if member.startswith('Claim') else 'release')
        reply(to)
    elif member == 'Get':
        iface, prop = strings(body)
        log('get', prop)
        if prop == 'HasAccelerometer':
            reply(to, 'v', variant('b', present))
        elif prop == 'AccelerometerOrientation':
            reply(to, 'v', variant('s', orientation))
        else:
            send(3, [(4, 's', 'org.freedesktop.DBus.Error.UnknownProperty'), (5, 'u', number), (6, 's', fields.get(7))])
    else:
        send(3, [(4, 's', 'org.freedesktop.DBus.Error.UnknownMethod'), (5, 'u', number), (6, 's', fields.get(7))])

def orient_changed(word):
    """PropertiesChanged for AccelerometerOrientation: a{sv} of one entry, then an empty as."""
    # every part is aligned from the start of the body: the array's length on 4, its first entry on 8
    body = pad(pad(s_(IFACE), 4) + struct.pack('<I', 0), 8)
    start = len(body)
    body += s_('AccelerometerOrientation') + g_('s')
    body = pad(body, 4) + s_(word)
    length = struct.pack('<I', len(body) - start)
    at = len(pad(s_(IFACE), 4))
    body = pad(body[:at] + length + body[at + 4:], 4) + struct.pack('<I', 0)
    send(4, [(1, 'o', PATH), (2, 's', 'org.freedesktop.DBus.Properties'), (3, 's', 'PropertiesChanged')], 'sa{sv}as', body)

if not os.path.exists(fifo):
    os.mkfifo(fifo)
pipe = os.open(fifo, os.O_RDWR | os.O_NONBLOCK)
text = b''
while True:
    for ready in select.select([bus, pipe], [], [], 1)[0]:
        if ready is bus:
            data = bus.recv(65536)
            if not data:
                sys.exit(0)
            buf += data
            while len(buf) >= 16:
                body_len, _, fields_len = struct.unpack('<III', buf[4:16])
                size = 16 + fields_len + (-fields_len % 8) + body_len
                if len(buf) < size:
                    break
                msg, buf = buf[:size], buf[size:]
                kind, number, fields, body = parse(msg)
                if kind == 1:
                    call(number, fields, body)
        elif ready == pipe:
            text += os.read(pipe, 4096)
            while b'\n' in text:
                line, text = text.split(b'\n', 1)
                what, _, arg = line.decode().partition(' ')
                if what == 'orient':
                    orientation = arg.strip()
                    orient_changed(orientation)
                elif what == 'absent':
                    present = False
                elif what == 'present':
                    present = True
                log('did', line.decode())
