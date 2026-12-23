#!/bin/sh
# notes the DISPLAY the session gave this program, then the two test windows
echo "$DISPLAY" > /tmp/wmtest/display.txt
exec sh /tmp/wmtest/start3.sh
