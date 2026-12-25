# Stand-ins for what a VM does not have. `bluez` (as root): an adapter in /sys (hci_vhci) and an org.bluez service with
# one headset, one phone and one device that is not paired (Stranger), and a speaker that is found only while discovery
# runs (Kitchen speaker). Pairing calls the agent the shell registers: Stranger asks for a number to compare, Kitchen
# speaker asks for a PIN, the others need nothing. A line `ask <mac> <confirm|pin|allow>` written to /tmp/fake-bluez.cmd
# makes the agent be asked without any pairing the shell started; the shell must refuse it. A line `cancel` or `release`
# calls the agent's Cancel or Release, and `unpair <mac>` makes a paired device pairable again. Every call that changes
# something is written to the log named on the command line (never a PIN). `player`: a music player on the session bus.
import os, sys
from gi.repository import Gio, GLib
what, log = sys.argv[1], open(sys.argv[2], 'w', buffering=1)
V = GLib.Variant
objects = {}
def serve(bus, path, xml, values, called):
    node = Gio.DBusNodeInfo.new_for_xml(xml)
    for iface in node.interfaces:
        def method(_c, _s, path, name, method, args, invocation):
            log.write(f'{path} {method} {args.unpack()}\n')
            called(path, method, args.unpack())
            invocation.return_value(None)
        def get(_c, _s, path, name, prop):
            return objects[path][prop]
        def put(_c, _s, path, name, prop, value):
            log.write(f'{path} {prop}={value.unpack()}\n'); objects[path][prop] = value
            return True
        bus.register_object(path, iface, method, get, put)
    objects.setdefault(path, {}).update(values)
