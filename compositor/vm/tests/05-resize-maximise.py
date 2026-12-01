# session: start.sh
btn = lambda d: vm.qmp("input-send-event", {"events": [{"type": "btn", "data": {"button": "left", "down": d}}]})
# TWO at (112,136) 560x360, active
vm.move(108, 320); nap(0.4); btn(True); nap(0.3)
for i in range(1, 8): vm.move(108 - 5*i, 320); time.sleep(0.06)
nap(0.6); w = state('two').get('w'); check("left edge resize starts", w > 580, state('two'))
key('meta_l', 'up'); vm.move(60, 320); nap(0.6); btn(False); nap(1.5); shot('50-resize-max'); s = state('two')
check("maximised during a left-edge resize stays on screen", s.get('max') and s['w'] == 1280 and pixel('50-resize-max', 3, 300) != '1A1C24' and pixel('50-resize-max', 1276, 300) != '1A1C24', (s, pixel('50-resize-max', 3, 300), pixel('50-resize-max', 1276, 300)))
key('meta_l', 'down'); s = state('two'); check("restores afterwards", not s.get('max') and s['w'] < 800, s)
