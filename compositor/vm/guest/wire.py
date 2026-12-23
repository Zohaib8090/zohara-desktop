"""Test only: just enough of the Wayland protocol, spoken by hand, for the little test programs."""
import array, mmap, os, select, socket, struct

class Wire:
    def __init__(self, log):
        self.log_file = open(log, 'a', buffering=1)
        # the compositor hands a program it starts itself its connection ready made
        if 'WAYLAND_SOCKET' in os.environ:
            self.s = socket.socket(fileno=int(os.environ['WAYLAND_SOCKET']))
        else:
            self.s = socket.socket(socket.AF_UNIX)
            self.s.connect(os.path.join(os.environ['XDG_RUNTIME_DIR'], os.environ['WAYLAND_DISPLAY']))
        self.handlers, self.globals, self.next, self.buf = {}, [], 2, b''
        self.registry = self.new(self._global)
        self.send(1, 1, u(self.registry))
        self.roundtrip()

    def log(self, *a):
        print(*a, file=self.log_file)

    def new(self, handler=None):
        i, self.next = self.next, self.next + 1
        self.handlers[i] = handler
        return i

    def send(self, obj, op, payload=b'', fds=()):
        msg = struct.pack('<II', obj, ((8 + len(payload)) << 16) | op) + payload
        if fds:
            self.s.sendmsg([msg], [(socket.SOL_SOCKET, socket.SCM_RIGHTS, array.array('i', fds))])
        else:
            self.s.sendall(msg)

    def _global(self, op, p):
        if op == 0:
            name, ln = struct.unpack('<II', p[:8])
            self.globals.append((name, p[8:8 + ln - 1].decode()))

    def offered(self, iface):
        return any(i == iface for _, i in self.globals)

    def bind(self, iface, version, handler=None):
        name = next(n for n, i in self.globals if i == iface)
        obj = self.new(handler)
        self.send(self.registry, 0, u(name) + string(iface) + u(version, obj))
        return obj

    def bind_all(self, iface, version):
        return [self._bind_name(n, iface, version) for n, i in self.globals if i == iface]

    def _bind_name(self, name, iface, version):
        obj = self.new()
        self.send(self.registry, 0, u(name) + string(iface) + u(version, obj))
        return obj

    def read(self):
        data, anc, _, _ = self.s.recvmsg(65536, socket.CMSG_SPACE(16 * 4))
        for level, kind, raw in anc:
            if level == socket.SOL_SOCKET and kind == socket.SCM_RIGHTS:
                for fd in array.array('i', raw[:len(raw) - len(raw) % 4]):
                    os.close(fd)
        if not data:
            self.log('disconnected')
            raise SystemExit(0)
        self.buf += data
        while len(self.buf) >= 8:
            obj, word = struct.unpack('<II', self.buf[:8])
            n, op = word >> 16, word & 0xffff
            if len(self.buf) < n:
                break
            p, self.buf = self.buf[8:n], self.buf[n:]
            if obj == 1 and op == 0:
                self.log('protocol error', p[8:])
                raise SystemExit(1)
            if obj != 1 and self.handlers.get(obj):
                self.handlers[obj](op, p)

    def roundtrip(self):
        done = []
        self.send(1, 0, u(self.new(lambda *_: done.append(1))))
        while not done:
            self.read()

    def run(self, fifo=None, command=None, tick=None):
        """For ever: the compositor's events, and lines written to `fifo`."""
        sources, pipe, text = [self.s], None, b''
        if fifo:
            if not os.path.exists(fifo):
                os.mkfifo(fifo)
            pipe = os.open(fifo, os.O_RDWR | os.O_NONBLOCK)
            sources.append(pipe)
        while True:
            for ready in select.select(sources, [], [], 0.2)[0]:
                if ready is self.s:
                    self.read()
                else:
                    text += os.read(pipe, 4096)
                    while b'\n' in text:
                        line, text = text.split(b'\n', 1)
                        command(line.decode())
            if tick:
                tick()

    def picture(self, shm, w, h, argb):
        """A plain buffer of one colour."""
        fd = os.memfd_create('test')
        os.ftruncate(fd, w * h * 4)
        mmap.mmap(fd, w * h * 4).write(struct.pack('<I', argb) * (w * h))
        pool, buffer = self.new(), self.new()
        self.send(shm, 0, u(pool) + struct.pack('<i', w * h * 4), [fd])
        self.send(pool, 0, u(buffer) + struct.pack('<iiiiI', 0, w, h, w * 4, 0))
        os.close(fd)
        return buffer

def u(*v):
    return b''.join(struct.pack('<I', x & 0xffffffff) for x in v)

def string(t):
    b = t.encode() + b'\0'
    return u(len(b)) + b + b'\0' * (-len(b) % 4)

def text_of(p):
    """The string an event starts with ('' for none)."""
    n = struct.unpack('<I', p[:4])[0]
    return p[4:4 + n - 1].decode() if n else ''
