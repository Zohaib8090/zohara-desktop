# A window dragged to an edge shows the outline of where it will land, before it is let go; dragged away again the
# outline goes.
def move(x, y):
    vm.move(x, y); nap(0.2)
nap(2); vm.move(1000, 775); nap(0.5); shot('460-rest')
# take TWO by its title bar
move(470, 115); button(True); nap(0.3)
for x, y in ((600, 300), (300, 400), (60, 400), (1, 400)):
    move(x, y)
nap(1); shot('461-left')
hint = pixel('461-left', 200, 775)
check("at the left edge the left half is outlined", hint != pixel('460-rest', 200, 775) and pixel('461-left', 1100, 775) == pixel('460-rest', 1100, 775), (pixel('460-rest', 200, 775), hint))
move(640, 400); nap(1); shot('462-middle')
check("in the middle there is none", pixel('462-middle', 200, 775) == pixel('460-rest', 200, 775), pixel('462-middle', 200, 775))
move(1279, 400); nap(1); shot('463-right')
check("at the right edge the right half", pixel('463-right', 1100, 775) == hint and pixel('463-right', 100, 775) == pixel('460-rest', 100, 775), pixel('463-right', 1100, 775))
move(640, 0); nap(1); shot('464-top')
check("at the top the whole screen", pixel('464-top', 100, 775) == hint and pixel('464-top', 1200, 775) == hint, (pixel('464-top', 100, 775), pixel('464-top', 1200, 775)))
move(1, 400); nap(0.5); button(False); nap(1.5); shot('465-dropped')
s = state('two')
check("letting go there snaps it, and the outline goes", s.get('w') < 660 and pixel('465-dropped', 1100, 775) == pixel('460-rest', 1100, 775), (s, pixel('465-dropped', 1100, 775)))
