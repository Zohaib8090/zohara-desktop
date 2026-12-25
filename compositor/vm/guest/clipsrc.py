#!/usr/bin/env python3
# test only: clipsrc.py LOG TEXT [MIME...]  puts TEXT on the clipboard through data control, offered as text together
# with the extra MIME types (a password manager's mark), and notes "asked MIME" each time a program asks to read it.
# It leaves when something else is copied. (wl-copy offers one type only, so it cannot show a marked text.)
import array, os, socket, struct, sys
from wire import Wire, u, string, text_of

class Source(Wire):
    """A Wire that keeps the descriptors it is sent: the compositor passes the pipe to write the copy into."""
    fds = []

    def read(self):
        data, anc, _, _ = self.s.recvmsg(65536, socket.CMSG_SPACE(16 * 4))
        for level, kind, raw in anc:
            if level == socket.SOL_SOCKET and kind == socket.SCM_RIGHTS:
                self.fds.extend(array.array('i', raw[:len(raw) - len(raw) % 4]))
        if not data:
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

w = Source(sys.argv[1])
TEXT = sys.argv[2].encode()

def source_event(op, p):
    if op == 0:  # send
        fd = w.fds.pop(0)
        w.log('asked', text_of(p))
        os.write(fd, TEXT)
        os.close(fd)
    elif op == 1:  # cancelled
        raise SystemExit(0)

manager = w.bind('zwlr_data_control_manager_v1', 1)
seat = w.bind('wl_seat', 1)
source, device = w.new(source_event), w.new()
w.send(manager, 0, u(source))
for mime in ['text/plain;charset=utf-8', *sys.argv[3:]]:
    w.send(source, 0, string(mime))
w.send(manager, 1, u(device, seat))
w.send(device, 0, u(source))
w.log('offered')
w.run()
