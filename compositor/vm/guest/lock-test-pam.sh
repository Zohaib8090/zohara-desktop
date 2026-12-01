#!/bin/sh
# Test only, in the test VM: a password service of its own for the lock screen, which knows one made-up password
# (lock-test-token). `lock-test-pam.sh on` installs it, `off` removes it. No real account password is involved.
set -e
case "$1" in
on)
    install -m644 /tmp/wmtest/lock-test-token /etc/zohara-lock-test-token
    printf '#!/bin/sh\n# the password arrives on standard input, ended by a zero byte\n[ "$(tr -d "\\000")" = "$(cat /etc/zohara-lock-test-token)" ]\n' > /usr/local/bin/zohara-lock-test-check
    chmod 755 /usr/local/bin/zohara-lock-test-check
    [ ! -e /etc/pam.d/zohara-lock ] || cp /etc/pam.d/zohara-lock /etc/zohara-lock-pam.saved
    printf '#%%PAM-1.0\n# TEST ONLY\nauth required pam_exec.so expose_authtok quiet /usr/local/bin/zohara-lock-test-check\n' > /etc/pam.d/zohara-lock
    ;;
off)
    rm -f /etc/pam.d/zohara-lock /etc/zohara-lock-test-token /usr/local/bin/zohara-lock-test-check
    [ ! -e /etc/zohara-lock-pam.saved ] || mv /etc/zohara-lock-pam.saved /etc/pam.d/zohara-lock
    ;;
esac