def prop(name, kind, access='read'): return f'<property name="{name}" type="{kind}" access="{access}"/>'
if what == 'bluez':
    ADAPTER, DEVICE, BATTERY = 'org.bluez.Adapter1', 'org.bluez.Device1', 'org.bluez.Battery1'
    MANAGER, OBJECTS, AGENT = 'org.bluez.AgentManager1', 'org.freedesktop.DBus.ObjectManager', 'org.bluez.Agent1'
    HCI = '/org/bluez/hci0'
    # mac, name, icon, paired, connected, battery, what the agent is asked when paired from the page
    DEVICES = (('AA', 'Buds "Pro" زہرا', 'audio-headset', True, True, 87, 'none'),
               ('BB', 'Old phone\nline two', 'phone', True, False, None, 'none'),
               ('CC', 'Stranger', 'input-keyboard', False, False, None, 'confirm'),
               ('EE', 'Kitchen speaker', 'audio-card', False, False, None, 'pin'))
    XML = {
        ADAPTER: '<interface name="org.bluez.Adapter1"><method name="StartDiscovery"/><method name="StopDiscovery"/>'
                 '<method name="RemoveDevice"><arg type="o" direction="in"/></method>' + prop('Powered', 'b', 'readwrite') + '</interface>',
        DEVICE: '<interface name="org.bluez.Device1"><method name="Pair"/><method name="Connect"/><method name="Disconnect"/>'
                '<method name="CancelPairing"/>' + prop('Paired', 'b') + prop('Connected', 'b') + prop('Trusted', 'b', 'readwrite')
                + prop('Alias', 's') + prop('Name', 's') + prop('Icon', 's') + prop('Address', 's') + prop('Class', 'u') + '</interface>',
        BATTERY: f'<interface name="{BATTERY}">' + prop('Percentage', 'y') + '</interface>',
        MANAGER: '<interface name="org.bluez.AgentManager1"><method name="RegisterAgent"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>'
                 '<method name="UnregisterAgent"><arg type="o" direction="in"/></method>'
                 '<method name="RequestDefaultAgent"><arg type="o" direction="in"/></method></interface>',
        OBJECTS: '<interface name="org.freedesktop.DBus.ObjectManager"><method name="GetManagedObjects">'
                 '<arg type="a{oa{sa{sv}}}" direction="out"/></method></interface>',
    }
    vhci = os.open('/dev/vhci', os.O_RDWR); os.write(vhci, b'\xff\x00')
    bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
    agent = {}          # the shell's bus name and the path it gave the agent
    searching = [False]
    gone = set()        # removed with RemoveDevice: left out of GetManagedObjects
    registered = set()
    def mac_of(path): return path.split('dev_')[-1][:2]
    def ifaces_of(path):
        return {i: dict(p) for i, p in objects[path].items() if i in (ADAPTER, DEVICE, BATTERY)}
    def managed():
        return {p: ifaces_of(p) for p in objects if p not in gone and (p != device_path('EE') or searching[0])}
    def device_path(mac): return f'{HCI}/dev_{mac}_00_00_00_00_01'
    def export(path, names):
        for name in names:
            if (path, name) in registered: continue
            registered.add((path, name))
            info = Gio.DBusNodeInfo.new_for_xml(f'<node>{XML[name]}</node>').interfaces[0]
            bus.register_object(path, info, on_method, on_get, on_put)
    def on_get(_c, _s, path, iface, prop_name): return objects[path][iface][prop_name]
    def on_put(_c, _s, path, iface, prop_name, value):
        log.write(f'{path} {prop_name}={value.unpack()}\n'); objects[path][iface][prop_name] = value
        return True
    def add_device(mac, name, icon, paired, connected, level, _way):
        path = device_path(mac)
        values = {'Paired': V('b', paired), 'Connected': V('b', connected), 'Trusted': V('b', False), 'Alias': V('s', name),
                  'Name': V('s', name), 'Icon': V('s', icon), 'Address': V('s', ':'.join([mac, '00', '00', '00', '00', '01'])),
                  'Class': V('u', 0x240404)}
        objects[path] = {DEVICE: values}
        if level is not None:
            objects[path][BATTERY] = {'Percentage': V('y', level)}
        return path
    def on_method(_c, sender, path, iface, method, args, inv):
        a = args.unpack()
        if iface == MANAGER:
            if method == 'RegisterAgent':
                agent.update(sender=sender, path=a[0]); log.write(f'agent registered {a[1]}\n')
            elif method == 'UnregisterAgent':
                agent.clear(); log.write('agent unregistered\n')
            inv.return_value(None)
        elif iface == OBJECTS:
            inv.return_value(V('(a{oa{sa{sv}}})', (managed(),)))
        elif iface == ADAPTER:
            if method == 'StartDiscovery':
                if not searching[0]:
                    searching[0] = True
                    ee = device_path('EE')
                    if ee not in objects:
                        add_device('EE', 'Kitchen speaker', 'audio-card', False, False, None, 'pin')
                    export(ee, [DEVICE])
                    bus.emit_signal(None, '/', OBJECTS, 'InterfacesAdded', V('(oa{sa{sv}})', (ee, ifaces_of(ee))))
                log.write(f'{HCI} StartDiscovery\n'); inv.return_value(None)
            elif method == 'StopDiscovery':
                if searching[0]:
                    searching[0] = False
                    bus.emit_signal(None, '/', OBJECTS, 'InterfacesRemoved', V('(oas)', (device_path('EE'), [DEVICE])))
                log.write(f'{HCI} StopDiscovery\n'); inv.return_value(None)
            elif method == 'RemoveDevice':
                gone.add(a[0]); objects[a[0]][DEVICE]['Paired'] = V('b', False); log.write(f'{HCI} RemoveDevice {a[0]}\n')
                bus.emit_signal(None, '/', OBJECTS, 'InterfacesRemoved', V('(oas)', (a[0], [DEVICE])))
                inv.return_value(None)
        elif iface == DEVICE:
            if method == 'Pair':
                log.write(f'{path} Pair\n')
                way = next(w for m, *_, w in DEVICES if m == mac_of(path))
                pair_with(path, way, inv)
            else:
                if method in ('Connect', 'Disconnect'):
                    objects[path][DEVICE]['Connected'] = V('b', method == 'Connect')
                log.write(f'{path} {method} {a}\n'); inv.return_value(None)
    def pair_with(path, way, inv):
        if not agent:
            return inv.return_dbus_error('org.bluez.Error.Failed', 'no agent')
        call = {'confirm': ('RequestConfirmation', V('(ou)', (path, 123456))),
                'pin': ('RequestPinCode', V('(o)', (path,)))}.get(way)
        if call is None:
            return pairing_done(path, inv, True)
        method, params = call
        def answered(conn, res):
            try:
                conn.call_finish(res)
                log.write(f'{path} agent {method} answered\n')
                pairing_done(path, inv, True)
            except GLib.Error as err:
                log.write(f'{path} agent {method} refused {Gio.DBusError.get_remote_error(err)}\n')
                pairing_done(path, inv, False)
        bus.call(agent['sender'], agent['path'], AGENT, method, params, None, Gio.DBusCallFlags.NONE, 60000, None, answered)
    def pairing_done(path, inv, ok):
        if ok:
            objects[path][DEVICE]['Paired'] = V('b', True)
            bus.emit_signal(None, path, 'org.freedesktop.DBus.Properties', 'PropertiesChanged', V('(sa{sv}as)', (DEVICE, {'Paired': V('b', True)}, [])))
            inv.return_value(None)
        else:
            inv.return_dbus_error('org.bluez.Error.AuthenticationCanceled', 'refused')
    def ask_unasked(mac, way):
        # what a stranger on the bus would do: ask the agent with no pairing started from the page
        if not agent: return log.write(f'unsolicited {mac} no agent\n')
        method, params = {'confirm': ('RequestConfirmation', V('(ou)', (device_path(mac), 123456))),
                          'pin': ('RequestPinCode', V('(o)', (device_path(mac),))),
                          'allow': ('RequestAuthorization', V('(o)', (device_path(mac),)))}[way]
        def answered(conn, res):
            try:
                conn.call_finish(res); log.write(f'unsolicited {mac} {way} answered\n')
            except GLib.Error as err:
                log.write(f'unsolicited {mac} {way} refused {Gio.DBusError.get_remote_error(err)}\n')
        bus.call(agent['sender'], agent['path'], AGENT, method, params, None, Gio.DBusCallFlags.NONE, 60000, None, answered)
    def tell_agent(method):
        if not agent: return log.write(f'agent {method} no agent\n')
        def answered(conn, res):
            try:
                conn.call_finish(res); log.write(f'agent {method} answered\n')
            except GLib.Error as err:
                log.write(f'agent {method} failed {Gio.DBusError.get_remote_error(err)}\n')
        bus.call(agent['sender'], agent['path'], AGENT, method, None, None, Gio.DBusCallFlags.NONE, 60000, None, answered)
        if method == 'Release': agent.clear()
    def unpair(mac):
        path = device_path(mac)
        objects[path][DEVICE]['Paired'] = V('b', False)
        bus.emit_signal(None, path, 'org.freedesktop.DBus.Properties', 'PropertiesChanged', V('(sa{sv}as)', (DEVICE, {'Paired': V('b', False)}, [])))
        log.write(f'{path} unpaired\n')
    def check_commands():
        cmd = '/tmp/fake-bluez.cmd'
        if os.path.exists(cmd):
            lines = open(cmd).read().split('\n'); os.remove(cmd)
            for line in lines:
                words = line.split()
                if len(words) == 3 and words[0] == 'ask':
                    ask_unasked(words[1], words[2])
                elif words in (['cancel'], ['release']):
                    tell_agent(words[0].capitalize())
                elif len(words) == 2 and words[0] == 'unpair':
                    unpair(words[1])
        return True
    for mac, name, icon, paired, connected, level, way in DEVICES:
        if mac == 'EE': continue
        path = add_device(mac, name, icon, paired, connected, level, way)
        export(path, [DEVICE] + ([BATTERY] if level is not None else []))
    objects[HCI] = {ADAPTER: {'Powered': V('b', True)}}
    export(HCI, [ADAPTER])
    export('/org/bluez', [MANAGER])
    export('/', [OBJECTS])
    GLib.timeout_add(500, check_commands)
    Gio.bus_own_name_on_connection(bus, 'org.bluez', 0, None, None)
