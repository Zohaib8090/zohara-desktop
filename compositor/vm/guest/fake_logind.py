#!/usr/bin/env python3
"""Test only: a stand-in for logind on a private bus, so that nothing ever really sleeps.
fake_logind.py ADDRESS LOG FIFO. Lines written to FIFO: "sleep", "wake", "block WHAT" (BlockInhibited), "block", "can METHOD ANSWER"
(what CanHibernate and the like answer; "na" until told). Logs: "inhibit" (the sleep delay), "what WHAT MODE" (any other Inhibit: the power key and lid blocks), "released TIME",
"suspend", "poweroff", "hibernate",
"suspendthenhibernate". D-Bus is spoken by hand: only what these calls need."""
import array, os, select, socket, struct, sys, time

address, log_path, fifo = sys.argv[1:4]
log_file = open(log_path, 'a', buffering=1)
def log(*a): print(*a, file=log_file)
NAME, PATH, IFACE = 'org.freedesktop.login1', '/org/freedesktop/login1', 'org.freedesktop.login1.Manager'

def pad(b, n): return b + b'\0' * (-len(b) % n)
def s_(t): t = t.encode(); return struct.pack('<I', len(t)) + t + b'\0'
def g_(t): return bytes([len(t)]) + t.encode() + b'\0'

serial = 0
def send(kind, fields, sig='', body=b'', fds=()):
    global serial
    serial += 1
    out = b''
    for code, type_, value in fields + ([(8, 'g', sig)] if sig else []) + ([(9, 'u', len(fds))] if fds else []):
        out = pad(out, 8) + bytes([code]) + g_(type_)
        if type_ == 'u':
            out = pad(out, 4) + struct.pack('<I', value)
        elif type_ == 'g':
            out += g_(value)
        else:
            out = pad(out, 4) + s_(value)
    msg = pad(struct.pack('<cBBBII', b'l', kind, 1, 1, len(body), serial) + struct.pack('<I', len(out)) + out, 8) + body
    anc = [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))] if fds else []
    bus.sendmsg([msg], anc)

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

path = address.split('path=', 1)[1].split(',')[0]
bus = socket.socket(socket.AF_UNIX)
bus.connect(path)
bus.sendall(b'\0AUTH EXTERNAL ' + str(os.getuid()).encode().hex().encode() + b'\r\n')
assert bus.recv(256).startswith(b'OK')
bus.sendall(b'NEGOTIATE_UNIX_FD\r\n')
assert bus.recv(256).startswith(b'AGREE')
bus.sendall(b'BEGIN\r\n')
def to_bus(member, sig='', body=b''):
    send(1, [(1, 'o', '/org/freedesktop/DBus'), (2, 's', 'org.freedesktop.DBus'), (3, 's', member), (6, 's', 'org.freedesktop.DBus')], sig, body)
to_bus('Hello')
to_bus('RequestName', 'su', pad(s_(NAME), 4) + struct.pack('<I', 0))

blocked, held, buf = '', [], b''
cans = {}

def reply(to, sig='', body=b'', fds=()):
    send(2, [(5, 'u', to[0]), (6, 's', to[1])], sig, body, fds)

def variant(text):
    return pad(g_('s'), 4) + s_(text)

def strings(body):
    """The string arguments of a call's body, each at a 4-byte boundary."""
    out, at = [], 0
    while at < len(body):
        n = struct.unpack('<I', body[at:at + 4])[0]
        out.append(body[at + 4:at + 4 + n].decode())
        at += 4 + n + 1
        at += -at % 4
    return out

def call(number, fields, body):
    member, to = fields.get(3), (number, fields.get(7))
    if member == 'Inhibit':
        ours, theirs = socket.socketpair()
        reply(to, 'h', struct.pack('<I', 0), [theirs.fileno()])
        theirs.close()
        held.append(ours)
        what, _, _, mode = strings(body)[:4]
        log('inhibit' if what == 'sleep' else f'what {what} {mode}')
    elif member in ('Suspend', 'PowerOff', 'Hibernate', 'SuspendThenHibernate'):
        log(member.lower())
        reply(to)
    elif member.startswith('Can'):
        reply(to, 's', s_(cans.get(member, 'na')))
    elif member == 'ListInhibitors':
        # an empty array of structs: its length, then the padding to 8 that the first one would have had
        reply(to, 'a(ssssuu)', struct.pack('<II', 0, 0))
    elif member == 'Get':
        reply(to, 'v', variant(blocked))
    else:
        send(3, [(4, 's', NAME + '.Unknown'), (5, 'u', number), (6, 's', fields.get(7))])

if not os.path.exists(fifo):
    os.mkfifo(fifo)
pipe = os.open(fifo, os.O_RDWR | os.O_NONBLOCK)
text = b''
while True:
    for ready in select.select([bus, pipe] + held, [], [], 1)[0]:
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
                if what in ('sleep', 'wake'):
                    send(4, [(1, 'o', PATH), (2, 's', IFACE), (3, 's', 'PrepareForSleep')], 'b', struct.pack('<I', what == 'sleep'))
                elif what == 'block':
                    blocked = arg
                elif what == 'can':
                    method, _, answer = arg.partition(' ')
                    cans[method] = answer
                log('did', line.decode())
        elif not ready.recv(16):
            held.remove(ready)
            ready.close()
            log('released', time.time())
