# session: start3.sh
# env: ZOHARA_LOCK=sh /tmp/wmtest/autolock.sh -c 000000
# A lock program whose own arguments include -c (as swaylock's colour does) must still get its connection.
sh('sudo true')
def pink(n):
    return pixel(n, 3, 3) == 'D02090' and pixel(n, 392, 400) == 'D02090'
click(392, 220); key('meta_l', 'l'); nap(5); shot('198-fallback')
check("a lock command with -c among its arguments locks the screen", pink('198-fallback'), (pixel('198-fallback', 392, 400), sh('sudo journalctl -b _PID=$(pgrep -nx zohara-session) --no-pager | tail -4'), sh('cat /tmp/wmtest/auto.log | tail -4')))
typ('open'); key('ret'); nap(2); shot('199-open'); check("and it unlocks", not pink('199-open'), pixel('199-open', 392, 400))