else:
    bus = Gio.bus_get_sync(Gio.BusType.SESSION)
    P = '/org/mpris/MediaPlayer2'
    def play(path, method, args):
        o = objects[path]
        if method == 'PlayPause': o['PlaybackStatus'] = V('s', 'Paused' if o['PlaybackStatus'].unpack() == 'Playing' else 'Playing')
        if method == 'SetPosition': o['Position'] = V('x', args[1])
    serve(bus, P, '<node><interface name="org.mpris.MediaPlayer2.Player"><method name="PlayPause"/><method name="Next"/><method name="Previous"/>'
          '<method name="SetPosition"><arg type="o" direction="in"/><arg type="x" direction="in"/></method>'
          f'{prop("PlaybackStatus", "s")}{prop("CanSeek", "b")}{prop("Position", "x")}{prop("Metadata", "a{sv}")}</interface></node>',
          {'PlaybackStatus': V('s', 'Playing'), 'CanSeek': V('b', True), 'Position': V('x', 60_000_000),
           'Metadata': V('a{sv}', {'mpris:trackid': V('o', '/test/track/1'), 'mpris:length': V('x', 240_000_000),
                                   'xesam:title': V('s', 'A "quoted" نغمہ'), 'xesam:artist': V('as', ['Test Artist', 'Second'])})}, play)
    Gio.bus_own_name_on_connection(bus, 'org.mpris.MediaPlayer2.zoharatest', 0, None, None)
GLib.MainLoop().run()
