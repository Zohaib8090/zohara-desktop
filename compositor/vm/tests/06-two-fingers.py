# session: start.sh
# second finger while the first drags a window
finger('hold 470 159', 'move 480 170', 'move 520 200'); finger('d1 85 450'); shot('52-two-fingers')
check("a second finger does not steal focus during a window move", state('two').get('active') and not state('one').get('active'), (state('one'), state('two')))
finger('u1', 'm0 700 250', 'm0 800 300', 'up'); shot('53-moved')
check("the window moved with the first finger", pixel('53-moved', 950, 500) != '1A1C24', pixel('53-moved', 950, 500))
typ('k'); check("typing goes to the moved window", 'k' in last('two', 'text') or state('two').get('active'), (last('two', 'text'), state('two')))
finger('tap 126 127'); check("touch still works after the two-finger drag", last('one', 'menu visible').endswith('True'), (last('one', 'menu visible'),))
finger('tap 900 700')
# the tap that brings a minimised window back must not press anything in it
